#!/usr/bin/env bash
# EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
#
# pq-polkadot demo. Walks the full v0.2 flow:
#   fund → attach SLH-DSA → set_mode(PqOnly) → classic transfer REJECTED →
#   PQ-signed general-tx transfer ACCEPTED → pure-PQ account.
#
# Modes:
#   * live (default if a node answers on $PQ_RPC, or PQ_DEMO_LIVE=1): submits the
#     steps as REAL extrinsics to a running `pq-node` via `pq-cli`.
#       Terminal 1:  cargo run --release -p pq-node -- --dev --consensus manual-seal-1000 --tmp
#       Terminal 2:  ./scripts/demo.sh
#   * node-free (fallback): drives the REAL `PqAuthorize` extension pipeline in a
#     runtime harness and narrates each step. No node needed.
set -euo pipefail
cd "$(dirname "$0")/.."

PQ_RPC="${PQ_RPC:-http://127.0.0.1:9944}"

node_up() {
  curl -fsS -H 'Content-Type: application/json' \
    -d '{"jsonrpc":"2.0","id":1,"method":"system_name","params":[]}' \
    "$PQ_RPC" >/dev/null 2>&1
}

if [[ "${PQ_DEMO_LIVE:-0}" == "1" ]] || node_up; then
  echo "Live node detected at $PQ_RPC — running the on-chain demo via pq-cli."
  echo
  exec cargo run --release -q -p pq-cli -- demo --url "$PQ_RPC"
fi

echo "No live node at $PQ_RPC — running the node-free demo (real PqAuthorize pipeline)."
echo "(To run the live version: start pq-node then re-run, or set PQ_DEMO_LIVE=1.)"
echo
exec cargo test -q -p pallet-pq-guard demo_end_to_end -- --nocapture
