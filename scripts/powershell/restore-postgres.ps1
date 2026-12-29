#!/usr/bin/env pwsh
# Verified restore of a PostgreSQL multi-node backup bundle (spec 612,
# PowerShell counterpart of scripts/bash/restore-postgres.sh).
param([string]$Bundle = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (-not $Bundle -or -not (Test-Path -LiteralPath $Bundle -PathType Container)) {
    [Console]::Error.WriteLine('restore-postgres: bundle directory is required')
    exit 2
}
$dbUrl = $env:ION_OF_NOTES_POSTGRES_URL
if (-not $dbUrl) {
    [Console]::Error.WriteLine('restore-postgres: ION_OF_NOTES_POSTGRES_URL is required')
    exit 2
}
$safeUrl = $dbUrl
$match = [regex]::Match($dbUrl, '^(postgres(ql)?://[^:/@]+):([^@]+)@(.*)$')
if ($match.Success) {
    $env:PGPASSWORD = $match.Groups[3].Value
    $safeUrl = "$($match.Groups[1].Value)@$($match.Groups[4].Value)"
}
$pgRestore = if ($env:ION_OF_NOTES_PG_RESTORE_BIN) { $env:ION_OF_NOTES_PG_RESTORE_BIN } else { 'pg_restore' }
foreach ($tool in @($pgRestore, 'tar')) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        [Console]::Error.WriteLine("restore-postgres: required command not found: $tool")
        exit 2
    }
}
$committed = Join-Path $Bundle 'COMMITTED'
if (-not (Test-Path -LiteralPath $committed) -or ((Get-Content -Raw -LiteralPath $committed).Trim() -ne 'COMMITTED')) {
    [Console]::Error.WriteLine('restore-postgres: bundle is incomplete (missing COMMITTED)')
    exit 1
}
$manifestPath = Join-Path $Bundle 'manifest.json'
if (-not (Test-Path -LiteralPath $manifestPath)) {
    [Console]::Error.WriteLine('restore-postgres: bundle is missing manifest.json')
    exit 1
}
$manifest = Get-Content -Raw -LiteralPath $manifestPath | ConvertFrom-Json
if ([int]$manifest.format_version -ne 1) {
    [Console]::Error.WriteLine("restore-postgres: unsupported manifest format: $($manifest.format_version)")
    exit 1
}
$dbName = [string]$manifest.database
$dbSha = [string]$manifest.database_sha256
if (-not $dbName -or -not (Test-Path -LiteralPath (Join-Path $Bundle $dbName))) {
    [Console]::Error.WriteLine('restore-postgres: database dump is missing')
    exit 1
}
if (-not $dbSha -or ((Get-FileHash -Algorithm SHA256 (Join-Path $Bundle $dbName)).Hash.ToLowerInvariant() -ne $dbSha)) {
    [Console]::Error.WriteLine('restore-postgres: database dump integrity check failed')
    exit 1
}
$contentName = [string]$manifest.content
$contentSha = [string]$manifest.content_sha256
$contentIncluded = [bool]$manifest.shared_content_included
$contentDest = if ($env:ION_OF_NOTES_SHARED_CONTENT_DIR) { $env:ION_OF_NOTES_SHARED_CONTENT_DIR.TrimEnd('/', '\') } else { '' }
$staged = ''
$marker = ''
$lock = $null
$lockPath = ''
function Remove-StagedContent {
    if ($script:staged -and (Test-Path -LiteralPath $script:staged)) {
        Remove-Item -LiteralPath $script:staged -Recurse -Force -ErrorAction SilentlyContinue
        $script:staged = ''
    }
}
if ($contentIncluded) {
    if (-not $contentName -or -not (Test-Path -LiteralPath (Join-Path $Bundle $contentName))) {
        [Console]::Error.WriteLine('restore-postgres: content archive is missing')
        exit 1
    }
    if (-not $contentSha -or ((Get-FileHash -Algorithm SHA256 (Join-Path $Bundle $contentName)).Hash.ToLowerInvariant() -ne $contentSha)) {
        [Console]::Error.WriteLine('restore-postgres: content archive integrity check failed')
        exit 1
    }
    & tar -tzf (Join-Path $Bundle $contentName) > $null
    if ($LASTEXITCODE -ne 0) { [Console]::Error.WriteLine('restore-postgres: content archive is corrupt'); exit 1 }
    if (-not $contentDest) {
        [Console]::Error.WriteLine('restore-postgres: ION_OF_NOTES_SHARED_CONTENT_DIR is required for this bundle')
        exit 2
    }
    $parentDir = Split-Path -Parent $contentDest
    New-Item -ItemType Directory -Force -Path $parentDir | Out-Null
    $marker = "$contentDest.restore-pending"
    $lockPath = "$contentDest.restore-lock"
    try {
        $lock = [System.IO.File]::Open($lockPath, [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
    } catch {
        exit 75
    }
    $fingerprint = (Get-FileHash -Algorithm SHA256 $manifestPath).Hash.ToLowerInvariant()
    if (Test-Path -LiteralPath $marker) {
        if ((Get-Content -Raw -LiteralPath $marker).Trim() -ne $fingerprint) {
            [Console]::Error.WriteLine('restore-postgres: pending restore belongs to another bundle')
            exit 1
        }
    } elseif (Test-Path -LiteralPath $contentDest) {
        $existing = @(Get-ChildItem -Force -LiteralPath $contentDest)
        if ($existing.Count -gt 0) {
            [Console]::Error.WriteLine('restore-postgres: shared content destination must be fresh or empty')
            exit 1
        }
    }
    $staged = Join-Path $parentDir ('.postgres-content.' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Force -Path $staged | Out-Null
    try {
        & tar -xzf (Join-Path $Bundle $contentName) -C $staged
        if ($LASTEXITCODE -ne 0) { throw 'content extraction failed' }
        if (-not (Test-Path -LiteralPath $marker)) {
            Set-Content -LiteralPath $marker -Value $fingerprint -NoNewline -Encoding utf8
        }
        if (Test-Path -LiteralPath $contentDest) {
            $existing = @(Get-ChildItem -Force -LiteralPath $contentDest)
            if ($existing.Count -gt 0) {
                $script:staged = $staged
                $staged = ''
                & diff -qr $script:staged $contentDest
                if ($LASTEXITCODE -ne 0) { throw 'content destination differs from staged restore' }
            } else {
                Remove-Item -LiteralPath $contentDest -Force
                Move-Item -LiteralPath $script:staged -Destination $contentDest
                $script:staged = ''
            }
        } else {
            Move-Item -LiteralPath $staged -Destination $contentDest
            $staged = ''
        }
    } catch {
        [Console]::Error.WriteLine("restore-postgres: $_")
        Remove-StagedContent
        if ($lock) { $lock.Dispose() }
        exit 1
    }
}
$restoreCode = 0
& $pgRestore --exit-on-error --single-transaction --no-owner --no-privileges "--dbname=$safeUrl" (Join-Path $Bundle $dbName)
$restoreCode = $LASTEXITCODE
if ($restoreCode -eq 0 -and $contentIncluded) {
    if (Test-Path -LiteralPath $marker) { Remove-Item -LiteralPath $marker -Force }
}
Remove-StagedContent
if ($lock) { $lock.Dispose() }
if ($restoreCode -ne 0) {
    [Console]::Error.WriteLine("restore-postgres: pg_restore failed with exit code $restoreCode")
    exit $restoreCode
}
Write-Host "postgres backup restored: $Bundle"
