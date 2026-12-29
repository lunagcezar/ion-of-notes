#!/usr/bin/env pwsh
# Opt-in Linux recovery rehearsal: Restic/SFTP bundle backup and verified
# PostgreSQL backup/restore (parity with scripts/bash/smoke-recovery.sh).
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$d = Join-Path ([System.IO.Path]::GetTempPath()) ('ion-recovery-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $d | Out-Null
$id = ''
$pid = 0
try {
    $sftp = if ($env:SFTP_SERVER) { $env:SFTP_SERVER } else { '/usr/lib/ssh/sftp-server' }
    if (-not (Test-Path -LiteralPath $sftp)) { throw "sftp-server not found at $sftp" }
    $env:RESTIC_REPOSITORY = "sftp:localhost:$d/repo"
    $env:RESTIC_PASSWORD_FILE = "$d/password"
    $env:RESTIC_CACHE_DIR = "$d/cache"
    Set-Content -LiteralPath $env:RESTIC_PASSWORD_FILE -Value disposable -NoNewline
    if (-not $IsWindows) { & chmod 600 $env:RESTIC_PASSWORD_FILE }
    $env:ION_OF_NOTES_RESTIC_SSH_COMMAND = $sftp
    & restic init -o "sftp.command=$sftp"
    if ($LASTEXITCODE -ne 0) { throw 'restic init failed' }
    $serverBin = Join-Path $root 'target/debug/ion-of-notes-server'
    $env:ION_OF_NOTES_SERVER_BIN = $serverBin
    $env:ION_OF_NOTES_DATABASE = "$d/source.sqlite3"
    $env:ION_OF_NOTES_UPLOADS = "$d/uploads"
    $env:ION_OF_NOTES_BACKUP_STAGING = "$d/staging"
    $env:ION_OF_NOTES_BACKUP_MODE = 'once'
    New-Item -ItemType Directory -Force -Path "$d/uploads" | Out-Null
    $env:ION_OF_NOTES_DATA_DIR = $d
    $env:ION_OF_NOTES_OWNER_PASSWORD = [guid]::NewGuid().ToString()
    $log = "$d/server.log"
    $process = Start-Process -FilePath $serverBin -ArgumentList @('--serve', '127.0.0.1:0', '--database', $env:ION_OF_NOTES_DATABASE) `
        -PassThru -RedirectStandardOutput $log -RedirectStandardError "$d/server.err.log"
    $pid = $process.Id
    for ($i = 0; $i -lt 100; $i++) {
        if ((Test-Path $log) -and (Get-Content -Raw $log 2>$null) -match 'listening') { break }
        Start-Sleep -Milliseconds 100
    }
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit(5000) | Out-Null }
    & bash scripts/bash/backup-restic.sh --once
    if ($LASTEXITCODE -ne 0) { throw 'backup-restic.sh failed' }
    & $serverBin --verify-restic-backup
    if ($LASTEXITCODE -ne 0) { throw 'verify-restic-backup failed' }
    $id = (& docker run -d --network none -e POSTGRES_HOST_AUTH_METHOD=trust postgres:16-bookworm).Trim()
    if ($LASTEXITCODE -ne 0 -or -not $id) { throw 'could not start PostgreSQL container' }
    for ($i = 0; $i -lt 90; $i++) {
        & docker exec $id pg_isready -U postgres -h 127.0.0.1 *> $null
        if ($LASTEXITCODE -eq 0) { break }
        Start-Sleep -Seconds 1
    }
    & docker cp scripts/bash/backup-postgres.sh "${id}:/tmp/backup.sh"
    & docker cp scripts/bash/restore-postgres.sh "${id}:/tmp/restore.sh"
    $script = @'
set -eu
createdb source_db
createdb restored_db
psql -v ON_ERROR_STOP=1 source_db -c 'CREATE TABLE sample(id int); INSERT INTO sample VALUES(73)'
mkdir /tmp/media
echo fixture >/tmp/media/file
export ION_OF_NOTES_POSTGRES_BACKUP_DIR=/tmp/bundles
ION_OF_NOTES_POSTGRES_URL=postgresql:///source_db ION_OF_NOTES_SHARED_CONTENT_DIR=/tmp/media bash /tmp/backup.sh
ION_OF_NOTES_POSTGRES_URL=postgresql:///restored_db ION_OF_NOTES_SHARED_CONTENT_DIR=/tmp/restored bash /tmp/restore.sh /tmp/bundles/postgres-*
test "$(psql -At restored_db -c 'SELECT id FROM sample')" = 73
cmp /tmp/media/file /tmp/restored/file
'@
    $script | & docker exec -i -u postgres $id bash -se
    if ($LASTEXITCODE -ne 0) { throw 'PostgreSQL backup/restore rehearsal failed' }
    Write-Host 'Recovery rehearsal passed.'
} finally {
    if ($id) { & docker rm -fv $id *> $null }
    if ($pid -ne 0) { try { Stop-Process -Id $pid -Force -ErrorAction SilentlyContinue } catch {} }
    Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue
    Pop-Location
}
