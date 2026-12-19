// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
//
// sp-pq-verify: no_std post-quantum signature verification for Polkadot SDK.
//
// Provides a scheme-agnostic `PqVerify` trait and an `SlhDsaShake128s`
// implementation (FIPS 205 final), plus a domain-separated message helper.
// Designed so FN-DSA (Falcon) can be added later as another `PqVerify` impl.
#![cfg_attr(not(feature = "std"), no_std)]

use blake2::{
    digest::{consts::U32, Digest},
    Blake2b,
};
use slh_dsa::{Shake128s, Signature, VerifyingKey};

type Blake2b256 = Blake2b<U32>;

/// Scheme-agnostic post-quantum verification interface.
///
/// Every implementation MUST:
/// * reject wrong-length inputs *before* doing any hashing, and
/// * never panic — return `false` on any malformed input.
pub trait PqVerify {
    /// Stable on-chain identifier for the scheme (SCALE-encoded as a `u8`).
    const SCHEME_ID: u8;
    /// Public-key length in bytes.
    const PK_LEN: usize;
    /// Signature length in bytes.
    const SIG_LEN: usize;

    /// Verify `sig` over `msg` under `pk`. Returns `false` on any error.
    fn verify(sig: &[u8], msg: &[u8], pk: &[u8]) -> bool;
}

/// SLH-DSA-SHAKE-128s (FIPS 205, "small" parameter set) over the pure
/// (empty-context) variant. Backed by the RustCrypto `slh-dsa` crate.
pub struct SlhDsaShake128s;

impl SlhDsaShake128s {
    /// FIPS 205 Table 2 sizes for SLH-DSA-SHAKE-128s.
    pub const PK_LEN: usize = 32;
    pub const SIG_LEN: usize = 7856;
    pub const SK_LEN: usize = 64;
    /// Scheme id used across the toolkit (reserved: 2 = FN-DSA, later).
    pub const SCHEME_ID: u8 = 1;
}

impl PqVerify for SlhDsaShake128s {
    const SCHEME_ID: u8 = Self::SCHEME_ID;
    const PK_LEN: usize = Self::PK_LEN;
    const SIG_LEN: usize = Self::SIG_LEN;

    fn verify(sig: &[u8], msg: &[u8], pk: &[u8]) -> bool {
        // Length checks FIRST — before any parsing or hashing.
        if pk.len() != Self::PK_LEN || sig.len() != Self::SIG_LEN {
            return false;
        }
        // Parse public key and signature; bail (false) on any error.
        let vk = match VerifyingKey::<Shake128s>::try_from(pk) {
            Ok(vk) => vk,
            Err(_) => return false,
        };
        let signature = match Signature::<Shake128s>::try_from(sig) {
            Ok(s) => s,
            Err(_) => return false,
        };
        // Pure SLH-DSA verification (empty context). `Verifier::verify`
        // returns Err on failure; map to bool. Never panics.
        use slh_dsa::signature::Verifier;
        vk.verify(msg, &signature).is_ok()
    }
}

/// `blake2_256` matching Substrate's hasher (Blake2b with a 256-bit digest).
pub fn blake2_256(data: &[u8]) -> [u8; 32] {
    let mut h = Blake2b256::new();
    h.update(data);
    let out = h.finalize();
    let mut res = [0u8; 32];
    res.copy_from_slice(&out);
    res
}

/// Domain tag for the per-transaction signed message.
pub const PQ_TX_DOMAIN: &[u8; 8] = b"pq-tx:v0";

/// Length of the domain-separated transaction message produced by
/// [`pq_message`]: `8 (domain) + 1 (scheme) + 32 (genesis) + 32 (payload hash)`.
pub const PQ_MESSAGE_LEN: usize = 8 + 1 + 32 + 32;

/// Build the domain-separated message that a PQ transaction signature covers:
///
/// `pq_message(scheme_id, genesis_hash, payload)
///     = b"pq-tx:v0" || scheme_id || genesis_hash || blake2_256(payload)`
///
/// Fixed-size (73 bytes) — no allocation, usable in `no_std` without `alloc`.
pub fn pq_message(scheme_id: u8, genesis_hash: &[u8; 32], payload: &[u8]) -> [u8; PQ_MESSAGE_LEN] {
    let mut out = [0u8; PQ_MESSAGE_LEN];
    out[0..8].copy_from_slice(PQ_TX_DOMAIN);
    out[8] = scheme_id;
    out[9..41].copy_from_slice(genesis_hash);
    out[41..73].copy_from_slice(&blake2_256(payload));
    out
}

#[cfg(test)]
mod tests;
