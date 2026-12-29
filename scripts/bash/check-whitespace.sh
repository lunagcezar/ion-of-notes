#!/usr/bin/env bash
# Check trailing whitespace and leftover conflict markers in changes since a
# committed base (spec 549, parity with scripts/powershell/check-whitespace.ps1).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
if [ "${1:-}" = "--root" ] || [ "${1:-}" = "-Root" ]; then root="$2"; shift 2; fi
base="${1:-${ION_OF_NOTES_WHITESPACE_BASE:-}}"
cd "$root"
if ! command -v git >/dev/null 2>&1; then
    echo "git is not available; skipping whitespace check."
    exit 0
fi
if [ ! -d .git ] && ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    echo "not inside a git checkout; skipping whitespace check."
    exit 0
fi
resolved="$base"
if [ -z "$resolved" ]; then
    for candidate in origin/main origin/master upstream/main; do
        if git rev-parse --verify --quiet "$candidate" >/dev/null 2>&1; then
            resolved="$(git merge-base HEAD "$candidate" 2>/dev/null || true)"
            [ -n "$resolved" ] && break
        fi
    done
fi
if [ -z "$resolved" ] && git rev-parse --verify --quiet HEAD^ >/dev/null 2>&1; then
    resolved="HEAD^"
fi
if [ -z "$resolved" ]; then
    echo "No committed base range resolved; checking the working tree only."
    git diff --check
    git diff --cached --check
    echo "Whitespace check passed (working tree only)."
    exit 0
fi
echo "== git diff --check $resolved =="
git diff --check "$resolved"
echo "Whitespace check passed."
