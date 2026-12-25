#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.local/bin:/opt/cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

echo "=== Bootstrapping Rattle-Compatible AnTT + FPGA Formal Verification Workspace ==="
if [[ "$EUID" -eq 0 ]]; then
    echo "Run this bootstrap as a regular user with sudo access for Ubuntu packages." >&2
    exit 1
fi

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
    build-essential clang lld cmake git curl jq \
    verilator yosys z3 nextpnr-ecp5 fpga-trellis iverilog python3-pip

# Install SymbiYosys (sby) if missing
if ! command -v sby >/dev/null 2>&1; then
    bash "$ROOT/env/install_pinned_tool.sh" "$ROOT/VENDOR_SNAPSHOT.lock" sby "$HOME/.local"
fi

if ! command -v cargo >/dev/null 2>&1; then
    bash "$ROOT/env/install_pinned_tool.sh" "$ROOT/VENDOR_SNAPSHOT.lock" rustup
    source "$HOME/.cargo/env"
fi

echo "=== Building & Testing mir2hdl Compiler ==="
(cd "$(dirname "$0")/../mir2hdl" && cargo test)

echo "=== Bootstrap Complete! ==="
