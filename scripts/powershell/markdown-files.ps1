function Get-RepositoryMarkdownFile {
    param([string]$Directory)

    Get-ChildItem -LiteralPath $Directory -File -Filter '*.md'
    foreach ($child in Get-ChildItem -LiteralPath $Directory -Directory) {
        if ($child.Name -cin @('target', '.git', 'node_modules', '.cargo', 'dist') -or
            $child.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
            continue
        }
        Get-RepositoryMarkdownFile -Directory $child.FullName
    }
}
