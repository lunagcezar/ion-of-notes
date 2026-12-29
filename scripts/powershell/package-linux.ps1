#!/usr/bin/env pwsh
# Package the Linux client and server binaries (spec 0673,
# PowerShell counterpart of scripts/bash/package-linux.sh).
param(
    [ValidateSet('release', 'debug')][string]$Profile = 'release',
    [string]$OutputDir = 'dist/linux-x86_64',
    [switch]$SkipBuild,
    [switch]$DockerServer
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
try {
    $out = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $root $OutputDir }
    $triple = ((& rustc -vV) | Where-Object { $_ -match '^host: ' }) -replace '^host: ', ''
    $flags = @()
    if ($Profile -eq 'release') { $flags += '--release' }
    if (-not $SkipBuild) {
        Write-Host "== build Linux client ($Profile) =="
        & cargo build --locked @flags --bin ion-of-notes
        if ($LASTEXITCODE -ne 0) { throw 'Linux client build failed' }
        Write-Host "== build Linux server ($Profile) =="
        & cargo build --locked @flags --no-default-features --features native-tray,postgres,redis --bin ion-of-notes-server
        if ($LASTEXITCODE -ne 0) { throw 'Linux server build failed' }
    }
    $client = Join-Path $root "target/$Profile/ion-of-notes"
    $server = Join-Path $root "target/$Profile/ion-of-notes-server"
    if (-not (Test-Path -LiteralPath $client)) { throw "missing client binary: $client" }
    if (-not $DockerServer -and -not (Test-Path -LiteralPath $server)) { throw "missing server binary: $server" }
    if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
    New-Item -ItemType Directory -Force -Path "$out/bin", "$out/share/ion-of-notes/vendor", "$out/share/licenses/ion-of-notes" | Out-Null
    Copy-Item -LiteralPath $client -Destination "$out/bin/ion-of-notes"
    if (-not $IsWindows) { & chmod 755 "$out/bin/ion-of-notes" }
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination "$out/share/licenses/ion-of-notes/LICENSE"
    Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination "$out/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
    Copy-Item -LiteralPath (Join-Path $root 'vendor/dictionaries') -Destination "$out/share/ion-of-notes/vendor/dictionaries" -Recurse
    if (-not $DockerServer) {
        Copy-Item -LiteralPath $server -Destination "$out/bin/ion-of-notes-server"
        if (-not $IsWindows) { & chmod 755 "$out/bin/ion-of-notes-server" }
    } else {
        $image = "ion-of-notes-server:package-$Profile"
        & docker build --build-arg ION_SERVER_FEATURES=external -t $image .
        if ($LASTEXITCODE -ne 0) { throw 'docker build failed' }
        & docker save -o "$out/ion-of-notes-server-docker.tar" $image
        if ($LASTEXITCODE -ne 0) { throw 'docker save failed' }
        Set-Content -LiteralPath "$out/ion-of-notes-server-docker.txt" -Value $image -Encoding utf8
    }
    $toml = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
    $version = [regex]::Match($toml, '(?m)^version = "([^"]+)"').Groups[1].Value
    $artifacts = @()
    foreach ($file in Get-ChildItem -LiteralPath $out -Recurse -File | Sort-Object FullName) {
        if ($file.Name -in @('manifest.json', 'SHA256SUMS')) { continue }
        $rel = [System.IO.Path]::GetRelativePath($out, $file.FullName) -replace '\\', '/'
        $kind = if ($rel.EndsWith('bin/ion-of-notes')) { 'client' } elseif ($rel.EndsWith('bin/ion-of-notes-server')) { 'server' } elseif ($rel.EndsWith('.tar')) { 'server-docker' } else { 'support' }
        $artifacts += [ordered]@{
            name = $file.Name
            path = $rel
            kind = $kind
            size_bytes = $file.Length
            sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant()
        }
    }
    $manifest = [ordered]@{
        platform = 'linux'
        target = $triple
        profile = $Profile
        version = $version
        generated_at = (Get-Date).ToUniversalTime().ToString('o')
        server_mode = if ($DockerServer) { 'docker' } else { 'native' }
        artifacts = $artifacts
    }
    $manifest | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$out/manifest.json" -Encoding utf8
    $lines = @()
    foreach ($file in Get-ChildItem -LiteralPath $out -Recurse -File | Sort-Object FullName) {
        if ($file.Name -eq 'SHA256SUMS') { continue }
        $rel = [System.IO.Path]::GetRelativePath($out, $file.FullName) -replace '\\', '/'
        $lines += "$((Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant())  $rel"
    }
    Set-Content -LiteralPath "$out/SHA256SUMS" -Value ($lines -join "`n") -Encoding utf8
    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $archive = Join-Path $dist "ion-of-notes-$version-$triple-$Profile.tar.gz"
    & tar -czf $archive -C $out .
    if ($LASTEXITCODE -ne 0) { throw 'archive creation failed' }
    Write-Host "package directory: $out"
    Write-Host "archive: $archive"
} finally {
    Pop-Location
}
