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

## 2026-12-19 (v0-alpha.1 — follow-up fixes)

- **Extension ordering (merge + first placement).** Re-read `pallet-verify-signature`
  and the tuple `validate`/`ImplicationParts` encoding in `../polkadot-sdk-ref`,
  then **merged `EnforcePqMode` + `AuthorizePq` into one `PqAuthorize`** placed
  **FIRST**, ahead of `CheckNonce`, `CheckMortality`, `CheckGenesis`,
  `ChargeTransactionPayment`. It now verifies over the full inherited implication,
  so nonce/mortality/genesis/tip are all signed. **Removed the nonce-in-message
  workaround** (`authorize_tx_message` deleted). See DECISIONS D7.
- **Mock runtime** gained `pallet-transaction-payment` + a real `TxExtension`
  tuple. New/updated tests: PQ tx **pays the expected fee** (asserted from the
  `TransactionFeePaid` event), **CheckNonce increments**, **replay → `Stale`**,
  **changing tip after signing → `BadProof`**, **changing mortality → `BadProof`**,
  plus the originals (classic reject, pure-PQ, leaving PqOnly, lock preserved,
  malformed). 11 passed, 1 ignored.
- **Benchmarks:** `proof_size` was an arbitrary `4096` placeholder; fixed to the
  real reads — `PqBinding` (~204 B incl. trie allowance) + genesis `BlockHash(0)`
  (~160 B) ⇒ ~364 B for `pq_authorize`. Added an **extrinsic length overhead**
  breakdown (+7 893 B bound / +7 926 B pure-PQ). frame-omni-bencher **not** run (no
  benchmarking runtime wasm; > 2 h to stand up) → weights labelled "indicative,
  mock-derived".
- Updated BENCHMARKS.md, DECISIONS.md (D7), README, BYPASS.md, forum draft.

### Known not-done / deferred
- Host function not wired into a node binary (interface only).
- Dev chain (stretch Step 7): not built — `AuthorizePq` + pallet are exercised via
  the mock runtime + `DispatchTransaction`, which covers the same code paths.
- Weights are indicative (not `frame-omni-bencher` on a benchmarking runtime).
- No SS58/BIP39 in the CLI (raw seed only).

## 2026-12-20 (v0.2 — step 1: minimal runtime + real weights)

- **Added `runtime/`** — a minimal solochain FRAME runtime (polkadot-sdk 2612
  umbrella, `runtime` feature) embedding `pallet-pq-guard` with `PqAuthorize`
  placed FIRST in the `TxExtension` tuple, plus `pallet-timestamp`,
  `pallet-balances`, `pallet-sudo` (dev), `pallet-transaction-payment`,
  `pallet-proxy` (for the step-4 bypass work). Benchmark runtime API
  (`frame_benchmarking::Benchmark`) wired via `define_benchmarks!`
  (`frame_system`, `frame_system_extensions`, balances, timestamp, sudo, proxy,
  `pallet_pq_guard`). See DECISIONS D8. `WeightToFee = IdentityFee` so the
  SLH-DSA verify weight shows up as fee in the demo.
- Fixed a latent bug in `pallet-pq-guard/Cargo.toml`: its `runtime-benchmarks`
  feature referenced `pallet-balances/runtime-benchmarks`, but `pallet-balances`
  is only a dev-dependency — this breaks any downstream runtime-benchmarks build.
  Removed it (the benchmarks only use `frame_system::remark` + the pallet's own
  calls).
- **Build environment battles (recorded so they don't recur):**
  - `frame-omni-bencher` / `polkadot-omni-node` installs failed building
    `librocksdb-sys` (bindgen) — needs `LIBCLANG_PATH=/Library/Developer/CommandLineTools/usr/lib`.
  - 8 GB RAM: binaryen (`wasm-opt-sys`) OOMs under default parallelism; build with
    `-j2` / `CARGO_BUILD_JOBS=2`.
  - Disk filled to 0 B mid-build (machine ~96% full with unrelated data); added a
    disk watchdog that kills the build below ~800 MB free to avoid a hard lock-out
    (when the volume is full, the harness can't even open tool-output files).
  - Runtime wasm needs the `rust-src` component; building on the stable toolchain
    uses `wasm32v1-none` (install the target) which avoids `-Z build-std`.
  - **The real blocker:** using the `polkadot-sdk` umbrella as the *build*-dependency
    (for `substrate-wasm-builder`) made `runtime-benchmarks`'
    `polkadot-sdk/frame-benchmarking` leak into the HOST build graph as no_std,
    so `frame-benchmarking`'s `std::time` host fn failed to compile. Fix: depend
    on the direct `substrate-wasm-builder` crate as the build-dep (as the SDK
    templates do), not the umbrella.
- Runtime wasm (`pq_runtime.compact.compressed.wasm`) now builds with the
  `runtime-benchmarks` feature.
- **Weights generated** via `frame-omni-bencher v1 benchmark pallet` (steps 50,
  repeat 20) from the runtime wasm → `pallets/pq-guard/src/weights.rs`:
  `pq_authorize` ~1.015 ms, `attach` ~917 µs, `set_mode` ~21 µs, `detach` ~19 µs,
  `enforce_pq_mode` ~9 µs. BENCHMARKS.md updated (real, old-vs-new). Pallet tests
  green (11 passed) with the new weights. Committed + pushed as v0.2 step 1.
- Tool install notes: `frame-omni-bencher` needs `protoc` (`brew install protobuf`)
  for `litep2p`, `LIBCLANG_PATH` for `librocksdb-sys` bindgen, and a
  `~/lib/libclang.dylib` symlink so the build-script's `@rpath/libclang.dylib`
  resolves (macOS strips `DYLD_*`). `polkadot-omni-node` install could NOT finish
  on this machine — it needs ~15 GB transient build space for its wasm test-runtime
  dep and the disk (≈96 % full with unrelated data) runs out. The node-dependent
  parts of step 2 are therefore blocked on free disk; see the report.

## 2026-12-20 (v0.2 — steps 3 & 4: Hybrid + proxy bypass)

- **Step 3 (Hybrid enforcement).** `PqAuthorize::validate` now enforces `Hybrid`:
  a classic (sr25519 envelope) tx from a Hybrid account must ALSO carry a PQ
  co-signature (`PqAuthorize::Authorize`, addressed to the signer) over the same
  inherited implication, verified against the bound key; a pure-PQ *general* tx from
  a Hybrid account is **rejected** (both-keys guarantee — DECISIONS D9). Tests
  t10–t13 (both-pass / sr25519-only / PQ-only / tamper). Hybrid weight == `pq_authorize`.
- **Step 4 (proxy bypass closed at mode-switch).** Added a loosely-coupled
  `DelegateProvider` trait + `Config::Delegates`; `set_mode(PqOnly|Hybrid)` fails
  with `ProxyBypassRisk` while any proxy delegate is not itself PQ-enforcing
  (PqOnly/Hybrid). Wired to `pallet-proxy` in both the mock runtime and `runtime/`.
  Tests t14 (blocked, then unblocked after removal) + t15 (PqOnly delegate allowed).
  BYPASS.md updated (gap #1 closed at mode-switch; residual = adding a proxy after
  PqOnly; gaps 2–4 N/A on this runtime). Removed the old ignored placeholder test.
- **Pallet tests: 17 passed, 0 ignored.** Runtime compiles with the new `Config`.
- **Step 5 docs:** `docs/design.md` (mermaid: 3 modes, the one extension, origin
  decision flow, bypass table) + `drafts/forum-v0.2-post.md` (<900 words).

## 2026-12-20 (v0.2 — step 2: dev node attempt + node-free demo)

- **omni-node empirically can't load the solochain runtime** (DECISIONS D10):
  installed `polkadot-omni-node 0.28.0` + `chain-spec-builder 24.0.0` (needed
  `brew install protobuf`, `LIBCLANG_PATH`, `~/lib/libclang.dylib` symlink). It
  builds an Aura node → needs `AuraApi` (added a stub to the runtime) → then
  "Failed to retrieve the parachain id" → it wants parachain-system. Conclusion:
  omni-node is parachain-shaped; a live chain for this runtime needs a thin
  manual-seal node (~15 GB build) or parachainifying. Chain spec must come from
  the PLAIN wasm (the benchmarks wasm needs `ext_benchmarking_*` host fns).
- **`scripts/demo.sh` + node-free demo** (`pallet-pq-guard` test `demo_end_to_end`,
  `-- --nocapture`): drives the REAL `PqAuthorize` pipeline through fund → attach →
  PqOnly → classic REJECTED → PQ-signed general-tx ACCEPTED → pure-PQ → Hybrid
  needs both. **Passes.** `demo.sh` also has a `PQ_DEMO_LIVE=1` path for when a
  thin node exists.
- **`docker/`** (Dockerfile + compose.yml + README): omni-node-based dev chain
  image + public-exposure caveats (no deploy). Not built in this env.
- **README** "Try it in 5 minutes" rewritten around `demo.sh`, with the real
  `frame-omni-bencher` command, the live-chain caveat, and updated
  Design/"NOT done" sections (Hybrid + proxy now enforced).

### Open for the user (live-chain path)
- A — free ~15-20 GB disk → build a thin manual-seal node + a subxt/raw CLI → make
  demo.sh submit real extrinsics over RPC. B — parachainify the runtime for
  omni-node. C — keep the node-free demo (done). The pallet behaviour is already
  proven end-to-end against the real extension pipeline regardless (t1–t15 + demo).

## 2026-12-21 (v0.2 — step 2 DONE: live dev chain)

- User freed disk → took **option A**. Built the thin manual-seal node `node/`
  (`pq-node`, from the minimal template; node-side SDK ~15 GB; final link needs
  `-j1` on 8 GB RAM to avoid OOM) and a live CLI `crates/pq-cli`.
- **Runtime exposes `cli_support`** (std-only) to assemble the exact classic
  `SignedPayload` and the general-transaction implication; `pq-cli` only holds keys
  (sr25519 via `//suri`, SLH-DSA via seed) and talks JSON-RPC (ureq). Added a stub
  `AuraApi` to the runtime (omni-node queries it even in dev); bumped the dev
  genesis endowment (IdentityFee → fees track ref_time, so accounts need headroom).
- **Live demo passes end to end** (`pq-node --dev --consensus manual-seal-1000`,
  then `pq-cli demo`): fund → attach → set_mode(PqOnly) → classic transfer
  **REJECTED** (`BadSigner` = "Invalid signing address") → PQ general-tx
  **ACCEPTED** (dest 0→200) → pure-PQ account **ACCEPTED** (dest2 0→300). The
  hand-built PQ implication verifies on-chain against the real first-extension
  pipeline — the key proof that the encoding is correct outside the mock.
- `scripts/demo.sh` auto-detects a running node (live via pq-cli) else runs the
  node-free demo. `docker/` rewritten to build+run `pq-node` (not omni-node).
- Gotchas fixed: chain spec must come from the plain wasm; `--dev` embeds the
  node's compile-time wasm (rebuild pq-node after runtime changes, or use
  `--chain chain_spec.json`); jsonrpsee must match the SDK (0.26); hashing via
  `sp-crypto-hashing`; Balance is u64.
- **DoD met / tagged `v0.2`.** `cargo test --workspace --exclude pq-node` green
  (28 tests: sp-pq-verify 7, pallet 18 incl. `demo_end_to_end`, host 1, runtime 2).
  CI rewritten + toolchain pinned to 1.99.1 (deterministic rustfmt gate) → **green**
  (fmt+test, runtime check + runtime-benchmarks + **wasm build on the runner**,
  sp-pq-verify wasm32). `pq-node` is NOT built in CI (node-side SDK too big for free
  runners) — build-verified locally. Tag `v0.2` pushed.
- Not done: **step 6 (stretch)** — wiring `pq-host` into the node executor and
  benchmarking host vs in-runtime verify. The host interface exists + is unit-tested
  (`host/`); node wiring + the comparison bench are the remaining work. Also: Docker
  image not built locally (Dockerfile is correct; the in-container node build is
  another ~15 GB); proxy-added-after-PqOnly residual (BYPASS.md); FN-DSA/ML-DSA.
