# pq-polkadot — design (v0.2)

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.**

Post-quantum account support for the Polkadot SDK, built **entirely on public SDK
APIs** — no fork, no change to `MultiSignature`. It ships SLH-DSA-SHAKE-128s
(FIPS 205); the design is scheme-agnostic so FN-DSA / ML-DSA slot in later as new
scheme ids.

## The pieces

- **`sp-pq-verify`** — a `no_std` `PqVerify` trait + the SLH-DSA-SHAKE-128s impl,
  plus the domain-separated message helpers.
- **`pallet-pq-guard`** — stores the per-account PQ binding + mode, and ships the
  single `PqAuthorize` transaction extension.
- **`runtime/`** — a minimal FRAME runtime wiring it all together with
  `PqAuthorize` placed **first** in the transaction-extension pipeline.

## Three account modes

```mermaid
stateDiagram-v2
    [*] --> Unbound
    Unbound --> Attached: attach(pq_key, pop_sig)
    Attached --> Hybrid: set_mode(Hybrid)
    Attached --> PqOnly: set_mode(PqOnly)
    Hybrid --> PqOnly: set_mode(PqOnly) via PQ-authorized origin
    PqOnly --> Attached: set_mode(Attached) via PQ-authorized origin
    Hybrid --> Attached: set_mode(Attached) via classic+PQ
    note right of Unbound
        No PQ key. Classic (curve) signing only.
    end note
    note right of Attached
        PQ key bound. Classic signing still authorizes.
    end note
    note right of Hybrid
        Classic envelope AND a PQ co-signature required (both keys).
        Pure-PQ general tx is rejected.
    end note
    note right of PqOnly
        Only the PQ key authorizes. Classic signing rejected (BadSigner).
    end note
```

Entering `PqOnly`/`Hybrid` is **blocked** while the account has a proxy delegate
that is not itself in a PQ-enforcing mode (closes the main proxy bypass; see the
table below).

## One extension, placed first

`PqAuthorize` is the **first** entry in the runtime's `TxExtension` tuple:

```mermaid
flowchart LR
    subgraph TxExtension pipeline
      direction LR
      PQ[PqAuthorize<br/>FIRST] --> NZ[CheckNonZeroSender] --> SV[CheckSpecVersion] --> TV[CheckTxVersion] --> G[CheckGenesis] --> E[CheckEra] --> N[CheckNonce] --> W[CheckWeight] --> P[ChargeTransactionPayment] --> R[WeightReclaim]
    end
```

Because it is first, the `inherited_implication` it verifies already contains the
call **plus the explicit and implicit data of every following extension** — so the
PQ signature commits to the **nonce, mortality era (+ block hash), genesis hash and
tip** with no special-casing. (This is the same property the legacy signed-extrinsic
payload has, and what the forum thread asked for.)

## Which origin can do what

```mermaid
flowchart TD
    A[Incoming transaction] --> B{origin}
    B -->|Signed who<br/>classic envelope| C{who's mode?}
    C -->|Unbound / Attached| OK1[pass through]
    C -->|PqOnly| BAD1[reject: BadSigner]
    C -->|Hybrid| D{valid PQ co-signature<br/>over the implication?}
    D -->|yes| OK2[pass: both keys]
    D -->|no| BAD2[reject: BadSigner / BadProof]
    B -->|None<br/>general transaction| E{PqAuthorize::Authorize?}
    E -->|Disabled| THRU[no origin set → rejected downstream]
    E -->|Authorize account,sig| F{account bound?}
    F -->|bound, Hybrid| BAD3[reject: BadSigner<br/>Hybrid needs classic too]
    F -->|bound, Attached/PqOnly| V[verify PQ sig → Signed account]
    F -->|unbound = pure-PQ| W2{account == derive pk?}
    W2 -->|yes| V
    W2 -->|no| BAD4[reject: BadSigner]
```

- **Pure-PQ account**: `account = blake2_256(b"pq:slh-dsa-shake-128s:v0" || public)`.
  No binding needed; the signer proves the account id is the derivation of the
  supplied public key.
- **`attach`** proves possession of the PQ secret key with a signature over
  `b"pq-attach:v0" || genesis || who || public`.

## Known bypasses (what the switch does NOT cover)

v0.2 is **"PQ-only for the transaction signer"**, not "PQ-secure account". Full
details and tests in [`pallets/pq-guard/BYPASS.md`](../pallets/pq-guard/BYPASS.md).

| # | Bypass | Status in this repo |
|---|--------|---------------------|
| 1 | Pre-existing proxy with a curve delegate | **Closed at mode-switch** (`ProxyBypassRisk`); residual: adding a new proxy after PqOnly |
| 2 | EIP-2612 permit (assets ERC20 precompile) | N/A here (no precompile); Asset Hub patch |
| 3 | EIP-7702 relayed auth (`pallet-revive`) | N/A here (no revive); Asset Hub patch |
| 4 | `sr25519Verify` precompile `0x900` | N/A here (no EVM); Asset Hub patch |
| 5 | scheduler / multisig / `dispatch_as` origins | Open (generic FRAME; switch guards the signer) |

## Weights (real, `frame-omni-bencher`)

`pq_authorize` ≈ **1.015 ms** per general transaction (one SLH-DSA verify), paid
once because the extension is first. `attach` ≈ 917 µs. Classic passthrough
(`enforce_pq_mode`) ≈ 9 µs. See [`bench/BENCHMARKS.md`](../bench/BENCHMARKS.md).
