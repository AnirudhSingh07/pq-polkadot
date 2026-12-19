// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Integration tests 1–7 for the first deliverable.
#![cfg(test)]

use crate::{
	authorize_tx_message, derive_pure_pq_account,
	extensions::{AuthorizePq, EnforcePqMode},
	genesis_hash,
	mock::*,
	pallet::MaxPublicLen,
	pallet::MaxSigLen,
	Mode, PqBinding, SCHEME_SLH_DSA_SHAKE_128S,
};
use codec::Encode;
use frame_support::{
	assert_ok,
	dispatch::GetDispatchInfo,
	traits::{Currency, LockIdentifier, LockableCurrency, WithdrawReasons},
	BoundedVec,
};
use frame_system::RawOrigin;
use slh_dsa::{
	signature::{Keypair, Signer},
	Shake128s, SigningKey,
};
use sp_runtime::{
	generic::ExtensionVersion,
	traits::DispatchTransaction,
	transaction_validity::{InvalidTransaction, TransactionValidityError},
	AccountId32,
};

const SCHEME: u8 = SCHEME_SLH_DSA_SHAKE_128S;
const EXT_VERSION: ExtensionVersion = 0;
const LOCK_ID: LockIdentifier = *b"pqstake_";

type PqError = TransactionValidityError;

// ---- crypto helpers (use the primary crate directly) ----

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

/// Build a PQ authorizing signature for `account` over `call`, reading the
/// nonce the extension will read (so tests mirror the pipeline exactly).
fn pq_signature(
	sk: &SigningKey<Shake128s>,
	account: &AccountId32,
	call: &RuntimeCall,
	genesis: &[u8; 32],
) -> Vec<u8> {
	let core = (EXT_VERSION, call).encode();
	let nonce = System::account_nonce(account);
	let msg = authorize_tx_message(SCHEME, genesis, &core, &nonce.encode());
	sign(sk, &msg)
}

/// The `(EnforcePqMode, AuthorizePq)` pipeline used in every PQ-path test.
fn pq_pipeline(
	account: AccountId32,
	public: Option<BoundedVec<u8, MaxPublicLen>>,
	sig: &[u8],
) -> (EnforcePqMode<Test>, AuthorizePq<Test>) {
	(
		EnforcePqMode::<Test>::new(),
		AuthorizePq::<Test>::authorize(account, SCHEME, public, bsig(sig)),
	)
}

fn attach(who: &AccountId32, sk: &SigningKey<Shake128s>, pk: &[u8]) {
	let genesis = genesis_hash::<Test>();
	let pop = sign(sk, &crate::attach_pop_message(&genesis, who.as_ref(), pk));
	assert_ok!(PqGuard::attach(RawOrigin::Signed(who.clone()).into(), SCHEME, bpk(pk), bsig(&pop)));
}

// ---- Test 1: attach + proof-of-possession ----

#[test]
fn t1_attach_with_good_and_bad_pop() {
	new_test_ext().execute_with(|| {
		let who = curve(1);
		let (sk, pk) = keypair(11);
		let genesis = genesis_hash::<Test>();

		// Bad PoP (signs the wrong message) is rejected.
		let bad = sign(&sk, b"not the pop message");
		assert_eq!(
			PqGuard::attach(RawOrigin::Signed(who.clone()).into(), SCHEME, bpk(&pk), bsig(&bad)),
			Err(crate::Error::<Test>::BadProofOfPossession.into())
		);
		assert!(PqBinding::<Test>::get(&who).is_none());

		// Good PoP attaches.
		let pop = sign(&sk, &crate::attach_pop_message(&genesis, who.as_ref(), &pk));
		assert_ok!(PqGuard::attach(
			RawOrigin::Signed(who.clone()).into(),
			SCHEME,
			bpk(&pk),
			bsig(&pop)
		));
		let b = PqBinding::<Test>::get(&who).unwrap();
		assert_eq!(b.mode, Mode::Attached);
		assert_eq!(b.public.as_slice(), &pk[..]);

		// Second attach fails (already bound).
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
		Balances::make_free_balance_be(&who, 1_000);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		// Classic (curve) signed transfer -> rejected by EnforcePqMode.
		let call = transfer_call(curve(99), 100);
		let info = call.get_dispatch_info();
		let pipeline = (EnforcePqMode::<Test>::new(), AuthorizePq::<Test>::Disabled);
		let res = pipeline.dispatch_transaction(
			RawOrigin::Signed(who.clone()).into(),
			call,
			&info,
			0,
			EXT_VERSION,
		);
		assert_eq!(res, Err(PqError::Invalid(InvalidTransaction::BadSigner)));
	});
}

// ---- Test 3: PQ general tx succeeds; locks/holds preserved ----

#[test]
fn t3_pq_transfer_succeeds_preserving_lock() {
	new_test_ext().execute_with(|| {
		let who = curve(3);
		let (sk, pk) = keypair(33);
		Balances::make_free_balance_be(&who, 1_000);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));

		// A pre-existing stake-style lock that must survive the transfer.
		<Balances as LockableCurrency<_>>::set_lock(LOCK_ID, &who, 100, WithdrawReasons::all());
		assert_eq!(Balances::locks(&who).len(), 1);

		let dest = curve(98);
		let before = Balances::free_balance(&who);
		let call = transfer_call(dest.clone(), 200);
		let info = call.get_dispatch_info();
		let genesis = genesis_hash::<Test>();
		let sig = pq_signature(&sk, &who, &call, &genesis);

		let pipeline = pq_pipeline(who.clone(), None, &sig);
		let res =
			pipeline.dispatch_transaction(RawOrigin::None.into(), call, &info, 0, EXT_VERSION);
		assert!(matches!(res, Ok(Ok(_))), "PQ transfer should succeed: {res:?}");

		// Balance moved by exactly the transfer; lock intact; nonce bumped.
		assert_eq!(Balances::free_balance(&who), before - 200);
		assert_eq!(Balances::free_balance(&dest), 200);
		assert_eq!(Balances::locks(&who).len(), 1, "lock must be preserved");
		assert_eq!(Balances::locks(&who)[0].amount, 100);
		assert_eq!(System::account_nonce(&who), 1);
	});
}

// ---- Test 4: replay + wrong genesis ----

#[test]
fn t4_replay_and_wrong_genesis_fail() {
	new_test_ext().execute_with(|| {
		let who = curve(4);
		let (sk, pk) = keypair(44);
		Balances::make_free_balance_be(&who, 1_000);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));
		let genesis = genesis_hash::<Test>();

		// First PQ transfer succeeds (nonce 0 -> 1).
		let call = transfer_call(curve(97), 50);
		let info = call.get_dispatch_info();
		let sig = pq_signature(&sk, &who, &call, &genesis);
		let res = pq_pipeline(who.clone(), None, &sig).dispatch_transaction(
			RawOrigin::None.into(),
			call,
			&info,
			0,
			EXT_VERSION,
		);
		assert!(matches!(res, Ok(Ok(_))));

		// Replay the SAME signature (made for nonce 0; account is now at nonce 1).
		let call2 = transfer_call(curve(97), 50);
		let info2 = call2.get_dispatch_info();
		let replay = pq_pipeline(who.clone(), None, &sig).dispatch_transaction(
			RawOrigin::None.into(),
			call2,
			&info2,
			0,
			EXT_VERSION,
		);
		assert_eq!(replay, Err(PqError::Invalid(InvalidTransaction::BadProof)));

		// Wrong genesis hash: sign against a different chain id.
		let call3 = transfer_call(curve(97), 50);
		let info3 = call3.get_dispatch_info();
		let wrong = pq_signature(&sk, &who, &call3, &[0xABu8; 32]);
		let bad = pq_pipeline(who.clone(), None, &wrong).dispatch_transaction(
			RawOrigin::None.into(),
			call3,
			&info3,
			0,
			EXT_VERSION,
		);
		assert_eq!(bad, Err(PqError::Invalid(InvalidTransaction::BadProof)));
	});
}

// ---- Test 5: pure SLH-DSA account ----

#[test]
fn t5_pure_pq_account_transfer() {
	new_test_ext().execute_with(|| {
		let (sk, pk) = keypair(55);
		let account = AccountId32::new(derive_pure_pq_account(&pk));
		Balances::make_free_balance_be(&account, 1_000);
		assert!(PqBinding::<Test>::get(&account).is_none(), "pure PQ account has no binding");

		let dest = curve(96);
		let call = transfer_call(dest.clone(), 300);
		let info = call.get_dispatch_info();
		let genesis = genesis_hash::<Test>();
		let sig = pq_signature(&sk, &account, &call, &genesis);

		// public is required for a pure-PQ account (no binding to look up).
		let pipeline = pq_pipeline(account.clone(), Some(bpk(&pk)), &sig);
		let res =
			pipeline.dispatch_transaction(RawOrigin::None.into(), call, &info, 0, EXT_VERSION);
		assert!(matches!(res, Ok(Ok(_))), "pure PQ transfer should succeed: {res:?}");
		assert_eq!(Balances::free_balance(&dest), 300);
		assert_eq!(Balances::free_balance(&account), 700);
	});
}

// ---- Test 6: leaving PqOnly ----

#[test]
fn t6_leaving_pqonly_requires_pq_origin() {
	new_test_ext().execute_with(|| {
		let who = curve(6);
		let (sk, pk) = keypair(66);
		Balances::make_free_balance_be(&who, 1_000);
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));
		let genesis = genesis_hash::<Test>();

		// Curve-signed set_mode(Attached) -> blocked by EnforcePqMode.
		let call = RuntimeCall::PqGuard(crate::Call::set_mode { mode: Mode::Attached });
		let info = call.get_dispatch_info();
		let blocked = (EnforcePqMode::<Test>::new(), AuthorizePq::<Test>::Disabled)
			.dispatch_transaction(
				RawOrigin::Signed(who.clone()).into(),
				call,
				&info,
				0,
				EXT_VERSION,
			);
		assert_eq!(blocked, Err(PqError::Invalid(InvalidTransaction::BadSigner)));
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::PqOnly);

		// Same call via the PQ path -> succeeds.
		let call2 = RuntimeCall::PqGuard(crate::Call::set_mode { mode: Mode::Attached });
		let info2 = call2.get_dispatch_info();
		let sig = pq_signature(&sk, &who, &call2, &genesis);
		let ok = pq_pipeline(who.clone(), None, &sig).dispatch_transaction(
			RawOrigin::None.into(),
			call2,
			&info2,
			0,
			EXT_VERSION,
		);
		assert!(matches!(ok, Ok(Ok(_))), "PQ-authorized set_mode should succeed: {ok:?}");
		assert_eq!(PqBinding::<Test>::get(&who).unwrap().mode, Mode::Attached);
	});
}

// ---- Documented bypass (see BYPASS.md): not closed in v0 ----

/// v0 guards the *transaction signer*, not every origin path. A pre-existing
/// proxy (or scheduler/multisig/precompile path) can still act for a `PqOnly`
/// account because the PqOnly account is not the transaction signer. This test
/// is intentionally `#[ignore]`d: it documents a known, out-of-scope gap rather
/// than asserting protection we do not yet provide. See BYPASS.md.
#[test]
#[ignore = "documented v0 bypass: PQ-only guards the signer, not proxy/scheduler origin paths"]
fn bypass_proxy_is_not_closed() {
	// Closing this requires either gating proxy creation for PqOnly accounts or
	// making EnforcePqMode proxy-aware — an open RFC 165 / forum question.
}

// ---- Test 7: malformed inputs fail cheaply ----

#[test]
fn t7_malformed_inputs_fail() {
	new_test_ext().execute_with(|| {
		let who = curve(7);
		let (sk, pk) = keypair(77);
		Balances::make_free_balance_be(&who, 1_000);

		// Wrong public-key length on attach.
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
		// Unsupported scheme.
		assert_eq!(
			PqGuard::attach(RawOrigin::Signed(who.clone()).into(), 9, bpk(&pk), bsig(&pop)),
			Err(crate::Error::<Test>::UnsupportedScheme.into())
		);

		// Attach properly, go PqOnly, then present a garbage-length signature.
		attach(&who, &sk, &pk);
		assert_ok!(PqGuard::set_mode(RawOrigin::Signed(who.clone()).into(), Mode::PqOnly));
		let call = transfer_call(curve(95), 10);
		let info = call.get_dispatch_info();
		let junk = vec![0u8; 100]; // not 7856 bytes
		let res = pq_pipeline(who.clone(), None, &junk).dispatch_transaction(
			RawOrigin::None.into(),
			call,
			&info,
			0,
			EXT_VERSION,
		);
		assert_eq!(res, Err(PqError::Invalid(InvalidTransaction::BadProof)));
	});
}
