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
  after warm-up. This is a "first number" standalone harness, as allowed by the
  plan; the preferred route is `frame-omni-bencher` on the pallet benchmark once a
  benchmarking runtime wasm exists (see WORKLOG — dev chain is stretch Step 7).

## Results

| scheme | pk bytes | sig bytes | extrinsic overhead vs sr25519 | verify native (µs) | verify wasm (µs) | ref_time weight | proof_size |
|---|---:|---:|---:|---:|---:|---:|---:|
| **SLH-DSA-SHAKE-128s** (measured) | 32 | 7 856 | **+7 792 B** (bound) / **+7 824 B** (pure-PQ, incl. 32 B pk) | **399** | **784** | **~809 M** (`authorize_pq`, incl. verify + 2 reads + 1 write) | ~4 KB |
| FN-DSA (Falcon-512) hybrid | — | — | +1 533 B | — | — | — | — | *(from RFC 165 / forum — **not measured**)* |
| ML-DSA (Dilithium) | — | — | +3 732 B | — | — | — | — | *(from RFC 165 / forum — **not measured**)* |

Notes:

- **sig = 7 856 B, pk = 32 B, sk = 64 B** match FIPS 205 Table 2 for
  SLH-DSA-SHAKE-128s and are asserted in `sp-pq-verify` tests (fail loudly on
  mismatch).
- **Sign (native):** ~**396 ms** — the "s" (small-signature) parameter set is
  intentionally slow to sign; verification is cheap. This is why integration/bench
  runs that sign take tens of seconds.
- **Extrinsic overhead** counts the SLH-DSA signature (7 856 B) replacing an
  sr25519 signature (64 B) → +7 792 B; a pure-PQ general transaction also carries
  the 32-byte public key → +7 824 B. (The `AuthorizePq` enum/account framing adds
  a few more bytes of SCALE encoding.)
- **ref_time weight** for the on-chain `AuthorizePq` path is dominated by one wasm
  verify (~784 µs ⇒ 784 M ref_time units; 1 s = 1e12), plus storage access. See
  `pallets/pq-guard/src/weights.rs`. With the optional `pq-host` host function the
  verify would drop toward the native figure (~399 µs); host wiring into a node is
  pending (off critical path).
- **proof_size** is a conservative estimate for the `PqBinding` read + nonce
  access; refine with `frame-omni-bencher` once a benchmarking runtime exists.

## Raw outputs

- `bench/results/native.json`, `bench/results/wasm.json`
- `bench/results/criterion-raw.txt` (full criterion output)
