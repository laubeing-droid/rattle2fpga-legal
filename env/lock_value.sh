#!/usr/bin/env bash
# This helper reads inert lock-file values even when CI is checking a PR.
lock_value() {
    awk -v key="$2" '
        index($0, key "=") == 1 { value = substr($0, length(key) + 2); count++ }
        END {
            if (count != 1 || value !~ /^[A-Za-z0-9][A-Za-z0-9_.:/-]*$/) exit 1
            print value
        }
    ' "$1"
}
