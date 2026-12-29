#!/usr/bin/env pwsh
# Build and probe the default server image and the backup image (parity with
# scripts/bash/smoke-images.sh).
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$tag = if ($env:ION_SMOKE_IMAGE) { $env:ION_SMOKE_IMAGE } else { "ion-smoke-$PID" }
$id = ''
$volume = ''
try {
    if (-not $env:ION_SMOKE_IMAGE) {
        & docker build --load -t $tag .
        if ($LASTEXITCODE -ne 0) { throw 'default image build failed' }
        & docker build --load --target backup -t "$tag:backup" .
        if ($LASTEXITCODE -ne 0) { throw 'backup image build failed' }
    }
    $entry = (& docker image inspect --format '{{index .Config.Entrypoint 0}}' "$tag:backup").Trim()
    if ($entry -ne 'backup-restic') { throw "unexpected backup entrypoint: $entry" }
    $password = [guid]::NewGuid().ToString()
    $id = (& docker run -d -e "ION_OF_NOTES_OWNER_PASSWORD=$password" $tag).Trim()
    if ($LASTEXITCODE -ne 0 -or -not $id) { throw 'server container did not start' }
    & docker exec $id curl -fsS --retry 20 --retry-connrefused --retry-delay 1 http://127.0.0.1:8787/health
    if ($LASTEXITCODE -ne 0) { throw 'health check failed' }
    & docker exec $id curl -fsS http://127.0.0.1:8787/ready
    if ($LASTEXITCODE -ne 0) { throw 'ready check failed' }
    $volume = (& docker volume create).Trim()
    foreach ($image in @($tag, "$tag:backup")) {
        & docker run --rm --read-only -v "${volume}:/data-lock" --entrypoint sh $image -ec 'test "$(id -u)" = 10001 && echo ready >>/data-lock/backup.lock'
        if ($LASTEXITCODE -ne 0) { throw "read-only UID check failed for $image" }
    }
    Write-Host 'Image smoke passed.'
} finally {
    if ($id) { & docker rm -fv $id *> $null }
    if ($volume) { & docker volume rm $volume *> $null }
    Pop-Location
}
