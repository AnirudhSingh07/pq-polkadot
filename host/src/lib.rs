// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
//
// Feature-gated SLH-DSA-SHAKE-128s host function, following the style of the EC
// and BLS host functions in polkadot-sdk (RFC-0163 / RFC-0156). The host
// function is backed by the same `sp-pq-verify` implementation, so native and
// in-runtime verification agree by construction.
//
// Node wiring is NOT on the critical path: the `#[runtime_interface]` here is a
// compiling, unit-tested interface. To actually execute the host call inside a
// node, register `pq_crypto::HostFunctions` with the executor and build the
// runtime with the `pq-host` feature. (Status: node wiring pending — see
// WORKLOG.md.)
#![cfg_attr(not(feature = "std"), no_std)]

use sp_pq_verify::PqVerify;
use sp_runtime_interface::{
	pass_by::{PassFatPointerAndRead, PassPointerAndRead},
	runtime_interface,
};

/// PQ crypto host interface.
#[runtime_interface]
pub trait PqCrypto {
	/// Verify an SLH-DSA-SHAKE-128s signature. Returns `false` on any malformed
	/// input (never panics). `pk` is exactly 32 bytes; `sig` is 7856 bytes.
	fn slh_dsa_shake128s_verify(
		sig: PassFatPointerAndRead<&[u8]>,
		msg: PassFatPointerAndRead<&[u8]>,
		pk: PassPointerAndRead<&[u8; 32], 32>,
	) -> bool {
		sp_pq_verify::SlhDsaShake128s::verify(sig, msg, pk)
	}
}

/// Runtime-side verifier. Calls the host function when built with `pq-host`,
/// otherwise uses the in-runtime verifier (the default).
pub fn verify_slh_dsa_shake128s(sig: &[u8], msg: &[u8], pk: &[u8]) -> bool {
	#[cfg(feature = "pq-host")]
	{
		// The host function takes a fixed 32-byte public key.
		match <&[u8; 32]>::try_from(pk) {
			Ok(pk32) => pq_crypto::slh_dsa_shake128s_verify(sig, msg, pk32),
			Err(_) => false,
		}
	}
	#[cfg(not(feature = "pq-host"))]
	{
		sp_pq_verify::SlhDsaShake128s::verify(sig, msg, pk)
	}
}

#[cfg(all(test, feature = "std"))]
mod tests {
	use super::*;
	use slh_dsa::{
		signature::{Keypair, Signer},
		Shake128s, SigningKey,
	};

	fn keypair() -> (SigningKey<Shake128s>, [u8; 32]) {
		let seed = [3u8; 48];
		let sk = SigningKey::<Shake128s>::slh_keygen_internal(
			&seed[0..16],
			&seed[16..32],
			&seed[32..48],
		);
		let mut pk = [0u8; 32];
		pk.copy_from_slice(sk.verifying_key().to_bytes().as_slice());
		(sk, pk)
	}

	#[test]
	fn host_fn_verifies_like_in_runtime() {
		let (sk, pk) = keypair();
		let msg = b"host-fn roundtrip";
		let sig = sk.sign(msg).to_bytes().as_slice().to_vec();

		// Direct host-function call (native path).
		assert!(pq_crypto::slh_dsa_shake128s_verify(&sig, msg, &pk));
		// Runtime-side wrapper (in-runtime, default features).
		assert!(verify_slh_dsa_shake128s(&sig, msg, &pk));
		// Negative + malformed never panic.
		assert!(!pq_crypto::slh_dsa_shake128s_verify(&sig, b"other", &pk));
		assert!(!pq_crypto::slh_dsa_shake128s_verify(&sig[..10], msg, &pk));
		// Wrong-length pk is rejected by the runtime-side wrapper.
		assert!(!verify_slh_dsa_shake128s(&sig, msg, &pk[..16]));
	}
}
