#!/usr/bin/env bash
# Shared Markdown file discovery for the bash documentation checks.
# Mirrors scripts/powershell/markdown-files.ps1 (spec 0672).
repository_markdown_files() {
    local root="${1:?root directory required}"
    find "$root" \
        \( -path "$root/target" -o -path "$root/.git" -o -path "$root/node_modules" -o -path "$root/dist" -o -path "$root/.cargo" -o -path "$root/.code-review-graph" -o -path "$root/.serena" \) -prune -o \
        -type f -name '*.md' -print | LC_ALL=C sort
}
