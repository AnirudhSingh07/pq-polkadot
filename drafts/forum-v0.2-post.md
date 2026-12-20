# DRAFT — v0.2 main forum post (thread 19829)

> ⚠️ **NOT POSTED.** Draft only. Posting it (and the `@` mentions) notifies those
> people — do not post without explicit sign-off. The numbered questions at the end
> are deliberately editable; forum replies may reshape them.
> Thread: https://forum.polkadot.network/t/.../19829

---

## TL;DR

We have an **experimental, unaudited, testnet-only** reference implementation of
the SLH-DSA part of RFC 165 plus the one-way "PQ-only" account switch, now with a
**real FRAME runtime and real `frame-omni-bencher` weights**. No fork of
polkadot-sdk, no change to `MultiSignature` — new crates + one pallet + a single
transaction extension on the public SDK APIs (pinned stable2026-12). Crypto is
RustCrypto `slh-dsa` (FIPS 205 final), cross-checked against `fips205` and the NIST
ACVP sigVer vectors. You can run a dev chain and drive the whole flow end to end.

## Numbers (real; laptop baseline, Apple M1, not reference HW)

| extrinsic / path | weight (ref_time) | note |
|---|---:|---|
| `pq_authorize` (per general PQ tx) | **~1.015 ms** | one SLH-DSA verify, paid once (extension is first) |
| `attach` (proof-of-possession) | **~917 µs** | one verify + store binding |
| classic passthrough (`enforce_pq_mode`) | **~9 µs** | storage read only |

| scheme | pk | sig | verify native | verify wasm | extrinsic length vs sr25519 |
|---|---:|---:|---:|---:|---:|
| **SLH-DSA-SHAKE-128s** | 32 B | 7 856 B | ~399 µs | ~784 µs | **+7 893 B** (bound) / +7 926 B (pure-PQ) |
| FN-DSA (hybrid) | — | — | — | — | +1 533 B *(RFC 165 / forum — not measured)* |
| ML-DSA | — | — | — | — | +3 732 B *(RFC 165 / forum — not measured)* |

Weights produced by `frame-omni-bencher` against the runtime wasm (steps 50,
repeat 20). The dominant real cost is the **7.8 KB signature**, not the verify —
which is why RFC 165's FN-DSA hybrid is attractive for the common case.

## Try it in 5 minutes

```bash
cargo build --release -p pq-node
./target/release/pq-node --dev --consensus manual-seal-1000 --tmp   # RPC :9944
./scripts/demo.sh    # in another shell → submits REAL extrinsics via pq-cli
```

`demo.sh` funds a fresh account, `attach`es an SLH-DSA key, flips it to `PqOnly`,
shows a **classic transfer rejected** (`BadSigner`), a **PQ-signed general-tx
transfer accepted**, and a **pure-PQ account** paying its own way — on a live chain.
(With no node running it falls back to a node-free run of the same pipeline.)
Heads-up: `polkadot-omni-node` is parachain-shaped and can't load this solochain
runtime, so we ship a thin manual-seal node; `docker/` wraps it.

## Design (one extension, placed first)

`PqAuthorize` is **first** in the `TxExtension` tuple, so the `inherited_implication`
it verifies already contains the call + the explicit *and* implicit data of every
following extension. The SLH-DSA signature therefore commits to **nonce, mortality,
genesis and tip** with no per-field handling: replay is caught by the normal
`CheckNonce`; changing tip or era after signing fails verification. The same
extension rejects a classic-signed tx from a `PqOnly` signer. Three modes:
`Attached` (classic still works), `Hybrid` (classic envelope **and** a PQ
co-signature required — both keys), `PqOnly` (PQ only). Pure-PQ accounts:
`id = blake2_256("pq:slh-dsa-shake-128s:v0" || pk)`. Full design + diagrams in
`docs/design.md`.

## Deliberately NOT done (and honest about it)

- **Not PQ-secure, only PQ-for-the-signer.** We close the **proxy** bypass at
  mode-switch (you can't enter `PqOnly`/`Hybrid` while a non-PQ-enforcing delegate
  exists), but adding a proxy *after* is not yet gated, and permits / EIP-7702 /
  the `sr25519Verify` precompile don't exist in this minimal runtime and would need
  Asset Hub-specific patches. See `BYPASS.md`.
- **Host function not yet wired into a node** — on-chain verify would drop from
  ~1 ms toward the ~0.4 ms native figure with a `pq-host` call (see question 2).
- **Unaudited crypto and code.** Testnet only.
- No BIP39/SS58 niceties beyond what the demo CLI needs; FN-DSA/ML-DSA are reserved
  scheme ids, not implemented.

## Questions (editable)

1. **@bkchr / @Zealynx** — is a **transaction extension** the "proxy-like"
   mechanism you had in mind, or would you prefer a `pallet-proxy` variant (PQ key
   as a special proxy type, switch restricts delegates)? The trade-off is exactly
   the proxy/scheduler origin paths a signer-level extension doesn't see.
2. **@burdges** — at ~0.8–1.0 ms for an in-runtime SLH-DSA verify, is a dedicated
   **host function** still worth an RFC, or is in-wasm verify fine at expected PQ
   tx volumes?
3. Is the **7.8 KB signature** (not the verify time) the real blocker for SLH-DSA
   on Asset Hub, and should the default therefore be the FN-DSA hybrid?
4. For the **pure-PQ address derivation**, should `blake2_256(domain || pk)` be
   standardized in RFC 165, alongside a hard-derivation path?

## Feedback

Repo: <link>. Issues/PRs welcome; reply here or tag us. Credit to Jeff Burdges'
RFC 165 and Raman Singh's earlier PQ benchmarks.

*(~720 words.)*
