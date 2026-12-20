# EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
#
# Builds a self-contained dev-chain image: the pq-runtime wasm + polkadot-omni-node
# + chain-spec-builder, running a manual-seal dev chain with RPC on 9944.
#
# NOTE: this image compiles polkadot-omni-node from crates.io and builds the
# runtime wasm; the first build is large (tens of minutes, several GB). It was NOT
# built in the author's constrained dev environment — see WORKLOG — but the exact
# same commands are what produce the local binaries used by scripts/demo.sh.

# ---- Stage 1: build the runtime wasm + install the node tooling ----
FROM docker.io/paritytech/ci-unified:latest AS builder

# protoc (litep2p) and clang (rocksdb bindgen) are already in ci-unified.
ENV CARGO_BUILD_JOBS=2
WORKDIR /src
COPY . .

# Runtime wasm (plain, NOT runtime-benchmarks — a node must not require the
# ext_benchmarking_* host functions).
RUN rustup target add wasm32v1-none || true
RUN cargo build --release -p pq-runtime

# Node tooling.
RUN cargo install --locked polkadot-omni-node
RUN cargo install --locked staging-chain-spec-builder

# Dev chain spec from the freshly built wasm.
RUN chain-spec-builder create \
      --relay-chain "dev" \
      --runtime target/release/wbuild/pq-runtime/pq_runtime.compact.compressed.wasm \
      named-preset development \
 && mv chain_spec.json /chain_spec.json

# ---- Stage 2: slim runtime image ----
FROM docker.io/library/debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libgcc-s1 \
 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /usr/local/cargo/bin/polkadot-omni-node /usr/local/bin/
COPY --from=builder /chain_spec.json /chain_spec.json

EXPOSE 9944
# --rpc-external + --rpc-cors all make the RPC reachable from outside the
# container. This is a DEV chain with well-known keys: do NOT expose it to the
# public internet as-is (see docker/README.md).
ENTRYPOINT ["polkadot-omni-node", "--chain", "/chain_spec.json", "--dev", \
            "--dev-block-time", "1000", "--tmp", \
            "--rpc-external", "--rpc-cors", "all", "--rpc-port", "9944"]
