// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
//
// pallet-pq-guard: post-quantum account binding + a one-way "PQ-only" switch for
// Polkadot SDK, built entirely on public SDK APIs (no fork, no MultiSignature
// change). Scheme-agnostic; ships SLH-DSA-SHAKE-128s (FIPS 205). FN-DSA slots in
// later as another scheme id + PqVerify impl.
//
// v0 is "PQ-only for the transaction signer", NOT "PQ-secure". See BYPASS.md.
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;
use alloc::vec::Vec;

use codec::{Decode, Encode};
use sp_pq_verify::{blake2_256, PqVerify, SlhDsaShake128s};
use sp_runtime::traits::Zero;

pub mod extensions;
pub mod weights;
pub use weights::WeightInfo;

#[cfg(feature = "runtime-benchmarks")]
mod benchmarking;
#[cfg(test)]
mod mock;
#[cfg(test)]
mod tests;

pub use pallet::*;

/// Domain tag for the proof-of-possession signed at `attach`.
pub const PQ_ATTACH_DOMAIN: &[u8] = b"pq-attach:v0";
/// Domain tag used to derive a pure SLH-DSA account id from its public key.
pub const PURE_PQ_ACCOUNT_DOMAIN: &[u8] = b"pq:slh-dsa-shake-128s:v0";

/// Scheme id for SLH-DSA-SHAKE-128s (reserved: 2 = FN-DSA, later).
pub const SCHEME_SLH_DSA_SHAKE_128S: u8 = SlhDsaShake128s::SCHEME_ID;

/// Account mode. All three are enforced:
///  * `Attached`  — a PQ key is bound; classic (curve) signing still authorizes.
///  * `Hybrid`    — a classic-signed tx must ALSO carry a PQ co-signature over the
///                  same inherited implication (both keys required); a pure-PQ
///                  general transaction is rejected. See DECISIONS D9.
///  * `PqOnly`    — only the PQ key may authorize (classic signing rejected).
#[derive(
	Clone,
	Copy,
	PartialEq,
	Eq,
	Encode,
	Decode,
	codec::DecodeWithMemTracking,
	scale_info::TypeInfo,
	codec::MaxEncodedLen,
	Debug,
)]
pub enum Mode {
	/// A PQ key is bound; classic (curve) signing still authorizes.
	Attached,
	/// sr25519 + PQ hybrid: classic envelope AND a PQ co-signature required.
	Hybrid,
	/// Only the PQ key may authorize transactions for this account (one-way).
	PqOnly,
}

/// Returns the expected public-key length for a scheme, or `None` if unsupported.
pub fn scheme_pk_len(scheme: u8) -> Option<usize> {
	match scheme {
		SCHEME_SLH_DSA_SHAKE_128S => Some(SlhDsaShake128s::PK_LEN),
		_ => None,
	}
}

/// Scheme-agnostic verification dispatch. This is the single seam where a
/// `pq-host` host-function path would be swapped in (see `host/`); the default
/// is the in-runtime verifier.
pub fn pq_verify_dispatch(scheme: u8, sig: &[u8], msg: &[u8], pk: &[u8]) -> bool {
	match scheme {
		SCHEME_SLH_DSA_SHAKE_128S => SlhDsaShake128s::verify(sig, msg, pk),
		_ => false,
	}
}

/// Genesis block hash (binds signatures to one chain; anti cross-chain replay).
pub fn genesis_hash<T: frame_system::Config>() -> [u8; 32] {
	let zero = <frame_system::pallet_prelude::BlockNumberFor<T> as Zero>::zero();
	let h = frame_system::BlockHash::<T>::get(zero);
	let mut out = [0u8; 32];
	let r = h.as_ref();
	let n = r.len().min(32);
	out[..n].copy_from_slice(&r[..n]);
	out
}

/// Derive the 32-byte account id of a pure SLH-DSA account from its public key.
pub fn derive_pure_pq_account(public: &[u8]) -> [u8; 32] {
	let mut data = Vec::with_capacity(PURE_PQ_ACCOUNT_DOMAIN.len() + public.len());
	data.extend_from_slice(PURE_PQ_ACCOUNT_DOMAIN);
	data.extend_from_slice(public);
	blake2_256(&data)
}

/// The message a `pop_sig` must sign at `attach`:
/// `b"pq-attach:v0" || genesis_hash || who || public`.
pub fn attach_pop_message(genesis: &[u8; 32], who: &[u8], public: &[u8]) -> Vec<u8> {
	let mut m = Vec::with_capacity(PQ_ATTACH_DOMAIN.len() + 32 + who.len() + public.len());
	m.extend_from_slice(PQ_ATTACH_DOMAIN);
	m.extend_from_slice(genesis);
	m.extend_from_slice(who);
	m.extend_from_slice(public);
	m
}

/// Loosely-coupled view of an account's proxy delegates, so `pallet-pq-guard`
/// can close the proxy bypass (see BYPASS.md) without hard-depending on
/// `pallet-proxy`. The runtime wires this to `pallet_proxy::Proxies`; the mock
/// does the same with `pallet-proxy` in its test runtime. The default `()` impl
/// reports no delegates (for runtimes without a proxy pallet).
pub trait DelegateProvider<AccountId> {
	/// The accounts currently authorized to act on behalf of `who` (proxy delegates).
	fn delegates(who: &AccountId) -> Vec<AccountId>;
}

impl<AccountId> DelegateProvider<AccountId> for () {
	fn delegates(_who: &AccountId) -> Vec<AccountId> {
		Vec::new()
	}
}

#[frame_support::pallet]
pub mod pallet {
	use super::*;
	use frame_support::pallet_prelude::*;
	use frame_system::pallet_prelude::*;

	/// Bound public key length (SLH-DSA-SHAKE-128s is 32; 64 leaves room for
	/// future schemes).
	pub type MaxPublicLen = ConstU32<64>;
	/// Bound signature length (SLH-DSA-SHAKE-128s is 7856).
	pub type MaxSigLen = ConstU32<8192>;

	/// Stored binding for an account.
	#[derive(
		Clone, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen, Debug,
	)]
	#[scale_info(skip_type_params(T))]
	pub struct PqBindingInfo<T: Config> {
		/// Scheme id (e.g. 1 = SLH-DSA-SHAKE-128s).
		pub scheme: u8,
		/// The bound public key bytes.
		pub public: BoundedVec<u8, MaxPublicLen>,
		/// Account mode.
		pub mode: Mode,
		/// Block at which the binding was created / last mode change.
		pub since: BlockNumberFor<T>,
	}

	#[pallet::pallet]
	pub struct Pallet<T>(_);

	#[pallet::config]
	pub trait Config: frame_system::Config<RuntimeEvent: From<Event<Self>>> {
		/// Weight information.
		type WeightInfo: WeightInfo;
		/// How to enumerate an account's proxy delegates, used to close the proxy
		/// bypass when entering `PqOnly`/`Hybrid`. Use `()` if there is no proxy
		/// pallet. See `super::DelegateProvider` and BYPASS.md.
		type Delegates: super::DelegateProvider<Self::AccountId>;
	}

	/// Account -> PQ binding.
	#[pallet::storage]
	pub type PqBinding<T: Config> =
		StorageMap<_, Blake2_128Concat, T::AccountId, PqBindingInfo<T>, OptionQuery>;

	#[pallet::event]
	#[pallet::generate_deposit(pub(super) fn deposit_event)]
	pub enum Event<T: Config> {
		/// A PQ key was attached to an account. [account, scheme]
		Attached { account: T::AccountId, scheme: u8 },
		/// An account's mode changed. [account, mode]
		ModeChanged { account: T::AccountId, mode: Mode },
		/// A PQ binding was removed. [account]
		Detached { account: T::AccountId },
	}

	#[pallet::error]
	pub enum Error<T> {
		/// A binding already exists for this account.
		AlreadyBound,
		/// No binding exists for this account.
		NotBound,
		/// Unsupported scheme id.
		UnsupportedScheme,
		/// Public key length does not match the scheme.
		BadPublicLength,
		/// Proof-of-possession signature did not verify.
		BadProofOfPossession,
		/// Mode transition is not allowed.
		BadModeTransition,
		/// Entering `PqOnly`/`Hybrid` is blocked because the account has a proxy
		/// delegate that is not itself in a PQ-enforcing mode (PqOnly/Hybrid), which
		/// would otherwise let that delegate authorize classic transactions for this
		/// account via `pallet-proxy`. Remove the proxy or have the delegate switch
		/// to a PQ mode first. See BYPASS.md.
		ProxyBypassRisk,
	}

	#[pallet::call]
	impl<T: Config> Pallet<T>
	where
		T::AccountId: AsRef<[u8]>,
	{
		/// Attach a PQ public key to the caller's (curve) account, proving
		/// possession of the PQ secret key. Fails if a binding already exists.
		#[pallet::call_index(0)]
		#[pallet::weight(T::WeightInfo::attach())]
		pub fn attach(
			origin: OriginFor<T>,
			scheme: u8,
			public: BoundedVec<u8, MaxPublicLen>,
			pop_sig: BoundedVec<u8, MaxSigLen>,
		) -> DispatchResult {
			let who = ensure_signed(origin)?;
			ensure!(!PqBinding::<T>::contains_key(&who), Error::<T>::AlreadyBound);
			let pk_len = scheme_pk_len(scheme).ok_or(Error::<T>::UnsupportedScheme)?;
			ensure!(public.len() == pk_len, Error::<T>::BadPublicLength);

			let genesis = genesis_hash::<T>();
			let msg = attach_pop_message(&genesis, who.as_ref(), &public);
			ensure!(
				pq_verify_dispatch(scheme, &pop_sig, &msg, &public),
				Error::<T>::BadProofOfPossession
			);

			let now = frame_system::Pallet::<T>::block_number();
			PqBinding::<T>::insert(
				&who,
				PqBindingInfo::<T> { scheme, public, mode: Mode::Attached, since: now },
			);
			Self::deposit_event(Event::Attached { account: who, scheme });
			Ok(())
		}

		/// Change the caller account's mode.
		///
		/// Entering `PqOnly` is allowed from the curve key. Leaving `PqOnly`
		/// (and `detach`) is only reachable via a PQ-authorized origin, because a
		/// classic-signed transaction from a `PqOnly` account is rejected by the
		/// `EnforcePqMode` transaction extension before it ever reaches this call.
		#[pallet::call_index(1)]
		#[pallet::weight(T::WeightInfo::set_mode())]
		pub fn set_mode(origin: OriginFor<T>, mode: Mode) -> DispatchResult {
			let who = ensure_signed(origin)?;
			// Closing the proxy bypass (BYPASS.md): a classic-key proxy delegate could
			// otherwise authorize transactions for a PqOnly/Hybrid account via
			// `pallet-proxy`, since the signer check runs against the delegate's
			// origin. So entering PqOnly/Hybrid requires every delegate to itself be
			// in a PQ-enforcing mode (PqOnly or Hybrid); otherwise the account must
			// remove the proxy or have the delegate switch first.
			if matches!(mode, Mode::PqOnly | Mode::Hybrid) {
				for delegate in T::Delegates::delegates(&who) {
					let delegate_pq_enforcing = PqBinding::<T>::get(&delegate)
						.map(|b| matches!(b.mode, Mode::PqOnly | Mode::Hybrid))
						.unwrap_or(false);
					ensure!(delegate_pq_enforcing, Error::<T>::ProxyBypassRisk);
				}
			}
			PqBinding::<T>::try_mutate(&who, |maybe| -> DispatchResult {
				let info = maybe.as_mut().ok_or(Error::<T>::NotBound)?;
				info.mode = mode;
				info.since = frame_system::Pallet::<T>::block_number();
				Ok(())
			})?;
			Self::deposit_event(Event::ModeChanged { account: who, mode });
			Ok(())
		}

		/// Remove the caller account's PQ binding. Subject to the same
		/// signer-enforced rule as leaving `PqOnly` (see `set_mode`).
		#[pallet::call_index(2)]
		#[pallet::weight(T::WeightInfo::detach())]
		pub fn detach(origin: OriginFor<T>) -> DispatchResult {
			let who = ensure_signed(origin)?;
			ensure!(PqBinding::<T>::contains_key(&who), Error::<T>::NotBound);
			PqBinding::<T>::remove(&who);
			Self::deposit_event(Event::Detached { account: who });
			Ok(())
		}
	}
}
