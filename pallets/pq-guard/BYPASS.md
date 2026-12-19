# BYPASS.md — known gaps in the v0 "PQ-only" switch

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.**

v0 enforces **"PQ-only for the transaction signer"**: once an account is in
`PqOnly` mode, a classic (sr25519/ed25519/ECDSA) *top-level transaction signature*
from that account is rejected by the `EnforcePqMode` transaction extension, and
only a PQ (`AuthorizePq`) signature can authorize a transaction whose origin is
that account.

This is **not** the same as "PQ-secure". A classically-held key can still cause
state changes for a `PqOnly` account through paths that do not go through that
account's top-level transaction signature. Each is a deliberate, documented gap
for v0 — do not treat `PqOnly` as protection against a compromised curve key until
these are closed.

| # | Bypass | Why it still works under v0 | Status in this repo |
|---|--------|------------------------------|---------------------|
| 1 | **Pre-existing `Any` proxy with a curve delegate** | A `pallet-proxy` delegate dispatches `proxy(real=PqOnly, call)`. The *transaction signer* is the delegate, not the PqOnly account, so `EnforcePqMode` never inspects the PqOnly account. The call then acts on the PqOnly account's behalf. | Documented. Ignored test `bypass_proxy_is_not_closed` in `tests.rs`. Closing it needs proxy-creation to be gated, or `EnforcePqMode` to look through proxy calls. |
| 2 | **EIP-2612 permit in the assets ERC20 precompile** | A `permit` carries its own (secp256k1) signature validated inside the precompile, authorizing a transfer without a top-level extrinsic signature from the owner. | Documented; out of scope for v0 (no precompile in this pallet). |
| 3 | **Relayed EIP-7702 authorizations in `pallet-revive`** | A 7702 authorization tuple is signed with the EOA's curve key and relayed by someone else; the relayer is the tx signer. | Documented; out of scope for v0. |
| 4 | **`sr25519Verify` precompile at `0x900`** | Contracts can verify an sr25519 signature in-EVM and act on it; this is not a top-level tx signature and is invisible to `EnforcePqMode`. | Documented; out of scope for v0. |
| 5 | **Pallet-internal calls / scheduler / multisig as other signer** | Calls dispatched by the scheduler, a multisig, or `utility::dispatch_as` do not carry the PqOnly account as the *transaction* signer. | Documented. The one-way switch guards the signer, not every origin path. |

### What v0 *does* guarantee

- A directly-submitted, classically-signed extrinsic from a `PqOnly` account is
  rejected before dispatch (`InvalidTransaction::BadSigner`), enforced on the
  signer and not as a call filter (tests `t2`, `t6`).
- Leaving `PqOnly` or `detach` is only reachable via a PQ-authorized origin,
  because the classic path is blocked upstream (test `t6`).

### Open question for RFC 165 / the forum

Closing gaps 1–5 argues either for enforcement deeper than a transaction
extension (e.g. a `pallet-proxy`-aware filter, or origin-level checks), or for
accepting that "PQ-only signer" and "PQ-secure account" are different goals. This
is exactly the "proxy-like vs transaction-extension" question put to `@bkchr` and
`@Zealynx` in `drafts/forum-reply-19829.md`.
