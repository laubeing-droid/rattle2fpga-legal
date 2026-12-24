#!/usr/bin/env bash
# Steps 081-083 & 089: Open-Source Lattice ECP5 Synthesis, P&R, Real STA, and Bitstream Packaging
set -euo pipefail

STAGES="${1:-2}"
TARGET_MHZ="${2:-100}"
DEVICE="${3:-85k}"
PACKAGE="${4:-CABGA381}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
mkdir -p fpga/build rtl_out

echo "=== [1/4] Generating RTL via mir2hdl (K=${STAGES} stages) ==="
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- --stages "$STAGES" --out-dir rtl_out

echo "=== [2/4] Yosys Synthesis for Lattice ECP5 (LFE5U-${DEVICE}) ==="
yosys -p "
read_verilog -sv rtl_out/legal_engine_core.sv rtl_out/legal_engine_core_bist_top.sv
synth_ecp5 -top legal_engine_core -json fpga/build/legal_engine_core_k${STAGES}.json
stat
" | tee "fpga/build/yosys_ecp5_k${STAGES}.log" | tail -n 35

echo "=== [3/4] nextpnr-ecp5 Place & Route + Static Timing Analysis (Target: ${TARGET_MHZ} MHz) ==="
nextpnr-ecp5 \
    --"${DEVICE}" \
    --package "${PACKAGE}" \
    --speed 8 \
    --freq "${TARGET_MHZ}" \
    --json "fpga/build/legal_engine_core_k${STAGES}.json" \
    --textcfg "fpga/build/legal_engine_core_k${STAGES}.config" \
    --lpf fpga/ecp5_constraints.lpf \
    --lpf-allow-unconstrained \
    --seed 42 \
    2>&1 | tee "fpga/build/nextpnr_ecp5_k${STAGES}.log" | tail -n 35

echo "=== [4/4] Packaging Deterministic ECP5 Bitstream & SHA256 Fingerprint ==="
ecppack --compress "fpga/build/legal_engine_core_k${STAGES}.config" "fpga/build/legal_engine_core_k${STAGES}.bit"
sha256sum "fpga/build/legal_engine_core_k${STAGES}.bit" | tee "fpga/build/legal_engine_core_k${STAGES}.bit.sha256"
echo "=== [PASS] Lattice ECP5 P&R, STA & Bitstream Packaging Complete (K=${STAGES}) ==="
