# EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
#
# Builds a self-contained dev-chain image: the thin `pq-node` (manual-seal)
# running `pq-runtime`, with JSON-RPC on 9944. `polkadot-omni-node` is
# parachain-shaped and cannot load this solochain runtime (DECISIONS D10), so we
# ship our own minimal node.
#
# NOTE: the node pulls the full node-side SDK; the first build is large
# (tens of minutes, several GB). On an 8 GB machine build with `-j2`/`-j1`.

# ---- Stage 1: build the node (embeds the runtime wasm) ----
FROM docker.io/paritytech/ci-unified:latest AS builder
ENV CARGO_BUILD_JOBS=2
WORKDIR /src
COPY . .
RUN rustup target add wasm32v1-none || true
RUN cargo build --release -p pq-node

# ---- Stage 2: slim runtime image ----
FROM docker.io/library/debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libgcc-s1 \
 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/pq-node /usr/local/bin/

EXPOSE 9944
# Dev chain, manual seal (1 block/sec), well-known dev keys. --rpc-external makes
# the RPC reachable from outside the container — a DEV chain; do NOT expose it to
# the public internet as-is (see docker/README.md).
ENTRYPOINT ["pq-node", "--dev", "--consensus", "manual-seal-1000", "--tmp", \
            "--rpc-external", "--rpc-cors", "all", "--rpc-port", "9944"]
