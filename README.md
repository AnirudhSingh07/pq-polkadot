# pq-polkadot

> ⚠️ **EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.** Do not use with real funds or
> keys. Nothing here has been audited. Signatures, storage layouts, and
> transaction formats may change without notice.

Post-quantum account support for the Polkadot SDK, starting with
**SLH-DSA-SHAKE-128s (FIPS 205)**. This is a reference implementation and test
bed for the open questions in draft
[RFC 165](https://github.com/polkadot-fellows/RFCs/pull/165) (an SLH-DSA host
call now; FN-DSA / hybrids later) and the forum discussion on a one-way
**"PQ-only" account switch** that must be enforced on the *transaction signer*.

No fork of `polkadot-sdk` / `sp-core` / `sp-runtime`, and no change to
`MultiSignature`: everything is new crates + a FRAME pallet + transaction
extensions built on the public SDK APIs, depending on individual `frame-*` /
`sp-*` crates from **crates.io** pinned to the versions the `polkadot-sdk 2612.0.0`
umbrella (stable2026-12) depends on. Scheme-agnostic, so FN-DSA (Falcon) can be
added later as another scheme id + `PqVerify` impl.

## What's here

| crate | what |
|---|---|
| `crates/sp-pq-verify` | `no_std` `PqVerify` trait + `SlhDsaShake128s` impl + domain-separated `pq_message`. wasm-clean. |
| `crates/pq-sign` | `pq-sign` CLI: offline keygen / address / sign-attach / sign-tx. |
| `crates/pq-cli` | `pq-cli`: drives a live dev chain over RPC — funds, attaches, flips PqOnly, submits classic AND PQ general transactions. |
| `node/` | thin manual-seal dev node (`pq-node`) that runs `pq-runtime` (omni-node can't; D10). |
| `pallets/pq-guard` | FRAME pallet (`attach`/`set_mode`/`detach`) + the single `PqAuthorize` transaction extension (first in the pipeline). Enforces `Attached`/`Hybrid`/`PqOnly`; closes the proxy bypass at mode-switch. Mock runtime (with `pallet-proxy`) + benchmarks. |
| `runtime/` | minimal FRAME runtime embedding the pallet (`PqAuthorize` first), for real weights (`frame-omni-bencher`) and a dev chain. |
| `host/` | feature-gated SLH-DSA host function (`sp-runtime-interface`). |
| `bench/` | native (criterion) + wasm (wasmtime) verify benchmarks; `./bench/run.sh`. |
| `docker/`, `scripts/demo.sh` | dev-chain image + the end-to-end demo. |
| `vectors/` | NIST ACVP SLH-DSA-SHAKE-128s sigVer vectors (checked in, with source + SHA-256). |

## Design (≈15 lines)

- An account **binds** a PQ public key with `attach(scheme, public, pop_sig)`,
  proving possession via a PQ signature over `b"pq-attach:v0" || genesis || who || public`.
- `set_mode(mode)` moves between `Attached`, **`Hybrid`** (classic envelope AND a
  PQ co-signature required — both keys) and **`PqOnly`** (PQ only). Entering
  `PqOnly`/`Hybrid` is allowed from the curve key, but is **blocked** while a proxy
  delegate is not itself PQ-enforcing (closes the proxy bypass; see BYPASS.md).
- A single **`PqAuthorize`** transaction extension, placed **FIRST** in the
  pipeline (ahead of `CheckNonce`, `CheckMortality`, `CheckGenesis`,
  `ChargeTransactionPayment`), does two jobs:
  - classic-signed origin whose signer is `PqOnly` → rejected with `BadSigner`
    (enforced on the *signer*, not as a call filter);
  - general transaction (`None` origin) → verify a PQ signature over the
    **inherited implication** and set the origin to `Signed(account)`.
- Because `PqAuthorize` is first, the implication it signs already includes every
  following extension's data, so the PQ signature commits to the **nonce,
  mortality, genesis and tip** automatically — replay is caught by the normal
  `CheckNonce`, and tampering with tip/mortality after signing fails verification.
  (No bespoke nonce-in-message handling; changed in v0-alpha.1, see DECISIONS D7.)
- Leaving `PqOnly` / `detach` is only reachable via a PQ-authorized origin,
  because the classic path is blocked upstream by the same extension.
- A **pure-PQ account** needs no binding: its id is
  `blake2_256(b"pq:slh-dsa-shake-128s:v0" || public)`.
- Verification goes through one `pq_verify_dispatch` seam (in-runtime by default,
  or the `pq-host` host function), so a new scheme is one `match` arm + one
  `PqVerify` impl.

## Try it in 5 minutes

```bash
# 1. The end-to-end demo: fund → attach SLH-DSA → PqOnly → classic REJECTED →
#    PQ-signed general-tx ACCEPTED → pure-PQ account → Hybrid needs both keys.
#    Drives the REAL PqAuthorize extension pipeline and narrates each step.
./scripts/demo.sh
```

Expected output (abridged):

```
[2] attach: bound a 32-byte SLH-DSA public key (mode = Attached)
[3] set_mode(PqOnly): classic signing now disabled for this account
[4] classic transfer  → REJECTED (BadSigner) ✔
[5] PQ general-tx transfer → ACCEPTED (fee Some(289859900)) ✔
[6] pure-PQ account (id = blake2(domain||pk)) transfer → ACCEPTED ✔
[7] Hybrid account, classic-only tx → REJECTED (needs PQ co-signature) ✔
All steps passed. Same enforcement a live chain runs.
```

More:

```bash
# crypto crate: ACVP conformance + differential + wasm build
cargo test -p sp-pq-verify
cargo build -p sp-pq-verify --target wasm32-unknown-unknown --no-default-features

# the pallet: 17 integration tests (classic reject, PQ accept, replay, hybrid, proxy)
cargo test -p pallet-pq-guard

# the offline signing CLI
cargo run -p pq-sign -- keygen  --seed $(python3 -c "print('5a'*48)")
cargo run -p pq-sign -- address --seed $(python3 -c "print('5a'*48)")

# crypto benchmarks (native + wasm) -> bench/results/*.json
./bench/run.sh

# real pallet weights from the runtime wasm (needs frame-omni-bencher):
cargo build --release -p pq-runtime --features runtime-benchmarks
frame-omni-bencher v1 benchmark pallet \
  --runtime target/release/wbuild/pq-runtime/pq_runtime.compact.compressed.wasm \
  --genesis-builder runtime --genesis-builder-preset development \
  --pallet pallet_pq_guard --extrinsic "*" --steps 50 --repeat 20 \
  --template .maintain/frame-weight-template.hbs \
  --output pallets/pq-guard/src/weights.rs
```

**Live dev chain:** `polkadot-omni-node` is parachain-shaped and can't load this
minimal solochain runtime (DECISIONS D10), so a thin manual-seal node (`node/`) is
included. Run it and `demo.sh` auto-switches to submitting REAL extrinsics (classic
sr25519 + PQ general transactions) over RPC via `pq-cli`:

```bash
cargo build --release -p pq-node
./target/release/pq-node --dev --consensus manual-seal-1000 --tmp   # RPC on :9944
# in another shell:
./scripts/demo.sh            # detects the node → runs the on-chain demo
```

Verified live output:

```
[1] funded user with 1000000000000; user balance now 1000000000000
[2] attach: bound SLH-DSA key to user (mode = Attached)
[3] set_mode(PqOnly): classic signing now disabled for user
[4] classic transfer → REJECTED by node ✔  (Invalid signing address)
[5] PQ general-tx transfer → ACCEPTED ✔  (dest 0 → 200)
[6] pure-PQ account … → ACCEPTED ✔  (dest2 0 → 300)
All steps passed against a LIVE chain.
```

See `BENCHMARKS.md` for numbers (in-runtime `pq_authorize` ≈ 1.015 ms via
`frame-omni-bencher`; native verify ≈ 399 µs; signature 7 856 B on an Apple M1).

## Deliberately NOT done (v0.2)

- **Not PQ-secure, only "PQ-only for the transaction signer."** The **proxy**
  bypass is now closed *at mode-switch* (you can't enter `PqOnly`/`Hybrid` with a
  non-PQ-enforcing delegate), but adding a proxy *after* is not yet gated, and
  EIP-2612 permits / EIP-7702 relays / the `sr25519Verify` precompile don't exist
  in this minimal runtime (Asset Hub patches). scheduler/multisig origins stay
  open. See [`pallets/pq-guard/BYPASS.md`](pallets/pq-guard/BYPASS.md).
- **No FN-DSA / ML-DSA** yet (scheme id 2 reserved for FN-DSA).
- **Host function not wired into a node** (compiling, unit-tested interface only).
- **No SS58 / BIP39 derivation** in the CLI (raw 48-byte seed only) — an open
  question for RFC 165.
- Not audited. Not for mainnet. Not for real keys.

## Credits

- Draft **RFC 165** — **Jeff Burdges** (the SLH-DSA host call, FN-DSA, and the
  sr25519+FN-DSA hybrid design this builds toward).
- **Bastian Köcher** (`@bkchr`, Parity) — the "proxy-like" suggestion.
- **Zealynx** — the one-way "PQ-only" switch enforced on the transaction signer.
- Prior PQ benchmarking by **Raman Singh**
  ([github.com/singhraman84](https://github.com/singhraman84)).

Crypto by RustCrypto `slh-dsa` (primary) with `fips205` as a differential oracle.

## License

Apache-2.0. See [LICENSE](LICENSE).
