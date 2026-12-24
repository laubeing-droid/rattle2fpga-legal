#!/usr/bin/env bash
set -euo pipefail

SHARDS="${1:-4}"
VECTORS_PER_SHARD="${2:-250000}"
STAGES="${3:-2}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

mkdir -p sim/build rtl_out

echo "=== [1/4] Building x86-64 Golden Reference Binary & mir2hdl (K=${STAGES}) ==="
cargo build --release --manifest-path crates/legal_ref_x86/Cargo.toml --quiet
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- --stages "$STAGES" --out-dir rtl_out

echo "=== [2/4] Benchmarking x86-64 Reference Kernel (10M frames) ==="
crates/legal_ref_x86/target/release/legal_ref_x86 --bench 10000000

echo "=== [3/4] Compiling Verilator C++ Parity + Coverage Simulator (-O3) ==="
verilator --cc --exe --build -j "$(nproc)" -Wall --coverage \
    --Mdir "$ROOT/sim/build/obj_dir" \
    -CFLAGS "-O3 -std=c++17" \
    "$ROOT/rtl_out/legal_engine_core.sv" "$ROOT/sim/sim_parity_main.cpp" \
    --top-module legal_engine_core -o sim_parity

echo "=== [4/4] Launching ${SHARDS}-Way Parallel Parity Simulation (${VECTORS_PER_SHARD} vectors/shard + corners) ==="
PIDS=()
for shard in $(seq 1 "$SHARDS"); do
    SEED=$((10000 + shard))
    VEC_FILE="sim/build/vectors_shard_${shard}.hex"
    EXTRA=""
    if [[ "$shard" -eq 1 ]]; then
        EXTRA="--with-corners"
    fi
    (
        crates/legal_ref_x86/target/release/legal_ref_x86 \
            --gen-vectors "$VECTORS_PER_SHARD" "$SEED" "$VEC_FILE" $EXTRA >/dev/null
        sim/build/obj_dir/sim_parity --vectors "$VEC_FILE" --seed "$SEED" --latency "$STAGES"
    ) &
    PIDS+=($!)
done

FAIL=0
for pid in "${PIDS[@]}"; do
    if ! wait "$pid"; then
        FAIL=1
    fi
done

if [[ "$FAIL" -ne 0 ]]; then
    echo "[FAIL] One or more parity shards failed!"
    exit 1
fi

verilator_coverage --write sim/build/merged_coverage.dat sim/build/coverage_seed_*.dat
verilator_coverage --annotate sim/build/cov_annotated sim/build/merged_coverage.dat >/dev/null
echo "=== [PASS] All ${SHARDS} Shards Completed: 0 Mismatches (Total >= $((SHARDS * VECTORS_PER_SHARD)) Frames Verified) ==="
