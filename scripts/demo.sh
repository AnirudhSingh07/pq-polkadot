#!/usr/bin/env bash
# EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
#
# pq-polkadot demo. Walks the full v0.2 flow:
#   fund → attach SLH-DSA → set_mode(PqOnly) → classic transfer REJECTED →
#   PQ-signed general-tx transfer ACCEPTED → pure-PQ account → Hybrid needs both.
#
# Two modes:
#   * node-free (default): drives the REAL `PqAuthorize` extension pipeline in a
#     runtime harness and narrates each step. No node needed; runs anywhere the
#     workspace builds.
#   * live (PQ_DEMO_LIVE=1): once a thin manual-seal node exists (see DECISIONS
#     D10), submits the same steps as real extrinsics to a node on $PQ_RPC.
#     Not wired yet — see docker/README.md and DECISIONS.md.
set -euo pipefail
cd "$(dirname "$0")/.."

PQ_RPC="${PQ_RPC:-http://127.0.0.1:9944}"

if [[ "${PQ_DEMO_LIVE:-0}" == "1" ]]; then
  echo "Live mode requested (PQ_RPC=$PQ_RPC)."
  echo "A live dev chain needs a thin manual-seal node or a parachainified runtime;"
  echo "polkadot-omni-node cannot load this minimal solochain runtime (DECISIONS D10)."
  echo "Falling back to the node-free demo below."
fi

echo "Running the node-free demo (real PqAuthorize pipeline)…"
echo
# -q keeps cargo quiet; --nocapture lets the narrated steps through.
cargo test -q -p pallet-pq-guard demo_end_to_end -- --nocapture
