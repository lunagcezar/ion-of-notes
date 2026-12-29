#!/usr/bin/env bash
# Check Mermaid fences are closed and start with a recognized diagram type.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
if [ "${1:-}" = "--root" ] || [ "${1:-}" = "-Root" ]; then root="$2"; fi
. "$(cd "$(dirname "$0")" && pwd)/markdown-files.sh"
allowed='^(flowchart|graph|sequenceDiagram|classDiagram|erDiagram|stateDiagram|gantt|pie|journey|gitGraph|mindmap|timeline|quadrantChart|requirementDiagram|C4Context)'
open_fence='^[[:space:]]*```mermaid[[:space:]]*$'
close_fence='^[[:space:]]*```[[:space:]]*$'
issues=0
while IFS= read -r file; do
    in_mermaid=0
    start=0
    first=""
    line_no=0
    while IFS= read -r line || [ -n "$line" ]; do
        line_no=$((line_no + 1))
        line="${line%$'\r'}"
        if [[ "$line" =~ $open_fence ]]; then
            in_mermaid=1
            start=$line_no
            first=""
            continue
        fi
        if [ "$in_mermaid" -eq 1 ] && [[ "$line" =~ $close_fence ]]; then
            if ! [[ "$first" =~ $allowed ]]; then
                printf "MERMAID: %s:%s: unrecognized Mermaid type '%s'\n" "${file#"$root"/}" "$start" "$first"
                issues=$((issues + 1))
            fi
            in_mermaid=0
            continue
        fi
        if [ "$in_mermaid" -eq 1 ] && [ -z "$first" ]; then
            trimmed="${line#"${line%%[![:space:]]*}"}"
            if [ -n "$trimmed" ]; then first="$trimmed"; fi
        fi
    done < "$file"
    if [ "$in_mermaid" -eq 1 ]; then
        printf 'MERMAID: %s: unclosed Mermaid fence at line %s\n' "${file#"$root"/}" "$start"
        issues=$((issues + 1))
    fi
done < <(repository_markdown_files "$root")
if [ "$issues" -eq 0 ]; then
    echo "All Mermaid blocks are valid and closed."
    exit 0
fi
echo "Mermaid issues: $issues"
exit 1
