#!/usr/bin/env bash
set -euo pipefail
bundle="${1:?Usage: verify_release_bundle.sh BUILD_TAR APPROVED_MAIN_COMMIT}"
commit="${2:?Supply the independently approved main commit}"
[[ "$commit" =~ ^[a-f0-9]{40}$ ]] || exit 2
repo=laubeing-droid/rattle2fpga-legal
gh attestation verify "$bundle" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/ci.yml" \
    --source-ref refs/heads/main --source-digest "$commit" --deny-self-hosted-runners
