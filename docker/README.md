# docker/ — pq-polkadot dev chain

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.**

A `polkadot-omni-node` dev chain running the `pq-runtime` wasm (manual seal, one
block per second), with JSON-RPC on `127.0.0.1:9944`.

## Run locally

```bash
docker compose -f docker/compose.yml up --build
# then, in another shell:
./scripts/demo.sh
```

The first `--build` compiles `polkadot-omni-node` and the runtime wasm and is
large (tens of minutes, several GB of build space). If you already have
`polkadot-omni-node` + `chain-spec-builder` installed locally, you can skip Docker
entirely and run the chain directly (this is what `scripts/demo.sh` expects by
default):

```bash
cargo build --release -p pq-runtime
chain-spec-builder create --relay-chain dev \
  --runtime target/release/wbuild/pq-runtime/pq_runtime.compact.compressed.wasm \
  named-preset development
polkadot-omni-node --chain chain_spec.json --dev --dev-block-time 1000 --tmp
```

## Exposing it publicly (DON'T, unless you mean it)

This is a **dev** chain seeded with the well-known `Alice..` keys and `--rpc-external`
in the container. Anyone who can reach the RPC port can drive it (including sudo as
Alice). To expose it on a server you would:

1. Put it behind a TLS-terminating reverse proxy (nginx/caddy) — never expose the
   raw `9944` to the internet.
2. Restrict `--rpc-methods=safe` and a strict `--rpc-cors`.
3. Firewall the port to known clients; add rate limiting.
4. Use a fresh genesis WITHOUT the well-known dev keys.

We deliberately do **not** deploy this anywhere. Hosting is the operator's call.
