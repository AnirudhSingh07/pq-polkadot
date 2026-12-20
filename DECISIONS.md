# DECISIONS — pq-polkadot

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.** Do not use with real funds or keys.

Each entry: options considered, choice, why, and how to reverse it.

---

## D1 — polkadot-sdk dependency source & version

- **Options:** (a) fork polkadot-sdk/sp-core/sp-runtime; (b) git deps on a branch;
  (c) crates.io umbrella `polkadot-sdk`; (d) crates.io individual `frame-*`/`sp-*`.
- **Choice:** (c) crates.io umbrella `polkadot-sdk = "2612.0.0"` (stable2026-12),
  `default-features = false`.
- **Why:** Hard rule forbids forking and mandates crates.io. The umbrella crate
  pins one coherent version set; individual crates carry divergent semver and are
  error-prone to align by hand.
- **Reverse:** swap to individual `frame-*`/`sp-*` crates, or bump the umbrella
  version, in `[workspace.dependencies]`.

## D2 — reference clone tag

- **Observation:** crates.io publishes `polkadot-sdk 2612.0.0`, but GitHub's final
  `polkadot-stable2612` tag is not yet cut (only `-rc1/-rc2/-rc3`).
- **Choice:** clone `polkadot-stable2612-rc3` into `../polkadot-sdk-ref` as the
  API reference; pin crates.io `2612.0.0`.
- **Why:** rc3 is the closest published source to the 2612.0.0 release; we only use
  it to read real trait/pallet signatures, not to build.
- **Reverse:** re-clone at the final `polkadot-stable2612` tag once it lands and
  re-verify any API we copied.

## D3 — SLH-DSA implementation (Step 1)

- **Options:** RustCrypto `slh-dsa 0.2.0`; integritychain `fips205 0.5.0`;
  (`krypteia-quantica`, `latticegate-slhdsa` — newer/less established, skipped).
- **Choice:** **`slh-dsa` (RustCrypto) = primary**, **`fips205` = differential
  oracle**.
- **Why:**
  - Both are **FIPS 205 final** (not round-3 SPHINCS+). Verified the finalized
    sizes below.
  - `slh-dsa` is `no_std` and builds for `wasm32-unknown-unknown` with
    `--no-default-features` (no alloc needed for verify) — confirmed. It is
    Apache-2.0 OR MIT (matches our Apache-2.0), part of the maintained RustCrypto
    `signatures` suite, and integrates the `signature` traits.
  - `fips205` is also FIPS 205 final and conveniently exposes `keygen_from_seed`
    with the same three 16-byte seeds as `slh-dsa`'s `slh_keygen_internal`, so the
    two produce **byte-identical keys and deterministic signatures** — an unusually
    strong differential oracle.
  - Neither crate advertises a completed third-party audit (treated as unaudited,
    consistent with the whole-repo label).
- **Sizes asserted (FIPS 205 Table 2, SLH-DSA-SHAKE-128s):** public key **32 B**,
  signature **7856 B**, secret key **64 B**. A test (`fips205_table2_sizes`) fails
  loudly if the crate ever disagrees.
- **Reverse:** `SlhDsaShake128s` is a thin `PqVerify` impl; swap the backing crate
  by re-implementing `verify` (and the CLI keygen/sign) against another crate.
  The trait, scheme id, message helper, and pallet are crate-agnostic.

## D4 — `slh-dsa` `alloc` feature left OFF

- **Observation:** enabling `slh-dsa/alloc` (without also `pkcs8/alloc`) fails to
  compile in 0.2.0 (alloc-gated pkcs8 `Document`/`SecretDocument` types).
- **Choice:** keep `slh-dsa` `no_std` with no `alloc`; use only stack `to_bytes()`.
- **Why:** we never need its `to_vec`/pkcs8 paths; avoids the broken feature combo
  and keeps the wasm build lean.
- **Reverse:** enable `slh-dsa` default features (alloc + pkcs8/alloc) if PKCS#8
  serialization is ever wanted (std only).

## D5 — scheme ids

- SLH-DSA-SHAKE-128s = `1`. Reserved: FN-DSA (Falcon) = `2` (later). The `PqVerify`
  trait carries `SCHEME_ID` so new schemes slot in without touching storage shape.

## D6 — domain separation

- Per-tx message: `b"pq-tx:v0" || scheme_id || genesis_hash || blake2_256(payload)`
  (fixed 73 B, no alloc). PoP (attach): `b"pq-attach:v0" || genesis_hash || who || public`.
  Distinct tags prevent a PoP signature being replayed as a tx signature and vice
  versa. `genesis_hash` binds signatures to one chain (anti cross-chain replay).

## D7 — one merged extension, placed FIRST (changed in v0-alpha.1)

- **Was (v0-alpha):** two extensions, `EnforcePqMode` then `AuthorizePq`, with
  `AuthorizePq` placed **last** so its signed payload was just `(ext_version, call)`.
  Replay was handled by a bespoke "fold the nonce into the signed message" hack,
  and mortality/genesis/tip were **not** covered by the PQ signature.
- **Now:** a single `PqAuthorize` extension placed **FIRST** in the tuple, ahead of
  `CheckNonce`, `CheckMortality`, `CheckGenesis`, `ChargeTransactionPayment`.
- **Why:** when an authorizing extension is first, its `inherited_implication`
  already contains the call plus the explicit *and* implicit data of every
  following extension. Verifying the PQ signature over that implication means the
  **nonce, mortality era (+ its block hash), genesis hash and tip are all signed**
  with no special-casing — exactly how the legacy signed-extrinsic payload works,
  and what the forum thread asked for. This let us **delete the nonce-in-message
  workaround**: replay is now rejected by the normal `CheckNonce` (`Stale`), and
  tampering with tip or mortality after signing fails verification (`BadProof`).
  Merging the two extensions into one also matches "the switch belongs on the
  signer": the same code that authorizes a general tx also rejects a classic-signed
  tx from a `PqOnly` account (`BadSigner`), by inspecting the already-`Signed`
  origin it receives on the classic path.
- **Verified against source:** `pallet-verify-signature`'s extension (first in its
  pipeline, `inherited_implication.using_encoded(blake2_256)`) and the tuple
  `validate`/`ImplicationParts` encoding in
  `sp-runtime/.../transaction_extension/mod.rs` (`../polkadot-sdk-ref`).
- **Reverse:** split back into two extensions and/or move ordering; but then the
  signer payload no longer covers the following extensions and the nonce hack
  would have to return. Not recommended.

## D8 — minimal `runtime/` crate (v0.2)

- **Options for a real runtime to carry `pallet-pq-guard`:** (a) the polkadot-sdk
  **minimal** (solochain) template — no consensus, uses the umbrella `polkadot-sdk`
  crate; (b) the **parachain** template — cumulus + Aura + XCM, runs out-of-the-box
  on `polkadot-omni-node`; (c) hand-rolled from individual `frame-*`/`sp-*` crates.
- **Choice:** (a). `runtime/` is a minimal solochain runtime built on the umbrella
  `polkadot-sdk = 2612.0.0` (`runtime` feature) with `frame-system`,
  `pallet-timestamp`, `pallet-balances`, `pallet-sudo` (dev), `pallet-transaction-payment`,
  `pallet-proxy` and `pallet-pq-guard`. The `TxExtension` tuple places
  `PqAuthorize<Runtime>` **first** (D7), ahead of the standard
  `CheckNonZeroSender/CheckSpecVersion/CheckTxVersion/CheckGenesis/CheckEra/CheckNonce/CheckWeight`,
  `ChargeTransactionPayment` and `WeightReclaim`.
- **Why:** it is the smallest real FRAME runtime that produces a benchmarking
  wasm (so `frame-omni-bencher` yields real weights) and exercises the exact
  extension pipeline. The umbrella crate unifies cleanly with the pallet's
  individual `frame-* = 51.x` deps (D1). The parachain template (b) would also
  satisfy "no custom node" but drags in cumulus/XCM/Aura, which is a much larger
  and more fragile surface than v0.2 needs; we keep it as the reverse path if
  omni-node turns out to require a parachain runtime (see the node decision).
- **Fee model:** `WeightToFee = IdentityFee` so the ~0.8 ms SLH-DSA verify weight
  shows up directly as a fee in the demo; `LengthToFee = FixedFee<1>`.
- **Reverse:** re-base `runtime/src/lib.rs` on the parachain template and add
  `cumulus-pallet-parachain-system` + `pallet-aura` if a parachain/omni-node-native
  runtime is wanted.

## D9 — `Hybrid` mode semantics (v0.2)

- **What `Hybrid` requires:** a classic (sr25519 envelope) transaction from a
  `Hybrid` account must ALSO carry a PQ co-signature inside `PqAuthorize::Authorize`,
  addressed to the signer, over the **same inherited implication** the first
  extension sees (call + nonce + mortality + genesis + tip). Both the envelope
  signature and the PQ co-signature must verify. Enforced in `PqAuthorize::validate`
  on the classic path.
- **Decision on a pure-PQ *general* transaction from a `Hybrid` account:**
  **REJECTED** (`InvalidTransaction::BadSigner`).
  - **Options:** (a) accept it (the bound PQ key alone authorizes, like a
    `PqOnly`/pure-PQ account); (b) reject it (require the classic envelope too).
  - **Choice:** (b).
  - **Why:** the whole point of `Hybrid` is defence-in-depth during the transition —
    *both* the classic key and the PQ key must sign, so that compromise of **either
    key alone** is insufficient to move funds. Accepting a PQ-only general
    transaction would let someone holding just the PQ key transact, collapsing
    `Hybrid` into "PQ authorizes alone" and defeating the both-keys guarantee. An
    account that wants PQ-only authorization should use `PqOnly` instead.
  - **Consequence:** leaving `Hybrid` (`set_mode`/`detach`) therefore also needs the
    classic envelope + PQ co-signature, symmetric with how leaving `PqOnly` needs a
    PQ-authorized origin.
- **Weight:** the Hybrid classic path performs exactly one SLH-DSA verify plus the
  binding read, i.e. the same work as `pq_authorize`; the `weight()` fn already
  returns `pq_authorize()` for the `Authorize` variant, so no new weight is needed.
- **Reverse:** flip the general-path `Mode::Hybrid` branch to fall through (accept
  PQ-only) if the transition model changes; update tests t10–t13.

## D10 — dev node: omni-node vs thin node (v0.2, EMPIRICAL)

- **Goal:** run `runtime/` as a local dev chain. Plan preference: `polkadot-omni-node --dev`
  (no custom node); fallback: a thin node binary if omni-node can't load it.
- **What we tried (all on the installed `polkadot-omni-node 0.28.0` /
  `chain-spec-builder 24.0.0`):**
  1. Chain spec from the **benchmarks** wasm → node error: runtime requires
     `ext_benchmarking_*` host functions. Fix: use the **plain** (non-benchmarks)
     wasm for the chain spec. (Benchmarks wasm is for `frame-omni-bencher` only.)
  2. Plain wasm → omni-node starts but **panics**: `AuraApi_slot_duration is not
     found`. omni-node always builds an **Aura node** and calls `AuraApi` even in
     `--dev` manual-seal mode. Fix: add a stub `sp_consensus_aura::AuraApi` impl to
     the runtime (slot 1000 ms, empty authorities) — no `pallet-aura` needed.
  3. With the AuraApi stub → omni-node now fails: **"Failed to retrieve the
     parachain id"**. It expects `GetParachainInfo` / a parachain-info pallet, and
     (for block production) the `cumulus-pallet-parachain-system` validation-data
     inherent.
- **Conclusion:** `polkadot-omni-node` is **parachain-shaped**. Running `runtime/`
  on it would mean turning it into a parachain runtime (add
  `cumulus-pallet-parachain-system` + `pallet-aura` + `parachain-info`, genesis
  `para_id`, collation APIs). That is a large change and drags in cumulus. So, per
  the plan's fallback, omni-node **cannot load this minimal solochain runtime**.
- **Choice:** keep the minimal solochain runtime (the honest, minimal enforcement
  surface) + the AuraApi stub (harmless; omni-node queries it even in dev), and
  add a **thin manual-seal node** `node/` (`pq-node`, adapted from the polkadot-sdk
  minimal template, pulls the node-side SDK). `pq-node --dev --consensus
  manual-seal-1000` runs `pq-runtime` and `scripts/demo.sh` / `pq-cli` drive the
  **live chain**: funding, attach, `set_mode(PqOnly)`, a classic transfer
  **rejected** (`BadSigner` = "Invalid signing address"), and PQ **general
  transactions accepted** for both an attached account and a pure-PQ account — all
  over JSON-RPC. (The ~15 GB node build was feasible after freeing disk; on this
  8 GB machine the final link needs `-j1` to avoid OOM.)
- **CLI boundary:** `pq-cli` can't use `subxt` out of the box (our custom
  `PqAuthorize` is the first extension and subxt doesn't know it), so the runtime
  exposes std-only `cli_support` helpers that assemble the exact classic
  `SignedPayload` and the general-transaction implication; `pq-cli` only holds keys
  and talks RPC. The PQ implication is built by hand to match the first extension's
  `inherited_implication` (verified live: the SLH-DSA signature checks out on-chain).
- **Reverse:** adopt the parachain template for `runtime/` to get omni-node
  "no custom node"; the thin node remains the simpler path for a solochain runtime.

---

## Open design questions hit (for the forum / RFC 165)

1. **Where to enforce "PQ-only".** RFC-thread consensus is that it must bind the
   transaction *signer*, not a call filter. We enforce it in a single
   `TransactionExtension` (`PqAuthorize`, placed first; see D7). Open: is a
   transaction extension what "proxy-like" (bkchr) meant, or is a `pallet-proxy`
   variant preferred?
2. **Pure-PQ address derivation.** `account = blake2_256(b"pq:slh-dsa-shake-128s:v0" || public)`.
   Open: should this be standardized in RFC 165 alongside a BIP39 hard-derivation path?
3. **Known bypasses** of a signer-only switch (proxies, permits, 7702, precompiles) —
   see `pallets/pq-guard/BYPASS.md`. v0 is "PQ-only for the transaction signer", not
   "PQ-secure".
