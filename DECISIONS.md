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

---

## Open design questions hit (for the forum / RFC 165)

1. **Where to enforce "PQ-only".** RFC-thread consensus is that it must bind the
   transaction *signer*, not a call filter. We enforce it in a `TransactionExtension`
   (`EnforcePqMode`) — see `pallets/pq-guard`. Open: is a transaction extension what
   "proxy-like" (bkchr) meant, or is a `pallet-proxy` variant preferred?
2. **Pure-PQ address derivation.** `account = blake2_256(b"pq:slh-dsa-shake-128s:v0" || public)`.
   Open: should this be standardized in RFC 165 alongside a BIP39 hard-derivation path?
3. **Known bypasses** of a signer-only switch (proxies, permits, 7702, precompiles) —
   see `pallets/pq-guard/BYPASS.md`. v0 is "PQ-only for the transaction signer", not
   "PQ-secure".
