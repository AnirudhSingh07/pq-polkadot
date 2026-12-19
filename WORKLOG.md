# WORKLOG — pq-polkadot

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.** Do not use with real funds or keys.

Dated, append-only log of what was done.

## 2026-12-19

- Bootstrapped the workspace in an empty folder. Confirmed toolchain: rustc 1.99.1,
  `wasm32-unknown-unknown` target installed, `gh` authenticated.
- **Looked up** the latest polkadot-sdk `stable` on crates.io: umbrella crate
  `polkadot-sdk = 2612.0.0` (stable2026-12). The final GitHub tag
  `polkadot-stable2612` is not yet cut; the matching source is
  `polkadot-stable2612-rc3`. Cloned it shallow to `../polkadot-sdk-ref` as a
  read-only reference. Recorded the discrepancy in DECISIONS.md.
- **Step 1 (crypto choice):** compared RustCrypto `slh-dsa 0.2.0` and
  `fips205 0.5.0`. Chose `slh-dsa` as primary, `fips205` as the differential
  oracle. Rationale + sizes in DECISIONS.md. Both are FIPS 205 final; byte
  layouts (pk/sk) are interoperable, which strengthens the differential test.
- **Step 2 (`sp-pq-verify`):** implemented the `PqVerify` trait, the
  `SlhDsaShake128s` impl (length checks before any hashing; never panics),
  `blake2_256`, and the fixed-size `pq_message` domain-separated helper
  (73 bytes, no alloc). Crate is `no_std`.
- **Vectors:** downloaded NIST ACVP SLH-DSA sigVer (FIPS205) vectors, extracted
  the SHAKE-128s pure/external subset (14 cases: 2 pass, 12 fail) into
  `vectors/slh-dsa-shake-128s-sigver.json`, recorded source URL + SHA-256 in
  `vectors/SOURCE.md`. Download was NOT blocked.
- **Tests (`sp-pq-verify`):** FIPS 205 Table 2 size assertions, round-trip,
  malformed-input, message-helper structure, blake2_256 KAT, full ACVP
  conformance (context-aware for all 14 cases + our empty-context wrapper on the
  empty-context case), and a differential suite vs `fips205` (16-sample signing
  interop incl. byte-identical deterministic signatures + 1000 randomized
  verify-differential checks). First 6 tests pass; differential rewritten to
  bound the slow "s"-variant signing.

### TODO (remaining for v0-alpha)
- Confirm wasm32 `--no-default-features` build of `sp-pq-verify` + CI job.
- `pq-sign` CLI (Step 6).
- `pallet-pq-guard` + `EnforcePqMode` / `AuthorizePq` extensions + mock runtime
  + integration tests 1–7 + benchmarks (Step 5).
- Host function crate (Step 4).
- Benchmarks + `BENCHMARKS.md` + `bench/run.sh` (Step 3).
- README, BYPASS.md, drafts/forum-reply-19829.md, CI workflow.
- Optional: dev chain (Step 7).
