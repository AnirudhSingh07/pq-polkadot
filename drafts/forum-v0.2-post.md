# DRAFT — v0.2 forum reply (thread 19829)

> ⚠️ **NOT POSTED.** Draft only. Posting it notifies the `@`-mentioned people.
> Before posting: (1) confirm the repo link below is **public**, (2) decide which
> `@`-mentions to keep. Thread:
> https://forum.polkadot.network/t/our-post-quantum-and-ai-resilience-transition-after-the-advances-in-nov-2026/19829
> Everything below the line is the post body.

---

Following up on our earlier note in this thread — we've taken the SLH-DSA + one-way
"PQ-only" switch from a pallet sketch to a **running dev chain with real weights**.
Still **experimental, unaudited, testnet-only**, but you can now drive the whole
flow end to end.

**What it is:** no fork of polkadot-sdk, no change to `MultiSignature` — new crates
+ one pallet + a single transaction extension on the public SDK APIs (pinned
stable2026-12). Crypto is RustCrypto `slh-dsa` (FIPS 205 final), cross-checked
against `fips205` and the NIST ACVP sigVer vectors.

## Numbers (real — laptop baseline, Apple M1, not reference HW)

Pallet weights via `frame-omni-bencher` against the runtime wasm (steps 50, repeat 20):

| path | weight (ref_time) |
|---|---:|
| `pq_authorize` — per general PQ tx (one SLH-DSA verify, paid once) | **~1.015 ms** |
| `attach` — proof-of-possession | **~917 µs** |
| classic passthrough | **~9 µs** |

| scheme | pk | sig | verify (wasm) | extrinsic size vs sr25519 |
|---|---:|---:|---:|---:|
| **SLH-DSA-SHAKE-128s** | 32 B | 7 856 B | ~784 µs | **+7.9 KB** |
| FN-DSA (hybrid) | — | — | — | +1.5 KB *(RFC 165 — not measured)* |
| ML-DSA | — | — | — | +3.7 KB *(RFC 165 — not measured)* |

The dominant cost is the **7.9 KB signature**, not the ~1 ms verify — which is why
RFC 165's FN-DSA hybrid looks right for the common case.

## Try it

```
cargo build --release -p pq-node
./target/release/pq-node --dev --consensus manual-seal-1000 --tmp
./scripts/demo.sh   # another shell
```

`demo.sh` funds an account, `attach`es an SLH-DSA key, flips it to `PqOnly`, then
shows a **classic transfer rejected** (`BadSigner`), a **PQ-signed general tx
accepted**, and a **pure-PQ account** paying its own way — all as real extrinsics
over RPC. (`polkadot-omni-node` is parachain-shaped and won't load a solochain
runtime, so we ship a thin manual-seal node.)

## Design, in one line

`PqAuthorize` is placed **first** in the `TxExtension` tuple, so the implication it
verifies already covers the call + every following extension's data — the SLH-DSA
signature commits to **nonce, mortality, genesis and tip** with no per-field
handling, and the same extension rejects a classic tx from a `PqOnly` signer.
Modes: `Attached` / `Hybrid` (both keys) / `PqOnly`. Pure-PQ id =
`blake2_256("pq:slh-dsa-shake-128s:v0" || pk)`.

## Honest about what's NOT done

- **"PQ-only for the signer," not PQ-secure.** The **proxy** bypass is closed at
  mode-switch; a proxy added *afterwards*, permits, EIP-7702, and the `sr25519Verify`
  precompile are not addressed here (they'd need Asset Hub-specific patches).
- **Host function not yet wired into a node** (see Q2).
- Unaudited; FN-DSA/ML-DSA are reserved scheme ids, not implemented.

## Questions for the thread

1. **@bkchr / @Zealynx** — is a **transaction extension** the "proxy-like" thing you
   had in mind, or would you prefer a `pallet-proxy` variant (PQ key as a proxy
   type, switch restricting delegates)? The trade-off is exactly the proxy/scheduler
   origin paths a signer-level extension can't see.
2. **@burdges** — at ~1 ms for in-runtime SLH-DSA verify, is a dedicated **host
   function** still worth an RFC, or is in-wasm verify fine at expected PQ volumes?
3. Is the **7.9 KB signature** (not verify time) the real blocker on Asset Hub — i.e.
   should the hybrid be the default?
4. Should the **pure-PQ address derivation** `blake2_256(domain || pk)` be
   standardized in RFC 165?

Repo: https://github.com/AnirudhSingh07/pq-polkadot — issues/PRs welcome. Credit to
Jeff Burdges' RFC 165 and Raman Singh's earlier PQ benchmarks.

<!-- ~560 words -->
