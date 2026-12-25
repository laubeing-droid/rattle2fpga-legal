#!/usr/bin/env bash
# Runs real machine-checked AnTT proof verification (--no-cache) on specs_antt/src
set -euo pipefail

export PATH="$HOME/.local/bin:/opt/cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ANTT_LIB_SRC="${ANTT_LIB_SRC:-$HOME/vendor/rattle/antt/lib}"

if ! command -v antt >/dev/null 2>&1; then
    echo "[FAIL] antt binary not found on PATH. Build from vendor/rattle/antt first."
    exit 1
fi

if [ ! -d "$ANTT_LIB_SRC" ]; then
    echo "[FAIL] Upstream AnTT std/native library not found at: $ANTT_LIB_SRC"
    exit 1
fi

if [ ! -f "$ANTT_LIB_SRC/src/Bool.antt" ]; then
    echo "[FAIL] Broken AnTT stdlib symlinks under $ANTT_LIB_SRC (ensure sibling antt/third_party is present)."
    exit 1
fi

ln -sfn "$ANTT_LIB_SRC" "$ROOT/specs_antt/.antt_lib"

echo "=== Running AnTT Machine-Checked Verification (--no-cache) ==="
(cd "$ROOT/specs_antt" && antt check --no-cache src)
echo "=== [PASS] All AnTT Specifications, Lowering Lemmas, and HDL FSM Theorems Verified! ==="
