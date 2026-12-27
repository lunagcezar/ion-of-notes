#!/bin/sh
# PowerShell-free quality gate (spec-128).
#
# This wrapper runs the same cargo commands as scripts/quality.ps1. The
# documentation checks are part of `tests/docs.rs`, so no PowerShell is
# required.

set -eu

cargo fmt --check

# Committed-range whitespace and conflict-marker check (spec 549). Include the
# working tree so uncommitted edits are checked too.
whitespace_base="${ION_OF_NOTES_WHITESPACE_BASE:-}"
if [ -z "$whitespace_base" ]; then
    for candidate in origin/main origin/master upstream/main; do
        if git rev-parse --verify --quiet "$candidate" >/dev/null 2>&1; then
            whitespace_base=$(git merge-base HEAD "$candidate" 2>/dev/null || true)
            [ -n "$whitespace_base" ] && break
        fi
    done
fi
if [ -z "$whitespace_base" ] && git rev-parse --verify --quiet "HEAD^" >/dev/null 2>&1; then
    whitespace_base="HEAD^"
fi
if [ -n "$whitespace_base" ]; then
    git diff --check "$whitespace_base"
else
    git diff --check
    git diff --cached --check
fi

cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --no-default-features -- -D warnings
cargo test --all-targets --no-default-features
cargo test --features desktop --test ui --test fidelity --test ui_crdt --test screenshot
cargo test --all-targets
