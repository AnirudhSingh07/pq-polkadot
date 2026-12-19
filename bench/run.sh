#!/usr/bin/env bash
# EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
#
# One-command reproducer for the pq-polkadot verify benchmarks.
#   ./bench/run.sh
# Produces bench/results/*.json and regenerates the numbers in BENCHMARKS.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
RESULTS="bench/results"
mkdir -p "$RESULTS"

echo "==> machine spec"
UNAME="$(uname -a)"
if [[ "$(uname)" == "Darwin" ]]; then
  CPU="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo unknown)"
  CORES="$(sysctl -n hw.ncpu 2>/dev/null || echo '?')"
else
  CPU="$(grep -m1 'model name' /proc/cpuinfo 2>/dev/null | cut -d: -f2- | xargs || echo unknown)"
  CORES="$(nproc 2>/dev/null || echo '?')"
fi
RUSTC="$(rustc --version)"
echo "    $CPU ($CORES cores); $RUSTC"

echo "==> (1/4) regenerate canonical test vector"
cargo run -q -p pq-bench --bin gen-vector

echo "==> (2/4) build wasm-verify module (wasm32-unknown-unknown)"
cargo build -q --release \
  --manifest-path bench/wasm-verify/Cargo.toml \
  --target wasm32-unknown-unknown
WASM="bench/wasm-verify/target/wasm32-unknown-unknown/release/pq_wasm_verify.wasm"

echo "==> (3/4) native criterion bench (verify + sign)"
cargo bench -q -p pq-bench --bench verify 2>&1 | tee "$RESULTS/criterion-raw.txt"

# Extract the median estimate (middle value) of the "time: [lo med hi]" lines.
parse_us() { # $1 = label substring in raw output
  awk -v pat="$1" '
    $0 ~ pat {found=1; next}
    found && /time:/ {
      # line looks like: time:   [394.44 µs 399.20 µs 404.85 µs]
      gsub(/[][]/,"");
      # fields: time: lo unit med unit hi unit
      val=$4; unit=$5;
      if (unit ~ /ms/) val=val*1000;
      else if (unit ~ /ns/) val=val/1000;
      printf "%.3f", val; found=0
    }' "$RESULTS/criterion-raw.txt"
}
VERIFY_US="$(parse_us 'verify_slh_dsa_shake128s_native')"
SIGN_US="$(parse_us 'sign_slh_dsa_shake128s_native')"
echo "    native verify: ${VERIFY_US} us ; native sign: ${SIGN_US} us"

echo "==> (4/4) wasm verify via wasmtime"
WASM_JSON="$(cargo run -q --release -p pq-bench --features wasmtime-runner --bin wasm-runner -- "$WASM" 300)"
echo "    $WASM_JSON"
WASM_US="$(echo "$WASM_JSON" | sed -E 's/.*"wasm_verify_us": *([0-9.]+).*/\1/')"

cat > "$RESULTS/native.json" <<EOF
{
  "machine": "$CPU ($CORES cores)",
  "rustc": "$RUSTC",
  "verify_native_us": ${VERIFY_US:-null},
  "sign_native_us": ${SIGN_US:-null}
}
EOF
echo "$WASM_JSON" > "$RESULTS/wasm.json"

echo "==> wrote $RESULTS/native.json and $RESULTS/wasm.json"
echo "    Update BENCHMARKS.md table from these if the numbers changed."
