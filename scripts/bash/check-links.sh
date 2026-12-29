#!/usr/bin/env bash
# Check that every relative Markdown link resolves to an existing file.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
if [ "${1:-}" = "--root" ] || [ "${1:-}" = "-Root" ]; then root="$2"; fi
. "$(cd "$(dirname "$0")" && pwd)/markdown-files.sh"
missing=0
while IFS= read -r file; do
    dir="$(dirname "$file")"
    while IFS= read -r link; do
        case "$link" in http:*|https:*|mailto:*|\#*|'') continue ;; esac
        target="${link%%#*}"
        [ -z "$target" ] && continue
        if [ ! -e "$dir/$target" ]; then
            printf 'MISSING: %s -> %s\n' "${file#"$root"/}" "$link"
            missing=$((missing + 1))
        fi
    done < <(grep -oE '\]\([^)]+\)' "$file" | sed -E 's/^\]\((.*)\)$/\1/' | tr -d '\r')
done < <(repository_markdown_files "$root")
if [ "$missing" -eq 0 ]; then
    echo "All relative links resolve."
    exit 0
fi
echo "Broken relative links: $missing"
exit 1
