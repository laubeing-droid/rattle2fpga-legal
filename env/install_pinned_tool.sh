#!/usr/bin/env bash
set -euo pipefail

source "$(dirname "$0")/lock_value.sh"
lock="$1"
install_dir="$(mktemp -d)"
trap 'rm -rf -- "$install_dir"' EXIT

case "$2" in
    sby)
        SBY_REPO=$(lock_value "$lock" SBY_REPO)
        SBY_COMMIT_SHA=$(lock_value "$lock" SBY_COMMIT_SHA)
        git init -q "$install_dir"
        git -C "$install_dir" fetch --depth=1 "$SBY_REPO" "$SBY_COMMIT_SHA"
        git -C "$install_dir" checkout --detach FETCH_HEAD
        make -C "$install_dir" PREFIX="$3" install
        ;;
    rustup)
        RUSTUP_VERSION=$(lock_value "$lock" RUSTUP_VERSION)
        RUST_STABLE_TOOLCHAIN=$(lock_value "$lock" RUST_STABLE_TOOLCHAIN)
        arch="$(uname -m)"
        case "$arch" in
            x86_64) checksum=$(lock_value "$lock" RUSTUP_X86_64_SHA256) ;;
            aarch64) checksum=$(lock_value "$lock" RUSTUP_AARCH64_SHA256) ;;
            *) echo "Unsupported Rust installer architecture: $arch" >&2; exit 1 ;;
        esac
        cd "$install_dir"
        if [[ -f "${3:-}" ]]; then
            cp -- "$3" rustup-init
        else
            curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location \
                "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/$arch-unknown-linux-gnu/rustup-init" \
                --output rustup-init
        fi
        printf '%s  rustup-init\n' "$checksum" | sha256sum --check
        chmod +x rustup-init
        ./rustup-init -y --no-modify-path --profile minimal --default-toolchain "$RUST_STABLE_TOOLCHAIN"
        ;;
    *) echo "Usage: $0 LOCK {sby PREFIX|rustup [installer-file]}" >&2; exit 1 ;;
esac
