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

- **wasm32** `--no-default-features` build of `sp-pq-verify`: green. CI job added.
  riscv/PolkaVM: not attempted (toolchain not installed) — recorded as optional.
- **Step 5 (`pallet-pq-guard`):** implemented against polkadot-sdk 2612 (individual
  crates frame-support/system 51, sp-* 51/45, pallet-balances 53, frame-benchmarking
  52). Studied the real `TransactionExtension` trait, `pallet-verify-signature`,
  `DispatchTransaction`, and the tuple implication encoding in `../polkadot-sdk-ref`.
  `EnforcePqMode` + `AuthorizePq` + mock runtime (AccountId32) + **integration tests
  1–7 all passing** + frame-benchmarking v2 benchmarks + `BYPASS.md`.
  Pipeline ordering verified: `AuthorizePq` is last, so its signed payload is
  exactly `encode((ext_version, call))`; nonce folded in for replay protection.
- **Step 4 (host):** `#[runtime_interface]` `slh_dsa_shake128s_verify` (pass-by
  wrappers; `pk: &[u8;32]`), unit-tested natively, plus a `pq-host`-gated
  runtime-side wrapper. **Node wiring pending** (off critical path).
- **Step 3 (benchmarks):** native criterion (verify ~399 µs, sign ~396 ms) + a
  wasmtime harness over a wasm32 cdylib (verify ~784 µs). `bench/run.sh`,
  `BENCHMARKS.md`, `bench/results/*.json`. Weight `PQ_VERIFY_REF_TIME` set from the
  wasm figure.
- **Step 6 (`pq-sign`):** keygen/address/sign-attach/sign-tx CLI.
- README, drafts/forum-reply-19829.md, CI workflow, rustfmt.toml done.

### Known not-done / deferred
- Host function not wired into a node binary (interface only).
- Dev chain (stretch Step 7): not built — `AuthorizePq` + pallet are exercised via
  the mock runtime + `DispatchTransaction`, which covers the same code paths.
- Weights are indicative (not `frame-omni-bencher` on a benchmarking runtime).
- No SS58/BIP39 in the CLI (raw seed only).
