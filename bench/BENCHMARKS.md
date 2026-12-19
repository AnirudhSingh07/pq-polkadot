# BENCHMARKS — pq-polkadot

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.** Numbers are indicative, measured on a
laptop (not official Polkadot reference hardware). Reproduce with **one command**:

```bash
./bench/run.sh
```

## Machine & toolchain

- **CPU:** Apple M1 (8 cores), 8 GB RAM
- **OS:** macOS 26.6.2 (arm64)
- **rustc:** 1.99.1
- **Crypto:** RustCrypto `slh-dsa` 0.2.0 (FIPS 205 final), SLH-DSA-SHAKE-128s
- **Native:** criterion (`bench/benches/verify.rs`), 100 samples
- **Wasm:** `wasm32-unknown-unknown` module (`bench/wasm-verify`) executed under
  **wasmtime 27 (Cranelift)** via `bench/src/bin/wasm_runner.rs`, 300 iterations
  after warm-up.

## Weights: how they were produced

The pallet ships frame-benchmarking v2 benchmarks (`attach`, `set_mode`, `detach`,
`enforce_pq_mode`, `pq_authorize`) and they run as correctness tests via
`impl_benchmark_test_suite!` under `--features runtime-benchmarks`.

They were **not** run through `frame-omni-bencher`, which needs a benchmarking
**runtime wasm** exposing the `Benchmark` runtime API; this repo has no runtime
wasm yet (the dev chain is a stretch goal), and standing one up was over the
2-hour budget for this pass. **The weights are therefore labelled "indicative,
mock-derived":** `ref_time` for the verify path comes from the measured wasm
verify (~784 µs ⇒ 784 M units; 1 s = 1e12) plus storage access via
`RocksDbWeight`, and `proof_size` is the real storage footprint (below), not a
placeholder.

### proof_size correction

v0-alpha used a hard-coded `proof_size = 4096` in `Weight::from_parts(.., 4096)` —
an arbitrary placeholder, not tied to any storage access. It is now derived from
the actual reads:

- `PqBindingInfo` max-encoded-len ≈ **76 B** (scheme 1 + public ≤66 + mode 1 +
  since ≤8) + a conservative **128 B** trie-node allowance ⇒ **~204 B** per
  `PqBinding` access.
- `genesis_hash()` reads `frame_system::BlockHash(0)` (an `H256`, 32 B) ⇒ **~160 B**.
- `pq_authorize` reads both ⇒ **proof_size ≈ 364 B** (was 4096). A real
  `frame-omni-bencher` PoV measurement would refine the trie overhead.

## Results

| scheme | pk B | sig B | verify native (µs) | verify wasm (µs) | extrinsic length overhead vs sr25519 | `pq_authorize` ref_time | `pq_authorize` proof_size |
|---|---:|---:|---:|---:|---:|---:|---:|
| **SLH-DSA-SHAKE-128s** (measured) | 32 | 7 856 | **399** | **784** | **+7 893 B** bound / **+7 926 B** pure-PQ | **~809 M** (+ 2 DB reads) | **~364 B** |
| FN-DSA (Falcon-512) hybrid | — | — | — | — | +1 533 B | — | — *(from RFC 165 / forum — **not measured**)* |
| ML-DSA (Dilithium) | — | — | — | — | +3 732 B | — | — *(from RFC 165 / forum — **not measured**)* |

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
- Because `PqAuthorize` is the first extension, the ~809 M `ref_time` is paid once
  per general transaction; the signature also commits to nonce/mortality/genesis/tip.

## Raw outputs

- `bench/results/native.json`, `bench/results/wasm.json`
- `bench/results/criterion-raw.txt` (full criterion output)
