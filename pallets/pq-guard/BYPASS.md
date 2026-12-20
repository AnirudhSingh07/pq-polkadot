# BYPASS.md — known gaps in the "PQ-only" switch

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.** (v0.2 — proxy gap #1 now closed at
mode-switch; see below.)

The switch enforces **"PQ-only for the transaction signer"**: once an account is
in `PqOnly` mode, a classic (sr25519/ed25519/ECDSA) *top-level transaction
signature* from that account is rejected by the `PqAuthorize` transaction
extension, and only a PQ (`PqAuthorize`) signature can authorize a transaction
whose origin is that account. `Hybrid` requires *both* a classic envelope and a
PQ co-signature.

This is **not** the same as "PQ-secure". A classically-held key can still cause
state changes for a `PqOnly` account through paths that do not go through that
account's top-level transaction signature. Each is a deliberate, documented gap
for v0 — do not treat `PqOnly` as protection against a compromised curve key until
these are closed.

| # | Bypass | Why it would work | Status in this repo |
|---|--------|------------------------------|---------------------|
| 1 | **Pre-existing proxy with a curve delegate** | A `pallet-proxy` delegate dispatches `proxy(real=PqOnly, call)`. The *transaction signer* is the delegate, not the PqOnly account, so `PqAuthorize` only inspects the delegate's origin. If the delegate holds a classic key, it can move the PqOnly account's funds with a classic signature. | **CLOSED at mode-switch** (v0.2). `set_mode(PqOnly)` and `set_mode(Hybrid)` **fail with `ProxyBypassRisk`** while the account has any proxy delegate that is not itself in a PQ-enforcing mode (`PqOnly`/`Hybrid`). The account must remove the proxy or have the delegate switch to a PQ mode first. Tested: `t14_pqonly_blocked_by_unbound_proxy_delegate`, `t15_pqonly_allowed_when_delegate_is_pq_enforcing` (with `pallet-proxy` in the mock runtime). **Residual:** adding a *new* unbound proxy *after* entering PqOnly is not yet blocked — see note below. |
| 2 | **EIP-2612 permit in the assets ERC20 precompile** | A `permit` carries its own (secp256k1) signature validated inside the precompile, authorizing a transfer without a top-level extrinsic signature from the owner. | Documented; out of scope for v0 (no precompile in this pallet). |
| 3 | **Relayed EIP-7702 authorizations in `pallet-revive`** | A 7702 authorization tuple is signed with the EOA's curve key and relayed by someone else; the relayer is the tx signer. | Documented; out of scope for v0. |
| 4 | **`sr25519Verify` precompile at `0x900`** | Contracts can verify an sr25519 signature in-EVM and act on it; this is not a top-level tx signature and is invisible to `PqAuthorize`. | Documented; out of scope for v0. |
| 5 | **Pallet-internal calls / scheduler / multisig as other signer** | Calls dispatched by the scheduler, a multisig, or `utility::dispatch_as` do not carry the PqOnly account as the *transaction* signer. | Documented. The one-way switch guards the signer, not every origin path. |

### Note on the proxy closure (gap #1) and its residual

The closure is enforced in `set_mode` (and transitively `detach`, which is only
reachable from a PQ origin): you cannot *enter* `PqOnly`/`Hybrid` while a
non-PQ-enforcing delegate exists. It does **not** yet intercept `pallet-proxy`'s
`add_proxy`, so an account that is *already* `PqOnly` could, via a PQ-authorized
transaction, add a new classic-key delegate and reopen the bypass. Fully closing
this needs a proxy-aware call filter (reject `add_proxy` of a non-PQ-enforcing
delegate from a PqOnly/Hybrid account) or an `add_proxy` hook — deferred, and
noted as an Asset Hub-specific patch target since that is where `pallet-proxy`
actually lives in production.

Why "PQ-enforcing" (PqOnly/Hybrid) and not merely "PQ-bound (attached)": a delegate
that is only `Attached` still has a working classic key, so it could submit the
`proxy(..)` extrinsic with a classic signature and bypass the switch. Requiring the
delegate to be `PqOnly`/`Hybrid` means the delegate's own `proxy(..)` extrinsic
must itself be PQ-authorized.

### Why the other gaps stay open on THIS runtime

Gaps 2–4 (permit / EIP-7702 / `sr25519Verify` precompile) and the EVM pieces of
gap 5 **do not exist in this minimal runtime** — there is no `pallet-revive`,
assets ERC20 precompile, or EVM. They would need Asset Hub-specific patches to
address where those features actually live. Gap 5's scheduler/multisig/`dispatch_as`
origin paths are generic FRAME and remain open: the one-way switch guards the
*transaction signer*, not every origin path.

### What the switch *does* guarantee

- A directly-submitted, classically-signed extrinsic from a `PqOnly` account is
  rejected before dispatch (`InvalidTransaction::BadSigner`), enforced on the
  signer and not as a call filter (tests `t2`, `t8`).
- A `Hybrid` account's classic extrinsic is rejected unless it also carries a valid
  PQ co-signature over the same implication (tests `t10`–`t13`).
- Leaving `PqOnly`/`Hybrid` or `detach` is only reachable via a PQ-authorized
  origin, because the classic path is blocked upstream (test `t8`).
- Entering `PqOnly`/`Hybrid` is blocked while a non-PQ-enforcing proxy delegate
  exists (tests `t14`, `t15`).

### Open question for RFC 165 / the forum

Closing the remaining gaps argues either for enforcement deeper than a transaction
extension (e.g. a `pallet-proxy`-aware filter or `add_proxy` hook, or origin-level
checks), or for accepting that "PQ-only signer" and "PQ-secure account" are
different goals. This is exactly the "proxy-like vs transaction-extension" question
put to `@bkchr` and `@Zealynx` in `drafts/forum-reply-19829.md`.
