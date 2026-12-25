#!/usr/bin/env bash
# Steps 081-083 & 089: Open-Source Lattice ECP5 Synthesis, P&R, Real STA, and Bitstream Packaging
set -euo pipefail

STAGES="${1:-2}"
TARGET_MHZ="${2:-100}"
DEVICE="${3:-85k}"
PACKAGE="${4:-CABGA381}"

[[ "$STAGES" =~ ^[1-3]$ && "$TARGET_MHZ" =~ ^[0-9]+([.][0-9]+)?$ &&
   "$DEVICE" =~ ^(25k|45k|85k)$ && "$PACKAGE" =~ ^[A-Z0-9]+$ ]] || exit 2
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$ROOT/fpga/build"
stage=$(mktemp -d "$ROOT/fpga/build/package.XXXXXX")
trap 'rm -rf -- "$stage"' EXIT
cd "$stage"

name="legal_engine_core_k$STAGES"
cp "$ROOT/fpga/ecp5_constraints.lpf" design.lpf

echo "=== [1/4] Generate the policy and verify the exact release RTL ==="
cargo run --locked --release --manifest-path "$ROOT/mir2hdl/Cargo.toml" --quiet -- \
    --stages "$STAGES" --out-dir rtl
python3 "$ROOT/tools/check_release_binding.py" --generated rtl --output "$name.binding.json" \
    2>&1 | tee antt.log

# These checks consume the same private RTL paths as synthesis below.
# Keep the digest and logs inside the signed build bundle.
sha256sum rtl/*.sv rtl/*.sby rtl/*.json > verified-rtl.sha256
(cd rtl && sby -f miter_equiv.sby bmc_miter) 2>&1 | tee pilot-formal.log
bash "$ROOT/tools/run_gate_lec.sh" "$stage/rtl" 2>&1 | tee pilot-lec.log
verilator --binary -j 2 -Wall --Mdir bist_obj rtl/legal_engine_core.sv \
    rtl/legal_engine_core_bist_top.sv "$ROOT/sim/tb_bist_check.sv" --top-module tb_bist_check > bist-build.log
bist_obj/Vtb_bist_check | tee bist.log
sha256sum --check --strict verified-rtl.sha256


echo "=== [2/4] Synthesize the BIST-gated ECP5 pilot ==="
yosys -p "
read_verilog -sv rtl/legal_engine_core.sv rtl/legal_engine_core_bist_top.sv
hierarchy -check -top legal_engine_core_bist_top
synth_ecp5 -noflatten -top legal_engine_core_bist_top -json $name.json
select -assert-count 1 t:legal_engine_core
check -assert
stat
" | tee yosys.log | tail -n 35

python3 - "$name.json" <<'PY_NETLIST'
import json
import sys

modules = json.load(open(sys.argv[1], encoding="utf-8"))["modules"]
top = modules["legal_engine_core_bist_top"]
assert int(top["attributes"]["top"], 2) == 1
ports = top["ports"]
status = [ports[name]["bits"] for name in ("bist_done", "bist_pass", "ext_in_ready")]
assert all(len(bits) == 1 and isinstance(bits[0], int) for bits in status)
assert len({bits[0] for bits in status}) == len(status)
PY_NETLIST

echo "=== [3/4] Place, route and verify the requested timing ==="
nextpnr-ecp5 \
    --"$DEVICE" --package "$PACKAGE" --speed 8 --freq "$TARGET_MHZ" \
    --json "$name.json" --textcfg "$name.config" --lpf design.lpf \
    --lpf-allow-unconstrained --seed 42 2>&1 | tee nextpnr.log | tail -n 35

echo "=== [4/4] Package routed image and build evidence ==="
ecppack --compress "$name.config" "$name.bit"
sha256sum "$name.bit" > "$name.bit.sha256"
printf 'target_mhz=%s\ndevice=%s\npackage=%s\nspeed=8\nseed=42\nstages=%s\n' \
    "$TARGET_MHZ" "$DEVICE" "$PACKAGE" "$STAGES" > build-recipe.txt
sha256sum "$(command -v antt)" "$(command -v yosys)" "$(command -v nextpnr-ecp5)" \
    "$(command -v ecppack)" "$(command -v sby)" "$(command -v verilator)" "$(rustup which rustc)" "$(rustup which cargo)" > builders.sha256
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    -cf "$name.build.tar" "$name.bit" "$name.bit.sha256" "$name.binding.json" \
    "$name.json" "$name.config" design.lpf build-recipe.txt builders.sha256 \
    verified-rtl.sha256 antt.log pilot-formal.log pilot-lec.log bist.log yosys.log nextpnr.log \
    rtl/*.sv rtl/*.sby rtl/*.json
mv -- "$name.bit" "$name.bit.sha256" "$name.binding.json" "$name.build.tar" \
    "$name.json" "$name.config" "$ROOT/fpga/build/"
cat "$ROOT/fpga/build/$name.bit.sha256"
echo "=== [PASS] ECP5 timing and build evidence completed (K=$STAGES) ==="
