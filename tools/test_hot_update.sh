#!/usr/bin/env bash
# Step 093 & Step 095: Regulatory Hot-Update Closed-Loop & Reproducible Build Audit
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "=== [1/2] Step 095: Deterministic Reproducible Build Verification ==="
rm -rf /tmp/r2f_repro_a /tmp/r2f_repro_b
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- --stages 2 --out-dir /tmp/r2f_repro_a >/dev/null
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- --stages 2 --out-dir /tmp/r2f_repro_b >/dev/null
HASH_A=$(sha256sum /tmp/r2f_repro_a/legal_engine_core.sv /tmp/r2f_repro_a/verified_legal_engine.mir.json | awk '{print $1}')
HASH_B=$(sha256sum /tmp/r2f_repro_b/legal_engine_core.sv /tmp/r2f_repro_b/verified_legal_engine.mir.json | awk '{print $1}')
if [[ "$HASH_A" != "$HASH_B" ]]; then
    echo "[FAIL] Non-deterministic build output detected!"
    exit 1
fi
echo "  [PASS] Byte-for-byte reproducible RTL & MIR snapshot verified:"
sha256sum /tmp/r2f_repro_a/legal_engine_core.sv /tmp/r2f_repro_a/verified_legal_engine.mir.json

echo "=== [2/2] Step 093: Simulated Statutory Amendment Hot-Update (Threshold 10M -> 25M, Grace 30d -> 45d) ==="
rm -rf /tmp/r2f_amend
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- \
    --stages 2 --threshold 25000000 --grace 45 --out-dir /tmp/r2f_amend
verilator --lint-only -Wall /tmp/r2f_amend/legal_engine_core.sv /tmp/r2f_amend/legal_engine_core_axi_wrapper.sv --top-module legal_engine_core_axi_wrapper
yosys -q -p "read_verilog -sv /tmp/r2f_amend/legal_engine_core.sv; prep -top legal_engine_core; check -assert"
echo "  [PASS] Amended statutory RTL regenerated, linted (-Wall 0 warnings), and Yosys zero-latch checked!"
rm -rf /tmp/r2f_repro_a /tmp/r2f_repro_b /tmp/r2f_amend
