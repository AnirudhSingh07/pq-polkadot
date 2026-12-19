# pq-polkadot

> ⚠️ **EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.** Do not use with real funds or keys.

Post-quantum account support for the Polkadot SDK, starting with
**SLH-DSA-SHAKE-128s (FIPS 205)**. A reference implementation and test bed for the
open questions in draft [RFC 165](https://github.com/polkadot-fellows/RFCs/pull/165)
(SLH-DSA host call; FN-DSA and hybrids later) and the forum discussion on a one-way
**"PQ-only" account switch** enforced on the transaction signer.

No fork of polkadot-sdk / sp-core / sp-runtime and no change to `MultiSignature`:
everything here is new crates + a FRAME pallet + transaction extensions built on the
public SDK APIs, depending on `polkadot-sdk 2612.0.0` from crates.io.

This README is filled out as the deliverable lands. See `WORKLOG.md`,
`DECISIONS.md`, and (for the known gaps) `pallets/pq-guard/BYPASS.md`.

## Status

- [x] `sp-pq-verify` — `PqVerify` trait + SLH-DSA-SHAKE-128s, `no_std`, wasm-clean,
      NIST ACVP conformance + 1000-iteration differential tests.
- [ ] `pq-sign` CLI
- [ ] `pallet-pq-guard` + `EnforcePqMode` / `AuthorizePq` extensions + benchmarks
- [ ] host function crate
- [ ] benchmarks + `BENCHMARKS.md`

## Credits

Draft RFC 165 (Jeff Burdges); the forum discussion by Bastian Köcher (`@bkchr`) and
Zealynx (`@Zealynx`); prior PQ benchmarking by Raman Singh
([github.com/singhraman84](https://github.com/singhraman84)).

## License

Apache-2.0.
