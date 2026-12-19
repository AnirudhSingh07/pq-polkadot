# Test vectors — EXPERIMENTAL, UNAUDITED, TESTNET-ONLY

## `slh-dsa-shake-128s-sigver.json`

NIST ACVP SLH-DSA **sigVer** (FIPS 205) test cases, filtered to
`parameterSet = SLH-DSA-SHAKE-128s`, `preHash = pure`,
`signatureInterface = external`.

- **Upstream repo:** `usnistgov/ACVP-Server`
- **Source file:** `gen-val/json-files/SLH-DSA-sigVer-FIPS205/internalProjection.json`
- **Source URL:** https://raw.githubusercontent.com/usnistgov/ACVP-Server/master/gen-val/json-files/SLH-DSA-sigVer-FIPS205/internalProjection.json
- **Source SHA-256:** `fc63f0985992bad1e68d24a74b3eec2b82199b4a94b06ba7195b61c44ec092d0`
- Downloaded: 2026-12-19.

The upstream file is ~30 MB and covers all 12 parameter sets; we check in only
the compact SHAKE-128s subset actually exercised by `sp-pq-verify`. Each case
keeps `tcId`, `testPassed`, `pk`, `message`, `context`, `signature`, `reason`.

14 cases (2 pass, 12 fail). Our public verifier is **empty-context** pure
SLH-DSA, so the conformance test uses the crate's context-aware verify for the
full set and additionally checks our wrapper on the empty-context case(s).

If this download is ever blocked, fall back to the `slh-dsa` crate's own KATs
(as noted in `WORKLOG.md`); it was not blocked here.
