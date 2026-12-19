// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Transaction extensions:
//  * `EnforcePqMode`  — rejects a classic-signed tx from a `PqOnly` account.
//  * `AuthorizePq`    — authorizes a general transaction via a PQ signature.
//
// Pipeline order (DECISIONS.md): `(EnforcePqMode, AuthorizePq[, CheckNonce...])`.
// `EnforcePqMode` runs first and inspects an already-`Signed` origin (classic
// path). General transactions arrive with a `None` origin, pass through
// `EnforcePqMode`, and are authorized by `AuthorizePq`.
use crate::{
	authorize_tx_message, derive_pure_pq_account, genesis_hash, pallet::MaxPublicLen,
	pallet::MaxSigLen, pq_verify_dispatch, scheme_pk_len, Config, Mode, PqBinding, WeightInfo,
	SCHEME_SLH_DSA_SHAKE_128S,
};
use codec::{Decode, DecodeWithMemTracking, Encode};
use frame_support::{pallet_prelude::TransactionSource, traits::OriginTrait, BoundedVec};
use frame_support::weights::Weight;
use scale_info::TypeInfo;
use sp_runtime::{
	impl_tx_ext_default,
	traits::{
		transaction_extension::TransactionExtension, AsSystemOriginSigner,
		AsTransactionAuthorizedOrigin, DispatchInfoOf, Dispatchable,
	},
	transaction_validity::{InvalidTransaction, TransactionValidityError, ValidTransaction},
};

// --------------------------------------------------------------------------
// EnforcePqMode
// --------------------------------------------------------------------------

/// Rejects a classic (curve) signed transaction whose signer is in `PqOnly`
/// mode. Must be placed *before* `AuthorizePq` in the pipeline.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Eq, PartialEq, TypeInfo, Default)]
#[scale_info(skip_type_params(T))]
pub struct EnforcePqMode<T>(core::marker::PhantomData<T>);

impl<T> EnforcePqMode<T> {
	/// Construct the extension.
	pub fn new() -> Self {
		Self(core::marker::PhantomData)
	}
}

impl<T> core::fmt::Debug for EnforcePqMode<T> {
	fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
		write!(f, "EnforcePqMode")
	}
}

impl<T, Call> TransactionExtension<Call> for EnforcePqMode<T>
where
	T: Config + Send + Sync,
	Call: Dispatchable<RuntimeOrigin = <T as frame_system::Config>::RuntimeOrigin>,
	<Call as Dispatchable>::RuntimeOrigin:
		AsSystemOriginSigner<T::AccountId> + AsTransactionAuthorizedOrigin + Clone,
{
	const IDENTIFIER: &'static str = "EnforcePqMode";
	type Implicit = ();
	type Val = ();
	type Pre = ();

	fn weight(&self, _call: &Call) -> Weight {
		T::WeightInfo::enforce_pq_mode()
	}

	fn validate(
		&self,
		origin: <Call as Dispatchable>::RuntimeOrigin,
		_call: &Call,
		_info: &DispatchInfoOf<Call>,
		_len: usize,
		_self_implicit: Self::Implicit,
		_inherited_implication: &impl Encode,
		_source: TransactionSource,
	) -> Result<
		(ValidTransaction, Self::Val, <Call as Dispatchable>::RuntimeOrigin),
		TransactionValidityError,
	> {
		// Only classic-signed transactions carry a system signer at this point.
		if let Some(who) = origin.as_system_origin_signer() {
			if let Some(binding) = PqBinding::<T>::get(who) {
				if binding.mode == Mode::PqOnly {
					// The signer switched to PQ-only: classic signing is no
					// longer accepted for this account.
					return Err(InvalidTransaction::BadSigner.into());
				}
			}
		}
		Ok((ValidTransaction::default(), (), origin))
	}

	impl_tx_ext_default!(Call; prepare);
}

// --------------------------------------------------------------------------
// AuthorizePq
// --------------------------------------------------------------------------

/// Authorizes a general transaction with a post-quantum signature, setting the
/// origin to `Signed(account)` on success.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Eq, PartialEq, TypeInfo)]
#[scale_info(skip_type_params(T))]
pub enum AuthorizePq<T: Config> {
	/// Passthrough — used by classic signed transactions.
	Disabled,
	/// Authorize `account` via `signature` under `scheme`.
	Authorize {
		/// Account to authorize as the transaction origin.
		account: T::AccountId,
		/// Scheme id (e.g. 1 = SLH-DSA-SHAKE-128s).
		scheme: u8,
		/// Public key. Required for a pure-PQ account; optional (and checked
		/// against the binding) for an already-bound account.
		public: Option<BoundedVec<u8, MaxPublicLen>>,
		/// The PQ signature over `authorize_tx_message(..)`.
		signature: BoundedVec<u8, MaxSigLen>,
	},
}

impl<T: Config> Default for AuthorizePq<T> {
	fn default() -> Self {
		Self::Disabled
	}
}

impl<T: Config> AuthorizePq<T> {
	/// Construct an authorizing instance.
	pub fn authorize(
		account: T::AccountId,
		scheme: u8,
		public: Option<BoundedVec<u8, MaxPublicLen>>,
		signature: BoundedVec<u8, MaxSigLen>,
	) -> Self {
		Self::Authorize { account, scheme, public, signature }
	}
}

impl<T: Config> core::fmt::Debug for AuthorizePq<T> {
	fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
		match self {
			Self::Disabled => write!(f, "AuthorizePq::Disabled"),
			Self::Authorize { .. } => write!(f, "AuthorizePq::Authorize"),
		}
	}
}

impl<T, Call> TransactionExtension<Call> for AuthorizePq<T>
where
	T: Config + Send + Sync,
	Call: Dispatchable<RuntimeOrigin = <T as frame_system::Config>::RuntimeOrigin>,
	<Call as Dispatchable>::RuntimeOrigin: OriginTrait<AccountId = T::AccountId>
		+ AsTransactionAuthorizedOrigin
		+ Clone,
	T::AccountId: AsRef<[u8]>,
{
	const IDENTIFIER: &'static str = "AuthorizePq";
	type Implicit = ();
	// Carries the authorized account to `prepare` so the nonce can be bumped.
	type Val = Option<T::AccountId>;
	type Pre = ();

	fn weight(&self, _call: &Call) -> Weight {
		match self {
			Self::Authorize { .. } => T::WeightInfo::authorize_pq(),
			Self::Disabled => Weight::zero(),
		}
	}

	fn validate(
		&self,
		mut origin: <Call as Dispatchable>::RuntimeOrigin,
		_call: &Call,
		_info: &DispatchInfoOf<Call>,
		_len: usize,
		_self_implicit: Self::Implicit,
		inherited_implication: &impl Encode,
		_source: TransactionSource,
	) -> Result<
		(ValidTransaction, Self::Val, <Call as Dispatchable>::RuntimeOrigin),
		TransactionValidityError,
	> {
		let (account, scheme, public, signature) = match self {
			Self::Disabled => return Ok((ValidTransaction::default(), None, origin)),
			Self::Authorize { account, scheme, public, signature } => {
				(account, *scheme, public, signature)
			},
		};

		// This extension authorizes general transactions; the origin must not
		// already be authorized by something earlier.
		if origin.is_transaction_authorized() {
			return Err(InvalidTransaction::BadSigner.into());
		}

		// Resolve the public key and effective scheme.
		let pk: alloc::vec::Vec<u8> = match PqBinding::<T>::get(account) {
			Some(binding) => {
				if scheme != binding.scheme {
					return Err(InvalidTransaction::BadProof.into());
				}
				if let Some(p) = public {
					if p.as_slice() != binding.public.as_slice() {
						return Err(InvalidTransaction::BadProof.into());
					}
				}
				binding.public.to_vec()
			},
			None => {
				// Pure-PQ account: no binding required, but the account id must
				// be the derivation of the supplied public key.
				if scheme != SCHEME_SLH_DSA_SHAKE_128S {
					return Err(InvalidTransaction::BadProof.into());
				}
				let p = public.as_ref().ok_or(InvalidTransaction::BadProof)?;
				let derived = derive_pure_pq_account(p);
				if account.as_ref() != &derived[..] {
					return Err(InvalidTransaction::BadSigner.into());
				}
				p.to_vec()
			},
		};

		// Length sanity before verifying.
		match scheme_pk_len(scheme) {
			Some(len) if len == pk.len() => {},
			_ => return Err(InvalidTransaction::BadProof.into()),
		}

		// Build the signed message: domain-separated, genesis-bound, and nonce-
		// bound (replay protection).
		let genesis = genesis_hash::<T>();
		let nonce = frame_system::Pallet::<T>::account_nonce(account);
		let inherited = inherited_implication.encode();
		let msg = authorize_tx_message(scheme, &genesis, &inherited, &nonce.encode());

		if !pq_verify_dispatch(scheme, signature, &msg, &pk) {
			return Err(InvalidTransaction::BadProof.into());
		}

		// Success: set the origin to the authorized account.
		origin.set_caller_from_signed(account.clone());
		Ok((ValidTransaction::default(), Some(account.clone()), origin))
	}

	fn prepare(
		self,
		val: Self::Val,
		_origin: &<Call as Dispatchable>::RuntimeOrigin,
		_call: &Call,
		_info: &DispatchInfoOf<Call>,
		_len: usize,
	) -> Result<Self::Pre, TransactionValidityError> {
		// Advance the account nonce so the same PQ transaction cannot be replayed.
		if let Some(account) = val {
			frame_system::Pallet::<T>::inc_account_nonce(&account);
		}
		Ok(())
	}
}
