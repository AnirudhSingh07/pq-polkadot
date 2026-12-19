# DRAFT — reply for forum thread 19829

> ⚠️ **NOT POSTED.** This is a draft only. Posting it, and the `@bkchr` /
> `@Zealynx` mentions below, will **notify those people** — do not post without
> explicit sign-off. Thread:
> https://forum.polkadot.network/t/our-post-quantum-and-ai-resilience-transition-after-the-advances-in-nov-2026/19829

---

We built a small, experimental (unaudited, testnet-only) reference
implementation of the SLH-DSA part of RFC 165 plus the one-way "PQ-only" switch,
to put numbers and a concrete enforcement point on the table. No fork of
polkadot-sdk and no change to `MultiSignature` — it's new crates + a pallet + one
transaction extension on the public SDK APIs (pinned to stable2026-12). Crypto is
RustCrypto `slh-dsa` (FIPS 205 final), cross-checked against `fips205` and the
NIST ACVP sigVer vectors.

Enforcement is on the **transaction signer**, not a call filter. A single
`PqAuthorize` extension, placed **first** in the pipeline (before `CheckNonce`,
`CheckMortality`, `CheckGenesis`, `ChargeTransactionPayment`), both rejects a
classic-signed tx from a `PqOnly` account and authorizes a general transaction via
an SLH-DSA signature over the **inherited implication**. Because it is first, the
signature commits to the nonce, mortality, genesis and tip automatically (replay
is caught by the normal `CheckNonce`; changing tip or mortality after signing
fails verification) — no bespoke per-field handling. Pure-PQ accounts are
supported (`id = blake2_256("pq:slh-dsa-shake-128s:v0" || pk)`).

Measured on an Apple M1 (laptop, not reference hardware):

| scheme | pk | sig | verify native | verify wasm | extrinsic length overhead vs sr25519 |
|---|---:|---:|---:|---:|---:|
| SLH-DSA-SHAKE-128s | 32 B | 7 856 B | ~399 µs | ~784 µs | +7 893 B (bound) / +7 926 B (pure-PQ) |
| FN-DSA (hybrid) | — | — | — | — | +1 533 B *(from RFC 165/forum, not measured)* |
| ML-DSA | — | — | — | — | +3 732 B *(from RFC 165/forum, not measured)* |

The `pq_authorize` extension weight is ~809 M ref_time (one wasm verify) with a
~364 B proof_size (one `PqBinding` + genesis read); weights are indicative
(mock-derived, not yet run through frame-omni-bencher). Signing is ~0.4 s (the
"s" set), verification is cheap; a `pq-host` host function brings on-chain verify
toward the native figure. We're explicit that v0 is "PQ-only for the signer",
**not** PQ-secure — pre-existing proxies, permits, 7702 relays, and the sr25519
precompile are documented bypasses.

One open question for **@bkchr** and **@Zealynx**: is a **transaction extension**
what "proxy-like" was meant to be, or would you prefer a `pallet-proxy` variant
(where the PQ key is a special proxy type and the switch restricts delegates)?
The trade-off we hit is exactly the proxy bypass above — a transaction extension
guards the signer cleanly but doesn't see proxy/scheduler origin paths. Credit to
Jeff Burdges' RFC 165 and to Raman Singh's earlier PQ benchmarks.
