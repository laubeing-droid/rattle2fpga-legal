#!/usr/bin/env bash
# Step 093 & Step 095: Regulatory Hot-Update Closed-Loop & Reproducible Build Audit
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT

echo "=== [1/2] Step 095: Deterministic Reproducible Build Verification ==="
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- --stages 2 --out-dir "$scratch/repro_a" >/dev/null
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- --stages 2 --out-dir "$scratch/repro_b" >/dev/null
HASH_A=$(sha256sum "$scratch/repro_a/legal_engine_core.sv" "$scratch/repro_a/verified_legal_engine.mir.json" | awk '{print $1}')
HASH_B=$(sha256sum "$scratch/repro_b/legal_engine_core.sv" "$scratch/repro_b/verified_legal_engine.mir.json" | awk '{print $1}')
if [[ "$HASH_A" != "$HASH_B" ]]; then
    echo "[FAIL] Non-deterministic build output detected!"
    exit 1
fi
echo "  [PASS] Byte-for-byte reproducible RTL & MIR snapshot verified:"
sha256sum "$scratch/repro_a/legal_engine_core.sv" "$scratch/repro_a/verified_legal_engine.mir.json"

echo "=== [2/2] Step 093: Simulated Statutory Amendment Hot-Update (Threshold 10M -> 25M, Grace 30d -> 45d) ==="
if cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- \
    --stages 2 --threshold 25000000 --grace 45 --out-dir "$scratch/rejected"; then
    echo "[FAIL] Policy override accepted without --experimental-policy"
    exit 1
fi
test ! -e "$scratch/rejected"
cargo run --release --manifest-path mir2hdl/Cargo.toml --quiet -- \
    --stages 2 --experimental-policy --threshold 25000000 --grace 45 --out-dir "$scratch/amend"
python3 - "$scratch" <<'PY'
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
for directory, policy, revision, threshold, grace in [
    ("repro_a", "spec-v1.0-frozen", 1, 10_000_000, 30),
    ("amend", "experimental-unapproved", 0, 25_000_000, 45),
]:
    outputs = root / directory
    mir = json.loads((outputs / "verified_legal_engine.mir.json").read_text())
    registers = json.loads((outputs / "register_field_map.json").read_text())
    rtl = (outputs / "legal_engine_core_axi_wrapper.sv").read_text()
    assert mir["spec_version_tag"] == registers["spec_version_tag"] == policy
    assert mir["threshold_high_amount"] == threshold
    assert mir["max_grace_days"] == grace
    assert f"3'd0: s_axil_rdata <= 32'd{revision};" in rtl
    assert f"3'd2: s_axil_rdata <= 32'd{threshold};" in rtl
    assert f"3'd4: s_axil_rdata <= 32'd{grace};" in rtl
PY
verilator --lint-only -Wall "$scratch/amend/legal_engine_core.sv" "$scratch/amend/legal_engine_core_axi_wrapper.sv" --top-module legal_engine_core_axi_wrapper
yosys -q -p "read_verilog -sv \"$scratch/amend/legal_engine_core.sv\"; prep -top legal_engine_core; check -assert"
echo "  [PASS] Amended statutory RTL regenerated, linted (-Wall 0 warnings), and Yosys zero-latch checked!"
