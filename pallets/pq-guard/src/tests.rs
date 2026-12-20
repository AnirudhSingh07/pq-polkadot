// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Integration tests for the merged `PqAuthorize` extension (placed FIRST in the
// pipeline) + the pallet. The PQ signature commits to the full inherited
// implication, so nonce / mortality / genesis / tip are all signed.
#![cfg(test)]

use crate::{
	derive_pure_pq_account, extensions::PqAuthorize, genesis_hash, mock::*, pallet::MaxPublicLen,
	pallet::MaxSigLen, Mode, PqBinding, SCHEME_SLH_DSA_SHAKE_128S,
};
use codec::Encode;
use frame_support::{
	assert_ok,
	dispatch::GetDispatchInfo,
	traits::{Currency, LockIdentifier, LockableCurrency, WithdrawReasons},
	BoundedVec,
};
use frame_system::RawOrigin;
use pallet_transaction_payment::ChargeTransactionPayment;
use slh_dsa::{
	signature::{Keypair, Signer},
	Shake128s, SigningKey,
};
use sp_pq_verify::pq_message;
use sp_runtime::{
	generic::{Era, ExtensionVersion},
	traits::{DispatchTransaction, TransactionExtension},
	transaction_validity::{InvalidTransaction, TransactionValidityError},
	AccountId32,
};

const SCHEME: u8 = SCHEME_SLH_DSA_SHAKE_128S;
const EXT_VERSION: ExtensionVersion = 0;
const LOCK_ID: LockIdentifier = *b"pqstake_";
const TX_LEN: usize = 7_900; // representative PQ extrinsic length for fee calc
const FUND: Balance = 1_000_000_000_000; // generous so fees are payable

type PqErr = TransactionValidityError;
type CheckNonce = frame_system::CheckNonce<Test>;
type CheckMortality = frame_system::CheckMortality<Test>;
type CheckGenesis = frame_system::CheckGenesis<Test>;

// ---- crypto helpers ----

fn keypair(seed_byte: u8) -> (SigningKey<Shake128s>, Vec<u8>) {
	let seed = [seed_byte; 48];
	let sk =
		SigningKey::<Shake128s>::slh_keygen_internal(&seed[0..16], &seed[16..32], &seed[32..48]);
	let pk = sk.verifying_key().to_bytes().as_slice().to_vec();
	(sk, pk)
}
fn sign(sk: &SigningKey<Shake128s>, msg: &[u8]) -> Vec<u8> {
	sk.sign(msg).to_bytes().as_slice().to_vec()
}
fn bpk(pk: &[u8]) -> BoundedVec<u8, MaxPublicLen> {
	BoundedVec::try_from(pk.to_vec()).unwrap()
}
fn bsig(sig: &[u8]) -> BoundedVec<u8, MaxSigLen> {
	BoundedVec::try_from(sig.to_vec()).unwrap()
}
fn curve(b: u8) -> AccountId32 {
	AccountId32::new([b; 32])
}
fn transfer_call(dest: AccountId32, value: Balance) -> RuntimeCall {
	RuntimeCall::Balances(pallet_balances::Call::transfer_allow_death { dest, value })
}

fn imp<E: TransactionExtension<RuntimeCall>>(e: &E) -> E::Implicit {
	e.implicit().expect("implicit")
}

/// The four extensions that follow `PqAuthorize`, with concrete values.
fn following(
	nonce: u32,
	era: Era,
	tip: Balance,
) -> (CheckNonce, CheckMortality, CheckGenesis, ChargeTransactionPayment<Test>) {
	(
		CheckNonce::from(nonce),
		CheckMortality::from(era),
		CheckGenesis::new(),
		ChargeTransactionPayment::<Test>::from(tip),
	)
}

/// Reconstruct exactly the bytes `PqAuthorize` (first in the pipeline) hashes:
/// `(ext_version, call) || following-explicit || following-implicit`.
fn implication_bytes(call: &RuntimeCall, nonce: u32, era: Era, tip: Balance) -> Vec<u8> {
	let (cn, cm, cg, cp) = following(nonce, era, tip);
	let explicit = (cn.clone(), cm.clone(), cg.clone(), cp.clone());
	let implicit = (imp(&cn), imp(&cm), imp(&cg), imp(&cp));
	let mut bytes = (EXT_VERSION, call).encode();
	bytes.extend(explicit.encode());
	bytes.extend(implicit.encode());
	bytes
}

/// Produce a PQ signature over the implication (optionally with a wrong genesis).
fn pq_sig(
	sk: &SigningKey<Shake128s>,
	call: &RuntimeCall,
	nonce: u32,
	era: Era,
	tip: Balance,
	genesis_override: Option<[u8; 32]>,
) -> Vec<u8> {
	let bytes = implication_bytes(call, nonce, era, tip);
	let genesis = genesis_override.unwrap_or_else(genesis_hash::<Test>);
	let msg = pq_message(SCHEME, &genesis, &bytes);
	sign(sk, &msg)
}

fn pipeline(pq: PqAuthorize<Test>, nonce: u32, era: Era, tip: Balance) -> TxExtension {
	let (cn, cm, cg, cp) = following(nonce, era, tip);
	(pq, cn, cm, cg, cp)
}

fn attach(who: &AccountId32, sk: &SigningKey<Shake128s>, pk: &[u8]) {
	let genesis = genesis_hash::<Test>();
	let pop = sign(sk, &crate::attach_pop_message(&genesis, who.as_ref(), pk));
	assert_ok!(PqGuard::attach(RawOrigin::Signed(who.clone()).into(), SCHEME, bpk(pk), bsig(&pop)));
}

fn fee_paid_event() -> Option<Balance> {
	System::events().into_iter().rev().find_map(|r| match r.event {
		RuntimeEvent::TransactionPayment(
			pallet_transaction_payment::Event::TransactionFeePaid { actual_fee, .. },
		) => Some(actual_fee),
		_ => None,
	})
}

// ---- Test 1: attach + proof-of-possession ----

#[test]
fn t1_attach_with_good_and_bad_pop() {
	new_test_ext().execute_with(|| {
		let who = curve(1);
		let (sk, pk) = keypair(11);
		let genesis = genesis_hash::<Test>();

		let bad = sign(&sk, b"not the pop message");
		assert_eq!(
			PqGuard::attach(RawOrigin::Signed(who.clone()).into(), SCHEME, bpk(&pk), bsig(&bad)),
			Err(crate::Error::<Test>::BadProofOfPossession.into())
		);
		assert!(PqBinding::<Test>::get(&who).is_none());

		let pop = sign(&sk, &crate::attach_pop_message(&genesis, who.as_ref(), &pk));
		assert_ok!(PqGuard::attach(
			RawOrigin::Signed(who.clone()).into(),
			SCHEME,
			bpk(&pk),
			bsig(&pop)
		));
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::Attached);

		assert_eq!(
			PqGuard::attach(RawOrigin::Signed(who.clone()).into(), SCHEME, bpk(&pk), bsig(&pop)),
			Err(crate::Error::<Test>::AlreadyBound.into())
		);
	});
}

// ---- Test 2: PqOnly rejects classic signed tx ----

#[test]
fn t2_pqonly_rejects_classic_signed() {
	new_test_ext().execute_with(|| {
		let who = curve(2);
		let (sk, pk) = keypair(22);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		let call = transfer_call(curve(99), 100);
		let info = call.get_dispatch_info();
		let pipe = pipeline(PqAuthorize::disabled(), 0, Era::immortal(), 0);
		let res = pipe.dispatch_transaction(
			RawOrigin::Signed(who.clone()).into(),
			call,
			&info,
			TX_LEN,
			EXT_VERSION,
		);
		assert_eq!(res, Err(PqErr::Invalid(InvalidTransaction::BadSigner)));
	});
}

// ---- Test 3: PQ general tx succeeds; fee paid; nonce increments; lock kept ----

#[test]
fn t3_pq_transfer_fee_nonce_and_lock() {
	new_test_ext().execute_with(|| {
		let who = curve(3);
		let (sk, pk) = keypair(33);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		// Pre-existing stake-style lock that must survive the transfer.
		<Balances as LockableCurrency<_>>::set_lock(LOCK_ID, &who, 100, WithdrawReasons::all());
		assert_eq!(Balances::locks(&who).len(), 1);

		let dest = curve(98);
		let tip: Balance = 7;
		let before = Balances::free_balance(&who);
		let call = transfer_call(dest.clone(), 200);
		let info = call.get_dispatch_info();
		let sig = pq_sig(&sk, &call, 0, Era::immortal(), tip, None);

		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)),
			0,
			Era::immortal(),
			tip,
		);
		let res =
			pipe.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION);
		assert!(matches!(res, Ok(Ok(_))), "PQ transfer should succeed: {res:?}");

		let fee = fee_paid_event().expect("a fee was charged");
		assert!(fee > tip, "fee {fee} should exceed the tip {tip}");
		assert_eq!(Balances::free_balance(&dest), 200);
		assert_eq!(Balances::free_balance(&who), before - 200 - fee, "balance = transfer + fee");
		assert_eq!(Balances::locks(&who).len(), 1, "lock preserved");
		assert_eq!(Balances::locks(&who)[0].amount, 100);
		assert_eq!(System::account_nonce(&who), 1, "CheckNonce incremented");
	});
}

// ---- Test 4: replay fails (nonce), wrong genesis fails ----

#[test]
fn t4_replay_and_wrong_genesis_fail() {
	new_test_ext().execute_with(|| {
		let who = curve(4);
		let (sk, pk) = keypair(44);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		let call = transfer_call(curve(97), 50);
		let info = call.get_dispatch_info();
		let sig = pq_sig(&sk, &call, 0, Era::immortal(), 0, None);
		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)),
			0,
			Era::immortal(),
			0,
		);
		assert!(matches!(
			pipe.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION),
			Ok(Ok(_))
		));
		assert_eq!(System::account_nonce(&who), 1);

		// Replay the SAME nonce-0 transaction: CheckNonce rejects it as stale.
		let call2 = transfer_call(curve(97), 50);
		let info2 = call2.get_dispatch_info();
		let pipe2 = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)),
			0,
			Era::immortal(),
			0,
		);
		assert_eq!(
			pipe2.dispatch_transaction(RawOrigin::None.into(), call2, &info2, TX_LEN, EXT_VERSION),
			Err(PqErr::Invalid(InvalidTransaction::Stale))
		);

		// Wrong genesis -> PQ signature does not verify.
		let call3 = transfer_call(curve(97), 50);
		let info3 = call3.get_dispatch_info();
		let wrong = pq_sig(&sk, &call3, 1, Era::immortal(), 0, Some([0xAB; 32]));
		let pipe3 = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&wrong)),
			1,
			Era::immortal(),
			0,
		);
		assert_eq!(
			pipe3.dispatch_transaction(RawOrigin::None.into(), call3, &info3, TX_LEN, EXT_VERSION),
			Err(PqErr::Invalid(InvalidTransaction::BadProof))
		);
	});
}

// ---- Test 5: changing the tip after signing fails ----

#[test]
fn t5_changing_tip_fails() {
	new_test_ext().execute_with(|| {
		let who = curve(5);
		let (sk, pk) = keypair(55);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		let call = transfer_call(curve(96), 10);
		let info = call.get_dispatch_info();
		// Sign with tip = 1 ...
		let sig = pq_sig(&sk, &call, 0, Era::immortal(), 1, None);
		// ... but submit with tip = 999. The implication differs -> BadProof.
		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)),
			0,
			Era::immortal(),
			999,
		);
		assert_eq!(
			pipe.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION),
			Err(PqErr::Invalid(InvalidTransaction::BadProof))
		);
	});
}

// ---- Test 6: changing mortality after signing fails ----

#[test]
fn t6_changing_mortality_fails() {
	new_test_ext().execute_with(|| {
		let who = curve(6);
		let (sk, pk) = keypair(66);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		let call = transfer_call(curve(95), 10);
		let info = call.get_dispatch_info();
		// Sign immortal ...
		let sig = pq_sig(&sk, &call, 0, Era::immortal(), 0, None);
		// ... submit with a mortal era. Implication differs -> BadProof.
		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)),
			0,
			Era::mortal(64, 0),
			0,
		);
		assert_eq!(
			pipe.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION),
			Err(PqErr::Invalid(InvalidTransaction::BadProof))
		);
	});
}

// ---- Test 7: pure SLH-DSA account ----

#[test]
fn t7_pure_pq_account_transfer() {
	new_test_ext().execute_with(|| {
		let (sk, pk) = keypair(77);
		let account = AccountId32::new(derive_pure_pq_account(&pk));
		Balances::make_free_balance_be(&account, FUND);
		assert!(PqBinding::<Test>::get(&account).is_none());

		let dest = curve(94);
		let call = transfer_call(dest.clone(), 300);
		let info = call.get_dispatch_info();
		let sig = pq_sig(&sk, &call, 0, Era::immortal(), 0, None);
		let pipe = pipeline(
			PqAuthorize::authorize(account.clone(), SCHEME, Some(bpk(&pk)), bsig(&sig)),
			0,
			Era::immortal(),
			0,
		);
		let res =
			pipe.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION);
		assert!(matches!(res, Ok(Ok(_))), "pure PQ transfer should succeed: {res:?}");
		assert_eq!(Balances::free_balance(&dest), 300);
	});
}

// ---- Test 8: leaving PqOnly requires a PQ origin ----

#[test]
fn t8_leaving_pqonly_requires_pq_origin() {
	new_test_ext().execute_with(|| {
		let who = curve(8);
		let (sk, pk) = keypair(88);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		// Curve-signed set_mode(Attached) -> blocked by PqAuthorize.
		let call = RuntimeCall::PqGuard(crate::Call::set_mode { mode: Mode::Attached });
		let info = call.get_dispatch_info();
		let blocked = pipeline(PqAuthorize::disabled(), 0, Era::immortal(), 0)
			.dispatch_transaction(
				RawOrigin::Signed(who.clone()).into(),
				call,
				&info,
				TX_LEN,
				EXT_VERSION,
			);
		assert_eq!(blocked, Err(PqErr::Invalid(InvalidTransaction::BadSigner)));
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::PqOnly);

		// Same call via the PQ path -> succeeds.
		let call2 = RuntimeCall::PqGuard(crate::Call::set_mode { mode: Mode::Attached });
		let info2 = call2.get_dispatch_info();
		let sig = pq_sig(&sk, &call2, 0, Era::immortal(), 0, None);
		let ok = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)),
			0,
			Era::immortal(),
			0,
		)
		.dispatch_transaction(RawOrigin::None.into(), call2, &info2, TX_LEN, EXT_VERSION);
		assert!(matches!(ok, Ok(Ok(_))), "PQ-authorized set_mode should succeed: {ok:?}");
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::Attached);
	});
}

// ---- Test 9: malformed inputs fail cheaply ----

#[test]
fn t9_malformed_inputs_fail() {
	new_test_ext().execute_with(|| {
		let who = curve(9);
		let (sk, pk) = keypair(99);
		Balances::make_free_balance_be(&who, FUND);

		let pop = sign(&sk, b"x");
		assert_eq!(
			PqGuard::attach(
				RawOrigin::Signed(who.clone()).into(),
				SCHEME,
				bpk(&pk[..31]),
				bsig(&pop)
			),
			Err(crate::Error::<Test>::BadPublicLength.into())
		);
		assert_eq!(
			PqGuard::attach(RawOrigin::Signed(who.clone()).into(), 9, bpk(&pk), bsig(&pop)),
			Err(crate::Error::<Test>::UnsupportedScheme.into())
		);

		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));
		let call = transfer_call(curve(93), 10);
		let info = call.get_dispatch_info();
		let junk = vec![0u8; 100]; // not 7856 bytes
		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&junk)),
			0,
			Era::immortal(),
			0,
		);
		assert_eq!(
			pipe.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION),
			Err(PqErr::Invalid(InvalidTransaction::BadProof))
		);
	});
}

// ---- Hybrid mode: classic envelope + PQ co-signature (both required) ----

/// Helper: attach `who` and switch it to `Hybrid`.
fn attach_hybrid(who: &AccountId32, sk: &SigningKey<Shake128s>, pk: &[u8]) {
	attach(who, sk, pk);
	assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::Hybrid));
	assert_eq!(PqBinding::<Test>::get(who).unwrap().mode, Mode::Hybrid);
}

// ---- Test 10: Hybrid with BOTH sr25519 envelope + PQ co-signature passes ----

#[test]
fn t10_hybrid_both_signatures_pass() {
	new_test_ext().execute_with(|| {
		let who = curve(10);
		let (sk, pk) = keypair(110);
		Balances::make_free_balance_be(&who, FUND);
		attach_hybrid(&who, &sk, &pk);

		let dest = curve(90);
		let call = transfer_call(dest.clone(), 123);
		let info = call.get_dispatch_info();
		// PQ co-signature over the same inherited implication as a PQ tx.
		let cosig = pq_sig(&sk, &call, 0, Era::immortal(), 0, None);
		// Classic path: Signed(who) origin + PqAuthorize::Authorize carrying the co-sig.
		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&cosig)),
			0,
			Era::immortal(),
			0,
		);
		let res = pipe.dispatch_transaction(
			RawOrigin::Signed(who.clone()).into(),
			call,
			&info,
			TX_LEN,
			EXT_VERSION,
		);
		assert!(matches!(res, Ok(Ok(_))), "hybrid both-signatures should pass: {res:?}");
		assert_eq!(Balances::free_balance(&dest), 123);
	});
}

// ---- Test 11: Hybrid with ONLY sr25519 (no PQ co-sig) is rejected ----

#[test]
fn t11_hybrid_classic_only_rejected() {
	new_test_ext().execute_with(|| {
		let who = curve(11);
		let (sk, pk) = keypair(111);
		Balances::make_free_balance_be(&who, FUND);
		attach_hybrid(&who, &sk, &pk);

		let call = transfer_call(curve(89), 10);
		let info = call.get_dispatch_info();
		// Classic signed, but PqAuthorize is Disabled (no PQ co-signature).
		let pipe = pipeline(PqAuthorize::disabled(), 0, Era::immortal(), 0);
		let res = pipe.dispatch_transaction(
			RawOrigin::Signed(who.clone()).into(),
			call,
			&info,
			TX_LEN,
			EXT_VERSION,
		);
		assert_eq!(res, Err(PqErr::Invalid(InvalidTransaction::BadSigner)));
	});
}

// ---- Test 12: Hybrid with ONLY PQ (pure-PQ general tx) is rejected ----

#[test]
fn t12_hybrid_pq_only_general_rejected() {
	new_test_ext().execute_with(|| {
		let who = curve(12);
		let (sk, pk) = keypair(112);
		Balances::make_free_balance_be(&who, FUND);
		attach_hybrid(&who, &sk, &pk);

		let call = transfer_call(curve(88), 10);
		let info = call.get_dispatch_info();
		let sig = pq_sig(&sk, &call, 0, Era::immortal(), 0, None);
		// General transaction (None origin) authorized by PQ only -> rejected for Hybrid.
		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)),
			0,
			Era::immortal(),
			0,
		);
		let res =
			pipe.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION);
		assert_eq!(res, Err(PqErr::Invalid(InvalidTransaction::BadSigner)));
	});
}

// ---- Test 13: Hybrid co-signature over a tampered implication fails ----

#[test]
fn t13_hybrid_tampered_cosig_fails() {
	new_test_ext().execute_with(|| {
		let who = curve(13);
		let (sk, pk) = keypair(113);
		Balances::make_free_balance_be(&who, FUND);
		attach_hybrid(&who, &sk, &pk);

		let call = transfer_call(curve(87), 10);
		let info = call.get_dispatch_info();
		// Co-sign with tip = 1 ...
		let cosig = pq_sig(&sk, &call, 0, Era::immortal(), 1, None);
		// ... but submit with tip = 999: the co-signed implication differs -> BadProof.
		let pipe = pipeline(
			PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&cosig)),
			0,
			Era::immortal(),
			999,
		);
		let res = pipe.dispatch_transaction(
			RawOrigin::Signed(who.clone()).into(),
			call,
			&info,
			TX_LEN,
			EXT_VERSION,
		);
		assert_eq!(res, Err(PqErr::Invalid(InvalidTransaction::BadProof)));
	});
}

// ---- Narrated end-to-end demo (node-free) ----
//
// Drives the REAL `PqAuthorize` extension pipeline (first in the tuple) through
// the full v0.2 story and prints each step. Run it with:
//   cargo test -p pallet-pq-guard demo_end_to_end -- --nocapture
// (scripts/demo.sh wraps this.) This exercises the same enforcement code a live
// chain would, without needing a node.

#[test]
fn demo_end_to_end() {
	new_test_ext().execute_with(|| {
		let line = "────────────────────────────────────────────────────────";
		println!("\n{line}\n pq-polkadot demo — PQ account modes (SLH-DSA-SHAKE-128s)\n EXPERIMENTAL, UNAUDITED, TESTNET-ONLY\n{line}");

		// 1. Fund a fresh sr25519 (curve) account.
		let who = curve(1);
		Balances::make_free_balance_be(&who, FUND);
		println!("\n[1] Funded a fresh curve (sr25519-style) account with {FUND}");

		// 2. Attach an SLH-DSA key (proof-of-possession).
		let (sk, pk) = keypair(1);
		attach(&who, &sk, &pk);
		println!("[2] attach: bound a 32-byte SLH-DSA public key (mode = Attached)");

		// 3. Flip to PQ-only.
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));
		println!("[3] set_mode(PqOnly): classic signing now disabled for this account");

		// 4. A classic sr25519-signed transfer is REJECTED.
		let call = transfer_call(curve(99), 100);
		let info = call.get_dispatch_info();
		let rejected = pipeline(PqAuthorize::disabled(), 0, Era::immortal(), 0)
			.dispatch_transaction(RawOrigin::Signed(who.clone()).into(), call, &info, TX_LEN, EXT_VERSION);
		assert_eq!(rejected, Err(PqErr::Invalid(InvalidTransaction::BadSigner)));
		println!("[4] classic transfer  → REJECTED (BadSigner) ✔");

		// 5. A PQ-signed general transaction transfer is ACCEPTED.
		let dest = curve(98);
		let before = Balances::free_balance(&dest);
		let call = transfer_call(dest.clone(), 200);
		let info = call.get_dispatch_info();
		let sig = pq_sig(&sk, &call, 0, Era::immortal(), 0, None);
		let ok = pipeline(PqAuthorize::authorize(who.clone(), SCHEME, None, bsig(&sig)), 0, Era::immortal(), 0)
			.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION);
		assert!(matches!(ok, Ok(Ok(_))));
		assert_eq!(Balances::free_balance(&dest), before + 200);
		println!("[5] PQ general-tx transfer → ACCEPTED (fee {:?}) ✔", fee_paid_event());

		// 6. A pure-PQ account (no curve key) transacts.
		let (psk, ppk) = keypair(200);
		let pure = AccountId32::new(derive_pure_pq_account(&ppk));
		Balances::make_free_balance_be(&pure, FUND);
		let d2 = curve(97);
		let call = transfer_call(d2.clone(), 300);
		let info = call.get_dispatch_info();
		let sig = pq_sig(&psk, &call, 0, Era::immortal(), 0, None);
		let ok = pipeline(PqAuthorize::authorize(pure.clone(), SCHEME, Some(bpk(&ppk)), bsig(&sig)), 0, Era::immortal(), 0)
			.dispatch_transaction(RawOrigin::None.into(), call, &info, TX_LEN, EXT_VERSION);
		assert!(matches!(ok, Ok(Ok(_))));
		assert_eq!(Balances::free_balance(&d2), 300);
		println!("[6] pure-PQ account (id = blake2(domain||pk)) transfer → ACCEPTED ✔");

		// 7. Hybrid requires BOTH keys; proxy bypass is blocked. (See t10–t15.)
		let hy = curve(2);
		let (hsk, hpk) = keypair(2);
		Balances::make_free_balance_be(&hy, FUND);
		attach_hybrid(&hy, &hsk, &hpk);
		let call = transfer_call(curve(96), 1);
		let info = call.get_dispatch_info();
		let only_classic = pipeline(PqAuthorize::disabled(), 0, Era::immortal(), 0)
			.dispatch_transaction(RawOrigin::Signed(hy.clone()).into(), call, &info, TX_LEN, EXT_VERSION);
		assert_eq!(only_classic, Err(PqErr::Invalid(InvalidTransaction::BadSigner)));
		println!("[7] Hybrid account, classic-only tx → REJECTED (needs PQ co-signature) ✔");

		println!("\n{line}\n All steps passed. Same enforcement a live chain runs.\n{line}\n");
	});
}

// ---- Test 14: proxy bypass is closed when entering PqOnly/Hybrid ----

#[test]
fn t14_pqonly_blocked_by_unbound_proxy_delegate() {
	new_test_ext().execute_with(|| {
		let who = curve(14);
		let (sk, pk) = keypair(114);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);

		// Add a classic, non-PQ-bound delegate.
		let delegate = curve(200);
		assert_ok!(Proxy::add_proxy(
			RawOrigin::Signed(who.clone()).into(),
			delegate.clone(),
			ProxyType::Any,
			0,
		));

		// Entering PqOnly is blocked: the delegate could authorize classic txs for
		// `who` via pallet-proxy.
		assert_eq!(
			PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly),
			Err(crate::Error::<Test>::ProxyBypassRisk.into())
		);
		// Hybrid is blocked for the same reason.
		assert_eq!(
			PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::Hybrid),
			Err(crate::Error::<Test>::ProxyBypassRisk.into())
		);
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::Attached);

		// Removing the proxy unblocks the switch.
		assert_ok!(Proxy::remove_proxy(
			RawOrigin::Signed(who.clone()).into(),
			delegate,
			ProxyType::Any,
			0,
		));
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::PqOnly);
	});
}

// ---- Test 15: a PQ-enforcing (PqOnly) delegate is allowed ----

#[test]
fn t15_pqonly_allowed_when_delegate_is_pq_enforcing() {
	new_test_ext().execute_with(|| {
		// Delegate is itself attached + PqOnly (cannot authorize classic txs).
		let delegate = curve(21);
		let (dsk, dpk) = keypair(121);
		Balances::make_free_balance_be(&delegate, FUND);
		attach(&delegate, &dsk, &dpk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(delegate.clone()).into(), Mode::PqOnly));

		let who = curve(15);
		let (sk, pk) = keypair(115);
		Balances::make_free_balance_be(&who, FUND);
		attach(&who, &sk, &pk);
		assert_ok!(Proxy::add_proxy(
			RawOrigin::Signed(who.clone()).into(),
			delegate.clone(),
			ProxyType::Any,
			0,
		));

		// Allowed: the delegate is PQ-enforcing, so it can't be a classic bypass.
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::PqOnly);
	});
}
