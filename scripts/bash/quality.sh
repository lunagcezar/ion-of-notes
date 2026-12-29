#!/usr/bin/env bash
# PowerShell-free quality gate (spec-128, scripts reorganized in spec 0672).
# This wrapper runs the same cargo commands as scripts/powershell/quality.ps1.
# Documentation checks run both in tests/docs.rs and through check-docs.sh.
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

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
bash scripts/bash/check-tests.sh --root "$root"
bash scripts/bash/check-docs.sh --root "$root"
