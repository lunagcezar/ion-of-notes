#!/usr/bin/env bash
# Run all Markdown checks.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
if [ "${1:-}" = "--root" ] || [ "${1:-}" = "-Root" ]; then root="$2"; fi
dir="$(cd "$(dirname "$0")" && pwd)"
failed=0
for script in check-links.sh check-mermaid.sh check-tables.sh; do
    echo "== $script =="
    if ! bash "$dir/$script" --root "$root"; then failed=1; fi
done
if [ "$failed" -ne 0 ]; then
    echo "Documentation checks failed."
    exit 1
fi
echo "All documentation checks passed."
