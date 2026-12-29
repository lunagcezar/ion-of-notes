#!/usr/bin/env bash
# Check that every Markdown table has a consistent number of columns.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
if [ "${1:-}" = "--root" ] || [ "${1:-}" = "-Root" ]; then root="$2"; fi
. "$(cd "$(dirname "$0")" && pwd)/markdown-files.sh"
issues=0
while IFS= read -r file; do
    in_table=0
    expected=0
    line_no=0
    while IFS= read -r line || [ -n "$line" ]; do
        line_no=$((line_no + 1))
        line="${line%$'\r'}"
        if [[ "$line" =~ ^[[:space:]]*\|.*\|[[:space:]]*$ ]]; then
            clean="${line//\\|/}"
            pipes="${clean//[^|]/}"
            count="${#pipes}"
            if [ "$in_table" -eq 0 ]; then
                in_table=1
                expected="$count"
            elif [ "$count" -ne "$expected" ]; then
                printf 'TABLE: %s:%s: %s pipes, expected %s\n' "${file#"$root"/}" "$line_no" "$count" "$expected"
                issues=$((issues + 1))
            fi
        else
            in_table=0
        fi
    done < "$file"
done < <(repository_markdown_files "$root")
if [ "$issues" -eq 0 ]; then
    echo "All Markdown tables have consistent column counts."
    exit 0
fi
echo "Table issues: $issues"
exit 1
