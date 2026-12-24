#!/usr/bin/env bash
# Step 066: RTL vs Gate-Level Logical Equivalence Check (Yosys equiv_make / equiv_induct)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "=== Running Yosys RTL vs Synthesized Gate-Level LEC on legal_engine_core ==="
yosys -p "
read_verilog -sv rtl_out/legal_engine_core.sv
prep -top legal_engine_core
design -stash gold

read_verilog -sv rtl_out/legal_engine_core.sv
synth_ecp5 -top legal_engine_core -nobram
design -stash gate

design -copy-from gold -as gold legal_engine_core
design -copy-from gate -as gate legal_engine_core
equiv_make gold gate equiv
prep -top equiv
equiv_simple -seq 4
equiv_induct -seq 4
equiv_status -assert
" | tail -n 30

echo "=== [PASS] Gate-Level LEC (RTL == ECP5 LUT4 Gate Netlist) 100% Proved! ==="
