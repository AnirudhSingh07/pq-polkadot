# BENCHMARKS — pq-polkadot

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.** Measured on a laptop (NOT official
Polkadot reference hardware), so treat the absolute numbers as a laptop baseline,
not canonical weights. The pallet weights (`pq_authorize` etc.) are produced by
`frame-omni-bencher` against the real runtime wasm; the FN-DSA / ML-DSA rows are
reference figures from RFC 165 / the forum and are **not measured**.

The crypto micro-benchmarks reproduce with:

```bash
./bench/run.sh
```

The pallet weights reproduce with the `frame-omni-bencher` command below.

## Machine & toolchain

- **CPU:** Apple M1 (8 cores), 8 GB RAM (bencher reports CPU `<UNKNOWN>` on macOS)
- **OS:** macOS 26.6.2 (arm64)
- **rustc:** 1.99.1
- **Crypto:** RustCrypto `slh-dsa` 0.2.0 (FIPS 205 final), SLH-DSA-SHAKE-128s
- **Native:** criterion (`bench/benches/verify.rs`), 100 samples
- **Wasm:** `wasm32-unknown-unknown` module (`bench/wasm-verify`) executed under
  **wasmtime 27 (Cranelift)** via `bench/src/bin/wasm_runner.rs`, 300 iterations
  after warm-up.

## Weights: how they were produced (v0.2 — real)

The pallet ships frame-benchmarking v2 benchmarks (`attach`, `set_mode`, `detach`,
`enforce_pq_mode`, `pq_authorize`). In v0.2 they are run through
**`frame-omni-bencher` against a real benchmarking runtime wasm** (`runtime/`,
built with `--features runtime-benchmarks`), and `pallets/pq-guard/src/weights.rs`
is generated from the FRAME weight template — no longer mock-derived.

Exact command (reproducible):

```bash
# 1. Build the benchmarking runtime wasm (see runtime/ and WORKLOG for env notes:
#    LIBCLANG_PATH, wasm32v1-none target, -j2 on 8 GB RAM).
cargo build --release -p pq-runtime --features runtime-benchmarks

# 2. Generate weights from the wasm.
frame-omni-bencher v1 benchmark pallet \
  --runtime target/release/wbuild/pq-runtime/pq_runtime.compact.compressed.wasm \
  --genesis-builder runtime --genesis-builder-preset development \
  --pallet pallet_pq_guard --extrinsic "*" \
  --steps 50 --repeat 20 \
  --template .maintain/frame-weight-template.hbs \
  --output pallets/pq-guard/src/weights.rs
```

- `frame-omni-bencher` **0.32.0**, benchmark CLI **66.0.0**, WASM-EXECUTION
  `Compiled`, DB CACHE 1024, steps 50 / repeat 20.
- `ref_time` is reported in **picoseconds** (1 s = 1e12). `proof_size` here is the
  **estimated** PoV (max-size trie bound), with the measured value in parentheses.

### Per-extrinsic weights (real, this machine)

| extrinsic | ref_time (min → used) | DB r/w | proof_size est (measured) | note |
|---|---:|---:|---:|---|
| `attach` | 901 → **917 µs** | 2 / 1 | 3585 (60) B | one SLH-DSA verify (PoP) + write binding |
| `pq_authorize` | 948 → **1 015 µs** | 2 / 0 | 3585 (60) B | one SLH-DSA verify per general tx |
| `set_mode` | 18 → **21 µs** | 1 / 1 | 3585 (120) B | storage mutate |
| `detach` | 17 → **19 µs** | 1 / 1 | 3585 (110) B | storage remove |
| `enforce_pq_mode` | 7 → **9 µs** | 1 / 0 | 3585 (120) B | classic passthrough `PqOnly` read |

### Old (v0-alpha indicative) vs new (v0.2 real)

| metric | v0-alpha (indicative/mock) | v0.2 (`frame-omni-bencher`) |
|---|---:|---:|
| `pq_authorize` ref_time | ~809 µs (from wasm micro-bench) | **1 015 µs** (in-runtime) |
| `attach` ref_time | ~804 µs | **917 µs** |
| `pq_authorize` proof_size | ~364 B (hand-derived) | **3585 B** est / 60 B measured |
| source | wasm criterion + RocksDbWeight | runtime wasm + omni-bencher |

The in-runtime `pq_authorize` (~1.015 ms) is a bit above the standalone wasm
verify micro-benchmark (~784 µs): it also includes the extension's implication
decode, two storage reads and origin handling, all under the runtime's compiled
wasm executor. The estimated proof_size (3585 B) is the conservative max-size
trie bound the bencher computes for the two reads (`PqBinding` + `BlockHash`); the
*measured* footprint was only 60 B.

## Reference comparison (micro-benchmarks + other schemes)

| scheme | pk B | sig B | verify native (µs) | verify wasm (µs) | extrinsic length overhead vs sr25519 |
|---|---:|---:|---:|---:|---:|
| **SLH-DSA-SHAKE-128s** (measured) | 32 | 7 856 | **399** | **784** | **+7 893 B** bound / **+7 926 B** pure-PQ |
| FN-DSA (Falcon-512) hybrid | — | — | — | — | +1 533 B *(from RFC 165 / forum — **not measured**)* |
| ML-DSA (Dilithium) | — | — | — | — | +3 732 B *(from RFC 165 / forum — **not measured**)* |

### Extrinsic length overhead (bytes added to the block / PoV)

This is the SCALE-encoded size of the `PqAuthorize::Authorize` transaction-extension
data that a general PQ transaction carries, versus the ~65 B an sr25519 envelope
signature would occupy:

| part | bytes |
|---|---:|
| enum variant tag | 1 |
| `account` (AccountId32) | 32 |
| `scheme` (u8) | 1 |
| `public` — `None` (bound) / `Some(32)` (pure-PQ) | 1 / 34 |
| `signature` (compact len 2 + 7 856) | 7 858 |
| **total** | **7 893 (bound) / 7 926 (pure-PQ)** |

Net added vs a classic sr25519 signed extrinsic (~65 B of envelope signature):
**≈ +7.8 KB** per transaction. This is the dominant cost of SLH-DSA — the
signature itself (7 856 B) — and is why RFC 165's FN-DSA hybrid (+1 533 B) is
attractive for the common case.

Notes:

- **sig = 7 856 B, pk = 32 B, sk = 64 B** match FIPS 205 Table 2 and are asserted
  in `sp-pq-verify` tests.
- **Sign (native):** ~**396 ms** — the "s" set is slow to sign, cheap to verify.
- With the optional `pq-host` host function the on-chain verify would drop toward
  the native figure (~399 µs); host wiring into a node is pending.
- Because `PqAuthorize` is the first extension, the ~1.015 ms `ref_time` is paid
  once per general transaction; the signature also commits to
  nonce/mortality/genesis/tip.

## Raw outputs

- `bench/results/native.json`, `bench/results/wasm.json`
- `bench/results/criterion-raw.txt` (full criterion output)
