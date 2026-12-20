# docker/ — pq-polkadot dev chain

**EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.**

The thin `pq-node` running the `pq-runtime` wasm (manual seal, one block per
second), with JSON-RPC on `127.0.0.1:9944`. (`polkadot-omni-node` is
parachain-shaped and cannot load this solochain runtime — see DECISIONS D10 — so
we ship our own minimal node.)

## Run locally

```bash
docker compose -f docker/compose.yml up --build
# then, in another shell:
./scripts/demo.sh
```

The first `--build` compiles the node and is large (tens of minutes, several GB).
To skip Docker, build and run the node directly (what `scripts/demo.sh` targets):

```bash
cargo build --release -p pq-node
./target/release/pq-node --dev --consensus manual-seal-1000 --tmp
# then: ./scripts/demo.sh   (auto-detects the node and runs pq-cli)
```

## Exposing it publicly (DON'T, unless you mean it)

This is a **dev** chain seeded with the well-known `Alice..` keys and
`--rpc-external` in the container. Anyone who can reach the RPC port can drive it.
To expose it on a server you would:

1. Put it behind a TLS-terminating reverse proxy (nginx/caddy) — never expose the
   raw `9944` to the internet.
2. Restrict `--rpc-methods=safe` and a strict `--rpc-cors`.
3. Firewall the port to known clients; add rate limiting.
4. Use a fresh genesis WITHOUT the well-known dev keys.

We deliberately do **not** deploy this anywhere. Hosting is the operator's call.
