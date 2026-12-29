#!/usr/bin/env pwsh
# Verified PostgreSQL + optional shared-content bundle backup (spec 612,
# PowerShell counterpart of scripts/bash/backup-postgres.sh).
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$dbUrl = $env:ION_OF_NOTES_POSTGRES_URL
if (-not $dbUrl) {
    [Console]::Error.WriteLine('backup-postgres: ION_OF_NOTES_POSTGRES_URL is required')
    exit 2
}
$safeUrl = $dbUrl
$match = [regex]::Match($dbUrl, '^(postgres(ql)?://[^:/@]+):([^@]+)@(.*)$')
if ($match.Success) {
    $env:PGPASSWORD = $match.Groups[3].Value
    $safeUrl = "$($match.Groups[1].Value)@$($match.Groups[4].Value)"
}
$dest = if ($env:ION_OF_NOTES_POSTGRES_BACKUP_DIR) { $env:ION_OF_NOTES_POSTGRES_BACKUP_DIR } else { '/backups/postgres' }
$contentDir = if ($env:ION_OF_NOTES_SHARED_CONTENT_DIR) { $env:ION_OF_NOTES_SHARED_CONTENT_DIR } else { '' }
$pgDump = if ($env:ION_OF_NOTES_PG_DUMP_BIN) { $env:ION_OF_NOTES_PG_DUMP_BIN } else { 'pg_dump' }
$pgRestore = if ($env:ION_OF_NOTES_PG_RESTORE_BIN) { $env:ION_OF_NOTES_PG_RESTORE_BIN } else { 'pg_restore' }
$jobLock = if ($env:ION_OF_NOTES_POSTGRES_JOB_LOCK_FILE) { $env:ION_OF_NOTES_POSTGRES_JOB_LOCK_FILE } else { "$($dest.TrimEnd('/'))/.postgres-backup-job.lock" }
foreach ($tool in @($pgDump, $pgRestore, 'tar')) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        [Console]::Error.WriteLine("backup-postgres: required command not found: $tool")
        exit 2
    }
}
if ($contentDir -and -not (Test-Path -LiteralPath $contentDir -PathType Container)) {
    [Console]::Error.WriteLine('backup-postgres: ION_OF_NOTES_SHARED_CONTENT_DIR is not a directory')
    exit 2
}
New-Item -ItemType Directory -Force -Path $dest | Out-Null
if (-not $IsWindows) { try { & chmod 700 $dest } catch {} }
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $jobLock) | Out-Null
$lock = $null
try {
    $lock = [System.IO.File]::Open($jobLock, [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
} catch {
    [Console]::Error.WriteLine('backup-postgres: another PostgreSQL backup is already running')
    exit 75
}
$stage = Join-Path $dest ('.postgres-backup.' + [guid]::NewGuid().ToString('N').Substring(0, 8))
try {
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    & $pgDump --format=custom "--dbname=$safeUrl" "--file=$stage/database.dump"
    if ($LASTEXITCODE -ne 0) { throw "pg_dump failed with exit code $LASTEXITCODE" }
    & $pgRestore --list "$stage/database.dump" > $null
    if ($LASTEXITCODE -ne 0) { throw 'pg_restore --list validation failed' }
    $dbSha = (Get-FileHash -Algorithm SHA256 "$stage/database.dump").Hash.ToLowerInvariant()
    $contentName = ''
    $contentSha = ''
    $contentIncluded = $false
    if ($contentDir) {
        & tar -czf "$stage/content.tar.gz" -C $contentDir .
        if ($LASTEXITCODE -ne 0) { throw 'tar create failed' }
        & tar -tzf "$stage/content.tar.gz" > $null
        if ($LASTEXITCODE -ne 0) { throw 'tar verify failed' }
        $contentName = 'content.tar.gz'
        $contentSha = (Get-FileHash -Algorithm SHA256 "$stage/content.tar.gz").Hash.ToLowerInvariant()
        $contentIncluded = $true
    }
    $createdAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    $manifest = [ordered]@{
        format_version = 1
        created_at = $createdAt
        database = 'database.dump'
        database_sha256 = $dbSha
        content = $contentName
        content_sha256 = $contentSha
        shared_content_included = $contentIncluded
    } | ConvertTo-Json -Compress
    Set-Content -LiteralPath "$stage/manifest.json" -Value $manifest -NoNewline -Encoding utf8
    Set-Content -LiteralPath "$stage/COMMITTED" -Value 'COMMITTED' -NoNewline -Encoding utf8
    $stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss')
    $final = Join-Path $dest ("postgres-$stamp-$PID")
    Move-Item -LiteralPath $stage -Destination $final
    $stage = ''
    Write-Host "postgres backup written: $final"
} finally {
    if ($stage -and (Test-Path -LiteralPath $stage)) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }
    if ($lock) { $lock.Dispose() }
}
