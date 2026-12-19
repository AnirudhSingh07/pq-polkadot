// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// frame-benchmarking v2 benchmarks for pallet-pq-guard and its extensions.
// The dominant cost is one SLH-DSA-SHAKE-128s verify in `attach` (PoP) and in
// the `AuthorizePq` extension (per transaction).
#![cfg(feature = "runtime-benchmarks")]

extern crate alloc;
use super::*;
use crate::extensions::{AuthorizePq, EnforcePqMode};
use alloc::vec;
use frame_benchmarking::v2::*;
use frame_support::{dispatch::GetDispatchInfo, traits::OriginTrait, BoundedVec};
use frame_system::RawOrigin;
use slh_dsa::{
	signature::{Keypair, Signer},
	Shake128s, SigningKey,
};
use sp_runtime::{
	generic::ExtensionVersion,
	traits::{AsTransactionAuthorizedOrigin, DispatchInfoOf, DispatchTransaction, Dispatchable},
	transaction_validity::TransactionSource,
};

const SCHEME: u8 = SCHEME_SLH_DSA_SHAKE_128S;

fn kp(seed: u8) -> (SigningKey<Shake128s>, Vec<u8>) {
	let s = [seed; 48];
	let sk = SigningKey::<Shake128s>::slh_keygen_internal(&s[0..16], &s[16..32], &s[32..48]);
	let pk = sk.verifying_key().to_bytes().as_slice().to_vec();
	(sk, pk)
}

fn account_from_bytes<T: Config>(b: [u8; 32]) -> T::AccountId
where
	T::AccountId: codec::Decode,
{
	T::AccountId::decode(&mut &b[..]).expect("32-byte account id")
}

#[benchmarks(
	where
		T: Config + Send + Sync,
		T::AccountId: AsRef<[u8]> + codec::Decode,
		T::RuntimeCall: Dispatchable<Info = frame_support::dispatch::DispatchInfo>
			+ frame_support::dispatch::GetDispatchInfo
			+ From<frame_system::Call<T>>,
		<T::RuntimeCall as Dispatchable>::RuntimeOrigin:
			frame_support::traits::OriginTrait<AccountId = T::AccountId>
			+ AsTransactionAuthorizedOrigin
			+ sp_runtime::traits::AsSystemOriginSigner<T::AccountId>
			+ Clone,
)]
mod benchmarks {
	use super::*;

	#[benchmark]
	fn attach() -> Result<(), BenchmarkError> {
		let (sk, pk) = kp(1);
		let who = account_from_bytes::<T>([7u8; 32]);
		let genesis = genesis_hash::<T>();
		let pop = sk
			.sign(&attach_pop_message(&genesis, who.as_ref(), &pk))
			.to_bytes()
			.as_slice()
			.to_vec();
		let public: BoundedVec<_, _> = pk.try_into().unwrap();
		let sig: BoundedVec<_, _> = pop.try_into().unwrap();

		#[extrinsic_call]
		_(RawOrigin::Signed(who.clone()), SCHEME, public, sig);

		assert!(PqBinding::<T>::contains_key(&who));
		Ok(())
	}

	#[benchmark]
	fn set_mode() -> Result<(), BenchmarkError> {
		let (sk, pk) = kp(2);
		let who = account_from_bytes::<T>([8u8; 32]);
		let genesis = genesis_hash::<T>();
		let pop = sk
			.sign(&attach_pop_message(&genesis, who.as_ref(), &pk))
			.to_bytes()
			.as_slice()
			.to_vec();
		Pallet::<T>::attach(
			RawOrigin::Signed(who.clone()).into(),
			SCHEME,
			pk.try_into().unwrap(),
			pop.try_into().unwrap(),
		)?;

		#[extrinsic_call]
		_(RawOrigin::Signed(who.clone()), Mode::PqOnly);

		assert_eq!(PqBinding::<T>::get(&who).unwrap().mode, Mode::PqOnly);
		Ok(())
	}

	#[benchmark]
	fn detach() -> Result<(), BenchmarkError> {
		let (sk, pk) = kp(3);
		let who = account_from_bytes::<T>([9u8; 32]);
		let genesis = genesis_hash::<T>();
		let pop = sk
			.sign(&attach_pop_message(&genesis, who.as_ref(), &pk))
			.to_bytes()
			.as_slice()
			.to_vec();
		Pallet::<T>::attach(
			RawOrigin::Signed(who.clone()).into(),
			SCHEME,
			pk.try_into().unwrap(),
			pop.try_into().unwrap(),
		)?;

		#[extrinsic_call]
		_(RawOrigin::Signed(who.clone()));

		assert!(!PqBinding::<T>::contains_key(&who));
		Ok(())
	}

	/// Weight of the `EnforcePqMode` check on the passing (Attached) path, which
	/// performs the storage read (worst case before rejection).
	#[benchmark]
	fn enforce_pq_mode() -> Result<(), BenchmarkError> {
		let (sk, pk) = kp(4);
		let who = account_from_bytes::<T>([10u8; 32]);
		let genesis = genesis_hash::<T>();
		let pop = sk
			.sign(&attach_pop_message(&genesis, who.as_ref(), &pk))
			.to_bytes()
			.as_slice()
			.to_vec();
		Pallet::<T>::attach(
			RawOrigin::Signed(who.clone()).into(),
			SCHEME,
			pk.try_into().unwrap(),
			pop.try_into().unwrap(),
		)?;

		let ext = EnforcePqMode::<T>::new();
		let call: T::RuntimeCall = frame_system::Call::remark { remark: vec![] }.into();
		let info = call.get_dispatch_info();
		let origin = <T::RuntimeCall as Dispatchable>::RuntimeOrigin::signed(who);

		#[block]
		{
			ext.validate_only(origin, &call, &info, 0, TransactionSource::External, 0)
				.expect("passes for attached account");
		}
		Ok(())
	}

	/// Weight of `AuthorizePq` — one PQ verify + origin set.
	#[benchmark]
	fn authorize_pq() -> Result<(), BenchmarkError> {
		let (sk, pk) = kp(5);
		let acc_bytes = derive_pure_pq_account(&pk);
		let account = account_from_bytes::<T>(acc_bytes);

		let call: T::RuntimeCall = frame_system::Call::remark { remark: vec![] }.into();
		let info: DispatchInfoOf<T::RuntimeCall> = call.get_dispatch_info();
		let ext_version: ExtensionVersion = 0;
		let genesis = genesis_hash::<T>();
		let core = (ext_version, &call).encode();
		let nonce = frame_system::Pallet::<T>::account_nonce(&account);
		let msg = authorize_tx_message(SCHEME, &genesis, &core, &nonce.encode());
		let sig = sk.sign(&msg).to_bytes().as_slice().to_vec();

		let public: BoundedVec<_, _> = pk.try_into().unwrap();
		let signature: BoundedVec<_, _> = sig.try_into().unwrap();
		let ext = AuthorizePq::<T>::authorize(account.clone(), SCHEME, Some(public), signature);
		let origin = <T::RuntimeCall as Dispatchable>::RuntimeOrigin::none();

		#[block]
		{
			let (_, _, o) = ext
				.validate_only(origin, &call, &info, 0, TransactionSource::External, ext_version)
				.expect("valid PQ signature authorizes");
			assert!(o.is_transaction_authorized());
		}
		Ok(())
	}

	impl_benchmark_test_suite!(Pallet, crate::mock::new_test_ext(), crate::mock::Test);
}
