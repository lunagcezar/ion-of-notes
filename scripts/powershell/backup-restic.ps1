#!/usr/bin/env pwsh
# Stage a verified workspace bundle and ship it with Restic (spec 601,
# PowerShell counterpart of scripts/bash/backup-restic.sh).
param([string]$Mode = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$serverBin = if ($env:ION_OF_NOTES_SERVER_BIN) { $env:ION_OF_NOTES_SERVER_BIN } else { 'ion-of-notes-server' }
$database = if ($env:ION_OF_NOTES_DATABASE) { $env:ION_OF_NOTES_DATABASE } else { '/data/ion-of-notes.sqlite3' }
$uploads = if ($env:ION_OF_NOTES_UPLOADS) { $env:ION_OF_NOTES_UPLOADS } else { '/data/ion-of-notes/uploads' }
$stagingRoot = if ($env:ION_OF_NOTES_BACKUP_STAGING) { $env:ION_OF_NOTES_BACKUP_STAGING } else { '/tmp/ion-notes-backup' }
$jobLock = if ($env:ION_OF_NOTES_BACKUP_JOB_LOCK_FILE) { $env:ION_OF_NOTES_BACKUP_JOB_LOCK_FILE } else { "$($stagingRoot.TrimEnd('/'))/.backup-job.lock" }
$hostName = if ($env:ION_OF_NOTES_BACKUP_HOST) { $env:ION_OF_NOTES_BACKUP_HOST } else { [System.Net.Dns]::GetHostName() }
$tag = if ($env:ION_OF_NOTES_BACKUP_TAG) { $env:ION_OF_NOTES_BACKUP_TAG } else { 'ion-of-notes' }
$interval = if ($env:ION_OF_NOTES_BACKUP_INTERVAL_SECS) { [int]$env:ION_OF_NOTES_BACKUP_INTERVAL_SECS } else { 21600 }
if (-not $tag -or $tag -match '\s') {
    [Console]::Error.WriteLine('backup-restic: ION_OF_NOTES_BACKUP_TAG must be a non-empty token without whitespace')
    exit 2
}
if (-not $env:RESTIC_REPOSITORY) {
    [Console]::Error.WriteLine('backup-restic: RESTIC_REPOSITORY is required')
    exit 2
}
if (-not $env:RESTIC_PASSWORD_FILE -or -not (Test-Path -LiteralPath $env:RESTIC_PASSWORD_FILE -PathType Leaf) -or
    -not (Test-Path -LiteralPath $env:RESTIC_PASSWORD_FILE -PathType Leaf)) {
    [Console]::Error.WriteLine('backup-restic: RESTIC_PASSWORD_FILE must point to a readable file')
    exit 2
}
if ((Get-Item -LiteralPath $env:RESTIC_PASSWORD_FILE).Length -eq 0) {
    [Console]::Error.WriteLine('backup-restic: RESTIC_PASSWORD_FILE is empty')
    exit 2
}
$modeText = ''
try { $modeText = (& stat -c %a $env:RESTIC_PASSWORD_FILE 2>$null | Select-Object -First 1) } catch {}
if ($modeText -and ((([Convert]::ToInt32($modeText, 8)) -band 0x12) -ne 0)) {
    [Console]::Error.WriteLine('backup-restic: RESTIC_PASSWORD_FILE must not be group/world writable (use chmod 600)')
    exit 2
}
if (-not (Get-Command restic -ErrorAction SilentlyContinue)) {
    [Console]::Error.WriteLine('backup-restic: restic executable not found')
    exit 2
}
if (-not (Get-Command $serverBin -ErrorAction SilentlyContinue)) {
    [Console]::Error.WriteLine('backup-restic: ion-of-notes-server executable not found')
    exit 2
}
foreach ($path in @($database, $uploads)) {
    if (-not (Test-Path -LiteralPath $path)) {
        [Console]::Error.WriteLine("backup-restic: source path missing: $path")
        exit 2
    }
}
New-Item -ItemType Directory -Force -Path $stagingRoot | Out-Null
if (-not $IsWindows) { try { & chmod 700 $stagingRoot } catch {} }
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $jobLock) | Out-Null
$lock = $null
try {
    $lock = [System.IO.File]::Open($jobLock, [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
} catch {
    [Console]::Error.WriteLine('backup-restic: another backup job is already running')
    exit 75
}
function Invoke-BackupOnce {
    $stage = Join-Path $stagingRoot ('ion-backup.' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    try {
        New-Item -ItemType Directory -Force -Path $stage | Out-Null
        if (-not $IsWindows) { try { & chmod 700 $stage } catch {} }
        $bundle = Join-Path $stage 'bundle'
        & $serverBin --backup-workspace $database $uploads $bundle
        if ($LASTEXITCODE -ne 0) { return $LASTEXITCODE }
        if (-not (Test-Path -LiteralPath (Join-Path $bundle 'COMMITTED')) -or
            -not (Test-Path -LiteralPath (Join-Path $bundle 'manifest.json'))) {
            [Console]::Error.WriteLine('backup-restic: staged bundle is missing COMMITTED or manifest.json')
            return 1
        }
        $args = @()
        if ($env:ION_OF_NOTES_RESTIC_SSH_COMMAND) {
            $args += @('-o', "sftp.command=$($env:ION_OF_NOTES_RESTIC_SSH_COMMAND)")
        }
        $args += @('backup', '--tag', $tag, '--host', $hostName, $bundle)
        & restic @args
        return $LASTEXITCODE
    } finally {
        if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }
    }
}
$selected = if ($Mode) { $Mode } elseif ($env:ION_OF_NOTES_BACKUP_MODE) { $env:ION_OF_NOTES_BACKUP_MODE } else { 'once' }
$exitCode = 0
try {
    if ($selected -in @('--loop', 'loop')) {
        while ($true) {
            $code = Invoke-BackupOnce
            if ($code -eq 0) { Write-Host 'backup-restic: snapshot completed' }
            else { [Console]::Error.WriteLine("backup-restic: snapshot failed with status $code") }
            Start-Sleep -Seconds $interval
        }
    } elseif ($selected -in @('--once', 'once')) {
        $exitCode = Invoke-BackupOnce
    } else {
        [Console]::Error.WriteLine("backup-restic: unknown mode: $selected")
        $exitCode = 2
    }
} finally {
    if ($lock) { $lock.Dispose() }
}
exit $exitCode
