// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Tests for sp-pq-verify:
//  * FIPS 205 Table 2 size assertions (fail loudly if the crate disagrees),
//  * round-trip + malformed-input tests,
//  * message-helper structure,
//  * 1000-iteration differential tests against the `fips205` oracle crate,
//  * KAT/ACVP vectors if present under `vectors/` (else a recorded fallback).
use super::*;
use rand::{Rng, RngCore, SeedableRng};
use slh_dsa::signature::{Keypair, Signer};
use slh_dsa::{Shake128s, SigningKey};

// fips205 oracle imports.
use fips205::slh_dsa_shake_128s as oracle;
use fips205::traits::{KeyGen as _, SerDes as _, Signer as _, Verifier as _};

/// Deterministic keygen from a 48-byte seed (3 x 16-byte sub-seeds) using the
/// RustCrypto primary crate.
fn slh_keypair(seed: &[u8; 48]) -> (SigningKey<Shake128s>, [u8; 32]) {
    let sk = SigningKey::<Shake128s>::slh_keygen_internal(&seed[0..16], &seed[16..32], &seed[32..48]);
    let mut pk = [0u8; 32];
    pk.copy_from_slice(sk.verifying_key().to_bytes().as_slice());
    (sk, pk)
}

#[test]
fn fips205_table2_sizes() {
    let seed = [7u8; 48];
    let (sk, pk) = slh_keypair(&seed);
    let sig = sk.sign(b"size-check");
    assert_eq!(pk.len(), 32, "SLH-DSA-SHAKE-128s public key must be 32 bytes");
    assert_eq!(sk.to_bytes().as_slice().len(), 64, "secret key must be 64 bytes");
    assert_eq!(sig.to_bytes().as_slice().len(), 7856, "signature must be 7856 bytes");
    // And our declared constants match the crate's reality.
    assert_eq!(SlhDsaShake128s::PK_LEN, 32);
    assert_eq!(SlhDsaShake128s::SK_LEN, 64);
    assert_eq!(SlhDsaShake128s::SIG_LEN, 7856);
    assert_eq!(SlhDsaShake128s::SCHEME_ID, 1);
}

#[test]
fn roundtrip_verify() {
    let (sk, pk) = slh_keypair(&[42u8; 48]);
    let msg = b"hello polkadot pq";
    let sig = sk.sign(msg).to_bytes();
    assert!(SlhDsaShake128s::verify(sig.as_slice(), msg, &pk));
    // Wrong message fails.
    assert!(!SlhDsaShake128s::verify(sig.as_slice(), b"different", &pk));
}

#[test]
fn malformed_inputs_return_false_cheaply() {
    let (sk, pk) = slh_keypair(&[1u8; 48]);
    let msg = b"m";
    let sig = sk.sign(msg).to_bytes();
    let sig = sig.as_slice();

    // Wrong signature length.
    assert!(!SlhDsaShake128s::verify(&sig[..sig.len() - 1], msg, &pk));
    assert!(!SlhDsaShake128s::verify(&[], msg, &pk));
    let mut too_long = sig.to_vec();
    too_long.push(0);
    assert!(!SlhDsaShake128s::verify(&too_long, msg, &pk));

    // Wrong public key length.
    assert!(!SlhDsaShake128s::verify(sig, msg, &pk[..31]));
    assert!(!SlhDsaShake128s::verify(sig, msg, &[0u8; 33]));
    assert!(!SlhDsaShake128s::verify(sig, msg, &[]));

    // Correct lengths but garbage content: must be false, never panic.
    assert!(!SlhDsaShake128s::verify(&[0u8; 7856], msg, &[0u8; 32]));

    // Flip one signature byte.
    let mut bad = sig.to_vec();
    bad[100] ^= 0xff;
    assert!(!SlhDsaShake128s::verify(&bad, msg, &pk));
}

#[test]
fn message_helper_structure() {
    let gh = [9u8; 32];
    let m = pq_message(SlhDsaShake128s::SCHEME_ID, &gh, b"payload");
    assert_eq!(m.len(), PQ_MESSAGE_LEN);
    assert_eq!(&m[0..8], PQ_TX_DOMAIN);
    assert_eq!(m[8], 1);
    assert_eq!(&m[9..41], &gh);
    assert_eq!(&m[41..73], &blake2_256(b"payload"));
    // Different payload -> different tail; different genesis -> different middle.
    let m2 = pq_message(1, &gh, b"payload2");
    assert_ne!(m[41..73], m2[41..73]);
    let m3 = pq_message(1, &[8u8; 32], b"payload");
    assert_ne!(m[9..41], m3[9..41]);
}

#[test]
fn blake2_256_matches_known_vector() {
    // blake2b-256 of empty input (RFC 7693 / Substrate blake2_256).
    assert_eq!(
        hex::encode(blake2_256(b"")),
        "0e5751c026e543b2e8ab2eb06099daa1d1e5df47778f7787faab45cdf12fe3a8"
    );
}

#[test]
fn differential_against_fips205_oracle() {
    // Reproducible RNG so failures are debuggable.
    let mut rng = rand::rngs::StdRng::seed_from_u64(0xC0FFEE);

    // SLH-DSA-SHAKE-128s signing/keygen is deliberately slow (the "s" set), so
    // we bound the expensive signing-interop phase to a modest pool and then run
    // 1000 fast verify-differential checks drawing from that pool.
    const SIGN_SAMPLES: usize = 16;
    const VERIFY_ITERS: usize = 1000;

    // (msg, pk_bytes[32], sig_bytes[7856]) triples that are KNOWN-GOOD.
    let mut pool: Vec<(Vec<u8>, [u8; 32], [u8; 7856])> = Vec::with_capacity(SIGN_SAMPLES);

    for _ in 0..SIGN_SAMPLES {
        let mut seed = [0u8; 48];
        rng.fill_bytes(&mut seed);
        let (mut s0, mut s1, mut s2) = ([0u8; 16], [0u8; 16], [0u8; 16]);
        s0.copy_from_slice(&seed[0..16]);
        s1.copy_from_slice(&seed[16..32]);
        s2.copy_from_slice(&seed[32..48]);

        // Keypairs from identical seeds in both crates.
        let (sk_a, pk_bytes) = slh_keypair(&seed);
        let (pk_f, sk_f) = oracle::KG::keygen_from_seed::<16>(&s0, &s1, &s2);

        // Public keys must be byte-identical between the two implementations.
        assert_eq!(pk_bytes, pk_f.into_bytes(), "public keys diverge between crates");

        let len = rng.random_range(0..200);
        let mut msg = vec![0u8; len];
        rng.fill_bytes(&mut msg);

        // (a) slh-dsa signs; our impl AND the oracle must accept.
        let sig_a_arr = sk_a.sign(&msg).to_bytes();
        let mut sig_a = [0u8; 7856];
        sig_a.copy_from_slice(sig_a_arr.as_slice());
        assert!(SlhDsaShake128s::verify(&sig_a, &msg, &pk_bytes), "our verify rejected slh-dsa sig");
        let pk_f2 = oracle::PublicKey::try_from_bytes(pk_bytes).unwrap();
        assert!(pk_f2.verify(&msg, &sig_a, &[]), "oracle rejected slh-dsa sig");

        // (b) fips205 signs deterministically (hedged=false); our impl accepts,
        // and — both being deterministic FIPS 205 — bytes must be identical.
        let sig_f = sk_f.try_sign(&msg, &[], false).unwrap();
        assert!(SlhDsaShake128s::verify(&sig_f, &msg, &pk_bytes), "our verify rejected fips205 sig");
        assert_eq!(sig_f, sig_a, "deterministic sigs disagree between crates");

        pool.push((msg, pk_bytes, sig_a));
    }

    // 1000 randomized verify-differential checks: our impl must agree with the
    // oracle on every input — valid, tampered-message, tampered-sig, tampered-pk.
    for _ in 0..VERIFY_ITERS {
        let (msg0, pk0, sig0) = &pool[rng.random_range(0..pool.len())];
        let mut msg = msg0.clone();
        let mut pk = *pk0;
        let mut sig = *sig0;

        match rng.random_range(0..4) {
            0 => {} // leave valid
            1 => {
                // tamper message
                if msg.is_empty() {
                    msg.push(rng.random());
                } else {
                    let i = rng.random_range(0..msg.len());
                    msg[i] ^= 0xff;
                }
            }
            2 => {
                let i = rng.random_range(0..sig.len());
                sig[i] ^= 0xff;
            }
            _ => {
                let i = rng.random_range(0..pk.len());
                pk[i] ^= 0xff;
            }
        }

        let ours = SlhDsaShake128s::verify(&sig, &msg, &pk);
        let theirs = oracle::PublicKey::try_from_bytes(pk).unwrap().verify(&msg, &sig, &[]);
        assert_eq!(ours, theirs, "verify differential mismatch");
    }
}

mod vectors;
