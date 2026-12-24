#!/usr/bin/env bash
set -euo pipefail

export PATH="/home/antigravity/.local/bin:/opt/cargo/bin:$PATH"

echo "=== [1/4] Checking Architecture & x86-64-v3 (AVX2) CPU Flags ==="
ARCH=$(uname -m)
if [[ "$ARCH" != "x86_64" ]]; then
    echo "[FAIL] Rattle requires x86_64 Linux, detected: $ARCH"
    exit 1
fi

REQUIRED_FLAGS=("avx2" "bmi1" "bmi2" "fma")
CPU_FLAGS=$(grep -m1 "^flags" /proc/cpuinfo || true)
for flag in "${REQUIRED_FLAGS[@]}"; do
    if echo "$CPU_FLAGS" | grep -qw "$flag"; then
        echo "  [PASS] CPU flag present: $flag"
    else
        echo "  [WARN] CPU flag missing: $flag (x86-64-v3 SIMD proofs/benchmarks may degrade)"
    fi
done

echo "=== [2/4] Checking Memory & Disk Budget ==="
MEM_KB=$(awk '/MemTotal/ {print $2}' /proc/meminfo)
MEM_GB=$(( MEM_KB / 1024 / 1024 ))
echo "  [INFO] Detected RAM: ${MEM_GB} GB (16 GB ok for AnTT+EDA+Rattle runs; >=32 GB required for full Rattle self-host bootstrap)"
if (( MEM_GB < 30 )); then
    echo "  [NOTE] Dual-track mode recommended: native AnTT from source + Rattle Bazel/MirFile compatibility + Rust x86 reference kernel."
fi

echo "=== [3/4] Checking Rust, AnTT & Open-Source FPGA/Formal Verification Binaries ==="
for tool in cargo rustc antt verilator yosys sby z3 nextpnr-ecp5 ecppack; do
    if command -v "$tool" >/dev/null 2>&1; then
        echo "  [PASS] Found $tool -> $(command -v "$tool")"
    else
        echo "  [MISS] $tool not installed yet (run bash env/bootstrap_env.sh)"
    fi
done

echo "=== [4/4] Environment Pre-Flight Check Complete ==="
