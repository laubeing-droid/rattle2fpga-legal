#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.local/bin:/opt/cargo/bin:$PATH"

echo "=== Bootstrapping Rattle-Compatible AnTT + FPGA Formal Verification Workspace ==="
if [[ "$(id -u)" -eq 0 ]]; then
    SUDO=""
else
    SUDO="sudo"
fi

$SUDO apt-get update
$SUDO apt-get install -y --no-install-recommends \
    build-essential clang lld cmake git curl jq \
    verilator yosys z3 nextpnr-ecp5 fpga-trellis iverilog python3-pip

# Install SymbiYosys (sby) if missing
if ! command -v sby >/dev/null 2>&1; then
    mkdir -p "$HOME/.local/bin" "$HOME/vendor"
    if [ ! -d "$HOME/vendor/sby" ]; then
        git clone --depth=1 https://github.com/YosysHQ/sby.git "$HOME/vendor/sby"
    fi
    make -C "$HOME/vendor/sby" PREFIX="$HOME/.local" install
fi

if ! command -v cargo >/dev/null 2>&1; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    source "$HOME/.cargo/env"
fi

echo "=== Building & Testing mir2hdl Compiler ==="
(cd "$(dirname "$0")/../mir2hdl" && cargo test)

echo "=== Bootstrap Complete! ==="
