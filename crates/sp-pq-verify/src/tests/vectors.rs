// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// NIST ACVP conformance: SLH-DSA-SHAKE-128s sigVer (FIPS 205), pure/external.
// Vectors downloaded from usnistgov/ACVP-Server and checked in under vectors/
// (see vectors/SOURCE.md for the URL + SHA-256). If the download had been
// blocked we would have fallen back to the crate's own KATs; it was not.
use crate::SlhDsaShake128s;
use crate::PqVerify;
use slh_dsa::{Shake128s, Signature, VerifyingKey};

fn vectors_json() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vectors/slh-dsa-shake-128s-sigver.json"
    );
    let raw = std::fs::read_to_string(path).expect("vectors file present");
    serde_json::from_str(&raw).expect("valid json")
}

/// Context-aware verification against the underlying RustCrypto crate — this is
/// what fully validates FIPS 205 conformance across all NIST cases.
fn crate_verify_with_ctx(pk: &[u8], msg: &[u8], ctx: &[u8], sig: &[u8]) -> bool {
    if pk.len() != 32 || sig.len() != 7856 {
        return false;
    }
    let vk = match VerifyingKey::<Shake128s>::try_from(pk) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let signature = match Signature::<Shake128s>::try_from(sig) {
        Ok(s) => s,
        Err(_) => return false,
    };
    vk.try_verify_with_context(msg, ctx, &signature).is_ok()
}

#[test]
fn acvp_slh_dsa_shake_128s_sigver() {
    let v = vectors_json();
    let mut total = 0usize;
    let mut empty_ctx = 0usize;

    for g in v["testGroups"].as_array().unwrap() {
        assert_eq!(g["parameterSet"], "SLH-DSA-SHAKE-128s");
        assert_eq!(g["preHash"], "pure");
        for t in g["tests"].as_array().unwrap() {
            total += 1;
            let tc = t["tcId"].as_u64().unwrap();
            let expected = t["testPassed"].as_bool().unwrap();
            let pk = hex::decode(t["pk"].as_str().unwrap()).unwrap();
            let msg = hex::decode(t["message"].as_str().unwrap_or("")).unwrap();
            let ctx = hex::decode(t["context"].as_str().unwrap_or("")).unwrap();
            let sig = hex::decode(t["signature"].as_str().unwrap()).unwrap();

            // Full ACVP conformance (handles the non-empty contexts too).
            let got = crate_verify_with_ctx(&pk, &msg, &ctx, &sig);
            assert_eq!(
                got, expected,
                "ACVP tcId {} mismatch (reason: {})",
                tc,
                t["reason"].as_str().unwrap_or("")
            );

            // For empty-context cases, our public empty-context API must agree.
            if ctx.is_empty() {
                empty_ctx += 1;
                assert_eq!(
                    SlhDsaShake128s::verify(&sig, &msg, &pk),
                    expected,
                    "our verify disagrees with ACVP tcId {}",
                    tc
                );
            }
        }
    }

    assert!(total >= 14, "expected the full SHAKE-128s sigVer set");
    assert!(empty_ctx >= 1, "expected at least one empty-context case");
    println!("ACVP SLH-DSA-SHAKE-128s sigVer: {total} cases ({empty_ctx} empty-context) all matched");
}
