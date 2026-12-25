#!/usr/bin/env bash
set -euo pipefail
bundle="${1:?Usage: verify_release_bundle.sh BUILD_TAR APPROVED_MAIN_COMMIT}"
commit="${2:?Supply the independently approved main commit}"
if [[ ! "$commit" =~ ^[a-f0-9]{40}$ || "${bundle##*/}" == -* || ! -f "$bundle" ]]; then
    echo "Supply an existing build file and a full approved commit" >&2
    exit 2
fi
bundle=$(realpath -e -- "$bundle")
repo=laubeing-droid/rattle2fpga-legal
gh attestation verify --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/release-provenance.yml" \
    --source-ref refs/heads/main --source-digest "$commit" --deny-self-hosted-runners -- "$bundle"
