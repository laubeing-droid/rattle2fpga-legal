#!/usr/bin/env bash
# Step 084: Lattice ECP5 (LFE5U-85k) 4-Core Parallel Array Synthesis, P&R & STA
set -euo pipefail

STAGES="${1:-2}"
TARGET_MHZ="${2:-100}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
mkdir -p fpga/build rtl_out

cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- --stages "$STAGES" --out-dir rtl_out

echo "=== [1/2] Yosys Synthesis for 4-Core Round-Robin Array (LFE5U-85k, K=${STAGES}) ==="
yosys -p "
read_verilog -sv rtl_out/legal_engine_core.sv rtl_out/legal_engine_core_array.sv
synth_ecp5 -top legal_engine_core_rr_array -json fpga/build/legal_engine_rr4_k${STAGES}.json
stat
" | tee "fpga/build/yosys_ecp5_rr4_k${STAGES}.log" | tail -n 30

echo "=== [2/2] nextpnr-ecp5 Place & Route + STA for 4-Core Array (Target: ${TARGET_MHZ} MHz) ==="
nextpnr-ecp5 \
    --85k \
    --package CABGA381 \
    --speed 8 \
    --freq "${TARGET_MHZ}" \
    --json "fpga/build/legal_engine_rr4_k${STAGES}.json" \
    --textcfg "fpga/build/legal_engine_rr4_k${STAGES}.config" \
    --lpf fpga/ecp5_constraints.lpf \
    --lpf-allow-unconstrained \
    --seed 42 \
    2>&1 | tee "fpga/build/nextpnr_ecp5_rr4_k${STAGES}.log" | tail -n 30

ecppack --compress "fpga/build/legal_engine_rr4_k${STAGES}.config" "fpga/build/legal_engine_rr4_k${STAGES}.bit"
sha256sum "fpga/build/legal_engine_rr4_k${STAGES}.bit"
echo "=== [PASS] 4-Core Array ECP5 P&R, STA & Bitstream Packaging Complete ==="
