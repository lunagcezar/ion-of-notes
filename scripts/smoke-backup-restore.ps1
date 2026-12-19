# Opt-in Docker backup/restore rehearsal (spec-367).
#
# Builds (unless -SkipBuild) the server image, starts a disposable SQLite
# server container, writes pages, stops the server, takes a consistent backup
# with the server's own --backup command, restores into a fresh Docker volume
# with --restore, verifies the restored server accepts the same credentials,
# serves the same page/history, persists a fresh edit across restart, and
# finally checks that a corrupt backup is rejected without creating a target.

param(
    [string]$Image = "ion-of-notes-server:local",
    [int]$Port = 0,
    [int]$TimeoutSec = 120,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
$token = [guid]::NewGuid().ToString("N").Substring(0, 8)
$project = "ion-backup-smoke-$token"
$volume = "$project-data"
$restoredVolume = "$project-restored"
$corruptVolume = "$project-corrupt"
$backupDir = Join-Path ([System.IO.Path]::GetTempPath()) "$project-backup"
$serverName = "$project-server"
$restoredName = "$project-restored-server"
$password = "smoke-owner-password-$token"
$version = "2026-11-08"
$started = @()
$volumes = @($volume, $restoredVolume, $corruptVolume)

function Fail([string]$message) {
    Write-Host "BACKUP RESTORE SMOKE FAILED: $message" -ForegroundColor Red
    exit 1
}

function Wait-Http([string]$url, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -UseBasicParsing -Uri $url -TimeoutSec 3
            if ($response.StatusCode -ge 200 -and $response.StatusCode -lt 300) { return $response }
        } catch {
            Start-Sleep -Milliseconds 500
        }
    }
    return $null
}

function Open-Session([string]$base) {
    $headers = @{ "ion-of-notes-version" = $version }
    $credentials = @{ email = "owner@workspace.local"; password = $password } | ConvertTo-Json
    $response = Invoke-RestMethod -Method Post -Uri "$base/api/v2/auth/login" `
        -ContentType "application/json" -Headers $headers -Body $credentials
    if (-not $response.data.token) { throw "login did not return a session" }
    return @{
        "ion-of-notes-version" = $version
        "Authorization" = "Bearer $($response.data.token)"
    }
}

function Start-Server([string]$name, [string]$volumeName, [int]$port) {
    $script:started += $name
    & docker run -d --name $name -p "127.0.0.1:${port}:8787" `
        --read-only --tmpfs "/tmp:size=64m" --cap-drop ALL `
        --security-opt "no-new-privileges:true" `
        -e "ION_OF_NOTES_OWNER_PASSWORD=$password" `
        -v "${volumeName}:/data" $Image `
        --serve 0.0.0.0:8787 --database /data/ion-of-notes.sqlite3 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "docker run ($name) failed" }
}

try {
    & docker info *> $null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Docker is not running; the backup/restore rehearsal is opt-in and was skipped." -ForegroundColor Yellow
        exit 0
    }
    if (-not $SkipBuild) {
        Write-Host "== build server image =="
        & docker build -t $Image .
        if ($LASTEXITCODE -ne 0) { Fail "docker build failed" }
    }
    if ($Port -eq 0) {
        $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $probe.Start()
        $Port = ([System.Net.IPEndPoint]$probe.LocalEndpoint).Port
        $probe.Stop()
    }
    New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
    $base = "http://127.0.0.1:${Port}"

    Write-Host "== start server, create page and history =="
    Start-Server $serverName $volume $Port
    if ($null -eq (Wait-Http "$base/ready" $TimeoutSec)) { Fail "server did not become ready" }
    $headers = Open-Session $base
    $draft = @{ title = "Backup rehearsal page"; icon = ""; parent = $null } | ConvertTo-Json
    $created = Invoke-RestMethod -Method Post -Uri "$base/api/v2/pages" `
        -Headers $headers -ContentType "application/json" -Body $draft
    $pageId = $created.data.id
    if (-not $pageId) { Fail "page create returned no id" }
    $page = Invoke-RestMethod -Uri "$base/api/v2/pages/$pageId" -Headers $headers
    $page.data.title = "Backup rehearsal page v1"
    $updated = Invoke-RestMethod -Method Patch -Uri "$base/api/v2/pages/$pageId" `
        -Headers $headers -ContentType "application/json" -Body ($page.data | ConvertTo-Json -Depth 30)
    if ($updated.data.title -ne "Backup rehearsal page v1") { Fail "page update failed" }
    $versionsBefore = Invoke-RestMethod -Uri "$base/api/pages/$pageId/versions" -Headers $headers

    Write-Host "== stop server and take a consistent SQLite backup =="
    & docker stop $serverName | Out-Null
    & docker rm $serverName | Out-Null
    & docker run --rm --entrypoint ion-of-notes-server `
        -v "${volume}:/data" -v "${backupDir}:/backup" $Image `
        --backup /data/ion-of-notes.sqlite3 /backup/backup.sqlite3
    if ($LASTEXITCODE -ne 0) { Fail "backup command failed" }
    if (-not (Test-Path (Join-Path $backupDir "backup.sqlite3"))) { Fail "backup file was not created" }

    Write-Host "== corrupt backup must be rejected without creating a target =="
    Set-Content -Path (Join-Path $backupDir "corrupt.sqlite3") -Value "not a sqlite database" -NoNewline
    & docker volume create $corruptVolume | Out-Null
    & docker run --rm --entrypoint ion-of-notes-server `
        -v "${corruptVolume}:/data" -v "${backupDir}:/backup:ro" $Image `
        --restore /backup/corrupt.sqlite3 /data/ion-of-notes.sqlite3
    if ($LASTEXITCODE -eq 0) { Fail "corrupt backup restore unexpectedly succeeded" }
    & docker run --rm --entrypoint sh -v "${corruptVolume}:/data" $Image `
        -c "test ! -e /data/ion-of-notes.sqlite3"
    if ($LASTEXITCODE -ne 0) { Fail "failed restore left a target file" }

    Write-Host "== restore into a fresh volume and verify data, login and history =="
    & docker volume create $restoredVolume | Out-Null
    & docker run --rm --entrypoint ion-of-notes-server `
        -v "${restoredVolume}:/data" -v "${backupDir}:/backup:ro" $Image `
        --restore /backup/backup.sqlite3 /data/ion-of-notes.sqlite3
    if ($LASTEXITCODE -ne 0) { Fail "restore command failed" }
    Start-Server $restoredName $restoredVolume $Port
    if ($null -eq (Wait-Http "$base/ready" $TimeoutSec)) { Fail "restored server did not become ready" }
    $restoredHeaders = Open-Session $base
    $restoredPage = Invoke-RestMethod -Uri "$base/api/v2/pages/$pageId" -Headers $restoredHeaders
    if ($restoredPage.data.title -ne "Backup rehearsal page v1") { Fail "restored page title mismatch" }
    $versionsAfter = Invoke-RestMethod -Uri "$base/api/pages/$pageId/versions" -Headers $restoredHeaders
    if ($versionsAfter.data.Count -lt $versionsBefore.data.Count) { Fail "version history did not survive restore" }

    Write-Host "== edit restored data, restart and verify persistence =="
    $restoredPage.data.title = "Backup rehearsal page after restore"
    $edited = Invoke-RestMethod -Method Patch -Uri "$base/api/v2/pages/$pageId" `
        -Headers $restoredHeaders -ContentType "application/json" -Body ($restoredPage.data | ConvertTo-Json -Depth 30)
    if ($edited.data.title -ne "Backup rehearsal page after restore") { Fail "post-restore edit failed" }
    & docker stop $restoredName | Out-Null
    & docker rm $restoredName | Out-Null
    Start-Server $restoredName $restoredVolume $Port
    if ($null -eq (Wait-Http "$base/ready" $TimeoutSec)) { Fail "second restored start did not become ready" }
    $finalHeaders = Open-Session $base
    $finalPage = Invoke-RestMethod -Uri "$base/api/v2/pages/$pageId" -Headers $finalHeaders
    if ($finalPage.data.title -ne "Backup rehearsal page after restore") { Fail "post-restore edit did not persist" }

    Write-Host "BACKUP/RESTORE SMOKE PASSED" -ForegroundColor Green
    exit 0
} catch {
    Fail $_.Exception.Message
} finally {
    foreach ($name in $started) {
        try { & docker rm -f $name *> $null } catch {}
    }
    foreach ($volumeName in $volumes) {
        try { & docker volume rm $volumeName *> $null } catch {}
    }
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $backupDir
    Pop-Location
}
