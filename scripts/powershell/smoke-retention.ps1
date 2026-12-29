#!/usr/bin/env pwsh
# Disposable local Restic retention dry-run rehearsal (parity with
# scripts/bash/smoke-retention.sh).
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$d = Join-Path ([System.IO.Path]::GetTempPath()) ('ion-retention-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $d | Out-Null
try {
    $env:RESTIC_REPOSITORY = "$d/repo"
    $env:RESTIC_PASSWORD_FILE = "$d/pass"
    $env:RESTIC_CACHE_DIR = "$d/cache"
    Set-Content -LiteralPath $env:RESTIC_PASSWORD_FILE -Value fixture -NoNewline
    if (-not $IsWindows) { & chmod 600 $env:RESTIC_PASSWORD_FILE }
    & restic init --quiet
    if ($LASTEXITCODE -ne 0) { throw 'restic init failed' }
    for ($i = 1; $i -le 4; $i++) {
        $hostName = if ($i -eq 4) { 'beta' } else { 'alpha' }
        $file = Join-Path $d "$i"
        Set-Content -LiteralPath $file -Value fixture -NoNewline
        & restic backup --quiet --time "2026-01-01 00:00:0$i" --host $hostName --tag ion-smoke $file
        if ($LASTEXITCODE -ne 0) { throw 'restic backup failed' }
    }
    $env:ION_OF_NOTES_BACKUP_TAG = 'ion-smoke'
    $env:ION_OF_NOTES_BACKUP_STAGING = $d
    $env:ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY = $env:RESTIC_REPOSITORY
    $env:ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE = $env:RESTIC_PASSWORD_FILE
    $env:ION_OF_NOTES_RESTIC_DRY_RUN = '1'
    $pwshPath = (Get-Process -Id $PID).Path
    $output = & $pwshPath -NoProfile -File (Join-Path $PSScriptRoot 'backup-restic-maintenance.ps1') 2>&1 | Out-String
    $code = $LASTEXITCODE
    Set-Content -LiteralPath "$d/output" -Value $output
    if ($code -ne 0) { throw "backup-restic-maintenance failed: $output" }
    if ($output -notmatch '(?m)^remove [12] snapshots') { throw "unexpected retention output: $output" }
    if ($output -notmatch 'beta') { throw "beta snapshot not reported: $output" }
    Write-Host 'Retention rehearsal passed.'
} finally {
    Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue
    Pop-Location
}
