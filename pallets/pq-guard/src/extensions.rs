// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// `PqAuthorize` — a single transaction extension that both enforces the one-way
// "PQ-only" switch AND authorizes general transactions with a post-quantum
// signature. It must be placed **FIRST** in the runtime's transaction-extension
// tuple, ahead of `CheckNonce`, `CheckMortality`, `CheckGenesis` and
// `ChargeTransactionPayment` (see DECISIONS.md D7).
//
// Because it is first, the `inherited_implication` it verifies already contains
// the call plus the explicit *and* implicit data of every following extension —
// so the PQ signature commits to the **nonce, mortality era (and its block
// hash), genesis hash and tip** with no bespoke per-field handling.
//
// Behaviour:
//  * classic (curve) `Signed(who)` origin + `who` is `PqOnly`  -> reject `BadSigner`
//  * general transaction (`None` origin) with a PQ payload       -> verify the PQ
//    signature over the inherited implication and set `Signed(account)`
//  * anything else                                               -> pass through
use crate::{
	derive_pure_pq_account, genesis_hash, pallet::MaxPublicLen, pallet::MaxSigLen,
	pq_verify_dispatch, scheme_pk_len, Config, Mode, PqBinding, WeightInfo,
	SCHEME_SLH_DSA_SHAKE_128S,
};
use codec::{Decode, DecodeWithMemTracking, Encode};
use frame_support::weights::Weight;
use frame_support::{traits::OriginTrait, BoundedVec};
use scale_info::TypeInfo;
use sp_pq_verify::pq_message;
use sp_runtime::{
	impl_tx_ext_default,
	traits::{
		transaction_extension::TransactionExtension, AsSystemOriginSigner,
		AsTransactionAuthorizedOrigin, DispatchInfoOf, Dispatchable,
	},
	transaction_validity::{InvalidTransaction, TransactionValidityError, ValidTransaction},
};

/// Merged PQ-only enforcement + general-transaction PQ authorization.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Eq, PartialEq, TypeInfo)]
#[scale_info(skip_type_params(T))]
pub enum PqAuthorize<T: Config> {
	/// Passthrough — used by classic (envelope-signed) transactions. The
	/// `PqOnly` check still runs against the already-`Signed` origin.
	Disabled,
	/// Authorize `account` as the origin of a general transaction via `signature`.
	Authorize {
		/// Account to authorize as the transaction origin.
		account: T::AccountId,
		/// Scheme id (e.g. 1 = SLH-DSA-SHAKE-128s).
		scheme: u8,
		/// Public key. Required for a pure-PQ account; optional (checked against
		/// the binding) for an already-bound account.
		public: Option<BoundedVec<u8, MaxPublicLen>>,
		/// The PQ signature over `pq_message(scheme, genesis, inherited_implication)`.
		signature: BoundedVec<u8, MaxSigLen>,
	},
}

impl<T: Config> Default for PqAuthorize<T> {
	fn default() -> Self {
		Self::Disabled
	}
}

impl<T: Config> PqAuthorize<T> {
	/// Construct an authorizing instance.
	pub fn authorize(
		account: T::AccountId,
		scheme: u8,
		public: Option<BoundedVec<u8, MaxPublicLen>>,
		signature: BoundedVec<u8, MaxSigLen>,
	) -> Self {
		Self::Authorize { account, scheme, public, signature }
	}

	/// Construct a passthrough instance (classic transactions).
	pub fn disabled() -> Self {
		Self::Disabled
	}
}

impl<T: Config> core::fmt::Debug for PqAuthorize<T> {
	fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
		match self {
			Self::Disabled => write!(f, "PqAuthorize::Disabled"),
			Self::Authorize { .. } => write!(f, "PqAuthorize::Authorize"),
		}
	}
}

impl<T, Call> TransactionExtension<Call> for PqAuthorize<T>
where
	T: Config + Send + Sync,
	Call: Dispatchable<RuntimeOrigin = <T as frame_system::Config>::RuntimeOrigin>,
	<Call as Dispatchable>::RuntimeOrigin: OriginTrait<AccountId = T::AccountId>
		+ AsSystemOriginSigner<T::AccountId>
		+ AsTransactionAuthorizedOrigin
		+ Clone,
	T::AccountId: AsRef<[u8]>,
{
	const IDENTIFIER: &'static str = "PqAuthorize";
	type Implicit = ();
	type Val = ();
	type Pre = ();

	fn weight(&self, _call: &Call) -> Weight {
		match self {
			Self::Authorize { .. } => T::WeightInfo::pq_authorize(),
			// Passthrough still performs the `PqOnly` storage read for a
			// classic-signed origin.
			Self::Disabled => T::WeightInfo::enforce_pq_mode(),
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
		_source: frame_support::pallet_prelude::TransactionSource,
	) -> Result<
		(ValidTransaction, Self::Val, <Call as Dispatchable>::RuntimeOrigin),
		TransactionValidityError,
	> {
		// --- Classic (envelope-signed) path: origin is already `Signed(who)`. ---
		if let Some(who) = origin.as_system_origin_signer() {
			if let Some(binding) = PqBinding::<T>::get(who) {
				match binding.mode {
					// PQ-only: classic signing is no longer accepted.
					Mode::PqOnly => return Err(InvalidTransaction::BadSigner.into()),
					// Hybrid: the classic-signed transaction MUST also carry a PQ
					// co-signature (in `PqAuthorize::Authorize`, addressed to `who`)
					// over the *same* inherited implication, verified against the
					// bound key. Classic-only (or a mismatched co-signature) is
					// rejected. See DECISIONS D9.
					Mode::Hybrid => {
						let signature = match self {
							Self::Authorize { account, scheme, public, signature }
								if account == who
									&& *scheme == binding.scheme
									&& public
										.as_ref()
										.map_or(true, |p| p.as_slice() == binding.public.as_slice()) =>
							{
								signature
							},
							// No PQ co-signature, wrong account/scheme/key -> reject.
							_ => return Err(InvalidTransaction::BadSigner.into()),
						};
						let genesis = genesis_hash::<T>();
						let msg = inherited_implication
							.using_encoded(|b| pq_message(binding.scheme, &genesis, b));
						if !pq_verify_dispatch(
							binding.scheme,
							signature,
							&msg,
							binding.public.as_slice(),
						) {
							return Err(InvalidTransaction::BadProof.into());
						}
						// Both the sr25519 envelope and the PQ co-signature are valid.
						return Ok((ValidTransaction::default(), (), origin));
					},
					// Attached: classic signing alone authorizes.
					Mode::Attached => {},
				}
			}
			return Ok((ValidTransaction::default(), (), origin));
		}

		// --- General-transaction path: origin is `None`. ---
		let (account, scheme, public, signature) = match self {
			Self::Disabled => return Ok((ValidTransaction::default(), (), origin)),
			Self::Authorize { account, scheme, public, signature } => {
				(account, *scheme, public, signature)
			}
		};

		// Resolve the public key and effective scheme.
		let pk: alloc::vec::Vec<u8> = match PqBinding::<T>::get(account) {
			Some(binding) => {
				// A Hybrid account must transact via the classic-envelope + PQ
				// co-signature path; a pure-PQ general transaction is NOT enough
				// (it carries only one of the two required keys). See DECISIONS D9.
				if binding.mode == Mode::Hybrid {
					return Err(InvalidTransaction::BadSigner.into());
				}
				if scheme != binding.scheme {
					return Err(InvalidTransaction::BadProof.into());
				}
				if let Some(p) = public {
					if p.as_slice() != binding.public.as_slice() {
						return Err(InvalidTransaction::BadProof.into());
					}
				}
				binding.public.to_vec()
			}
			None => {
				// Pure-PQ account: the account id must be the derivation of the
				// supplied public key.
				if scheme != SCHEME_SLH_DSA_SHAKE_128S {
					return Err(InvalidTransaction::BadProof.into());
				}
				let p = public.as_ref().ok_or(InvalidTransaction::BadProof)?;
				let derived = derive_pure_pq_account(p);
				if account.as_ref() != &derived[..] {
					return Err(InvalidTransaction::BadSigner.into());
				}
				p.to_vec()
			}
		};

		match scheme_pk_len(scheme) {
			Some(len) if len == pk.len() => {}
			_ => return Err(InvalidTransaction::BadProof.into()),
		}

		// The signature commits to the *entire* inherited implication (call +
		// all following extensions' explicit and implicit data: nonce, mortality,
		// genesis, tip). `pq_message` adds domain + scheme + genesis separation.
		let genesis = genesis_hash::<T>();
		let msg = inherited_implication.using_encoded(|b| pq_message(scheme, &genesis, b));

		if !pq_verify_dispatch(scheme, signature, &msg, &pk) {
			return Err(InvalidTransaction::BadProof.into());
		}

		origin.set_caller_from_signed(account.clone());
		Ok((ValidTransaction::default(), (), origin))
	}

	impl_tx_ext_default!(Call; prepare);
}
