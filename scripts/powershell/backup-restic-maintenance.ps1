#!/usr/bin/env pwsh
# Admin-only Restic integrity check and retention (spec 602,
# PowerShell counterpart of scripts/bash/backup-restic-maintenance.sh).
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$adminRepo = $env:ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY
$adminPassword = $env:ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE
if (-not $adminRepo -or -not $adminPassword) {
    [Console]::Error.WriteLine('backup-restic-maintenance: ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY and ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE are required')
    exit 2
}
if (-not (Test-Path -LiteralPath $adminPassword -PathType Leaf) -or (Get-Item -LiteralPath $adminPassword).Length -eq 0) {
    [Console]::Error.WriteLine('backup-restic-maintenance: admin password file must be a readable non-empty file')
    exit 2
}
$modeText = ''
try { $modeText = (& stat -c %a $adminPassword 2>$null | Select-Object -First 1) } catch {}
if ($modeText -and ((([Convert]::ToInt32($modeText, 8)) -band 0x12) -ne 0)) {
    [Console]::Error.WriteLine('backup-restic-maintenance: admin password file must not be group/world writable (use chmod 600)')
    exit 2
}
if (-not (Get-Command restic -ErrorAction SilentlyContinue)) {
    [Console]::Error.WriteLine('backup-restic-maintenance: restic executable not found')
    exit 2
}
function Require-Positive([string]$name, [string]$value) {
    $parsed = 0
    if (-not [int]::TryParse($value, [ref]$parsed) -or $parsed -le 0) {
        [Console]::Error.WriteLine("backup-restic-maintenance: $name must be a positive integer")
        exit 2
    }
    return $parsed
}
function Env-Or([string]$name, [string]$fallback) {
    $v = [Environment]::GetEnvironmentVariable($name)
    if ($v) { return $v }
    return $fallback
}
$tag = Env-Or 'ION_OF_NOTES_BACKUP_TAG' 'ion-of-notes'
if (-not $tag -or $tag -match '\s') {
    [Console]::Error.WriteLine('backup-restic-maintenance: ION_OF_NOTES_BACKUP_TAG must be a non-empty token without whitespace')
    exit 2
}
$keepLast = Require-Positive 'ION_OF_NOTES_BACKUP_KEEP_LAST' (Env-Or 'ION_OF_NOTES_BACKUP_KEEP_LAST' '1')
$daily = Require-Positive 'ION_OF_NOTES_BACKUP_KEEP_DAILY' (Env-Or 'ION_OF_NOTES_BACKUP_KEEP_DAILY' '14')
$weekly = Require-Positive 'ION_OF_NOTES_BACKUP_KEEP_WEEKLY' (Env-Or 'ION_OF_NOTES_BACKUP_KEEP_WEEKLY' '8')
$monthly = Require-Positive 'ION_OF_NOTES_BACKUP_KEEP_MONTHLY' (Env-Or 'ION_OF_NOTES_BACKUP_KEEP_MONTHLY' '12')
$yearly = Require-Positive 'ION_OF_NOTES_BACKUP_KEEP_YEARLY' (Env-Or 'ION_OF_NOTES_BACKUP_KEEP_YEARLY' '3')
$keepHourly = if ($env:ION_OF_NOTES_BACKUP_KEEP_HOURLY) { Require-Positive 'ION_OF_NOTES_BACKUP_KEEP_HOURLY' $env:ION_OF_NOTES_BACKUP_KEEP_HOURLY } else { $null }
$keepWithin = if ($env:ION_OF_NOTES_BACKUP_KEEP_WITHIN) { $env:ION_OF_NOTES_BACKUP_KEEP_WITHIN } else { '' }
if ($keepWithin -and $keepWithin -notmatch '^[0-9]+[smhdwMy]([0-9]+[smhdwMy])*$') {
    [Console]::Error.WriteLine('backup-restic-maintenance: ION_OF_NOTES_BACKUP_KEEP_WITHIN has an invalid duration')
    exit 2
}
$checkSubset = Env-Or 'ION_OF_NOTES_RESTIC_CHECK_SUBSET' '5%'
$staging = Env-Or 'ION_OF_NOTES_BACKUP_STAGING' '/tmp/ion-notes-backup'
$jobLock = Env-Or 'ION_OF_NOTES_BACKUP_JOB_LOCK_FILE' "$($staging.TrimEnd('/'))/.backup-job.lock"
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $jobLock) | Out-Null
$lock = $null
try {
    $lock = [System.IO.File]::Open($jobLock, [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
} catch {
    [Console]::Error.WriteLine('backup-restic-maintenance: another backup or maintenance job is already running')
    exit 75
}
$env:RESTIC_REPOSITORY = $adminRepo
$env:RESTIC_PASSWORD_FILE = $adminPassword
$prefix = @()
if ($env:ION_OF_NOTES_RESTIC_SSH_COMMAND) {
    $prefix = @('-o', "sftp.command=$($env:ION_OF_NOTES_RESTIC_SSH_COMMAND)")
}
$code = 0
try {
    & restic @prefix check "--read-data-subset=$checkSubset"
    if ($LASTEXITCODE -ne 0) { throw "restic check failed with exit code $LASTEXITCODE" }
    $forget = @('forget', '--group-by', 'host,tags', '--tag', $tag,
        '--keep-last', "$keepLast", '--keep-daily', "$daily", '--keep-weekly', "$weekly",
        '--keep-monthly', "$monthly", '--keep-yearly', "$yearly")
    if ($keepHourly) { $forget += @('--keep-hourly', "$keepHourly") }
    if ($keepWithin) { $forget += @('--keep-within', $keepWithin) }
    if ($env:ION_OF_NOTES_RESTIC_DRY_RUN -eq '1') { $forget += '--dry-run' }
    $forget += '--prune'
    & restic @prefix @forget
    $code = $LASTEXITCODE
} catch {
    [Console]::Error.WriteLine("backup-restic-maintenance: $_")
    $code = 1
} finally {
    if ($lock) { $lock.Dispose() }
}
exit $code
