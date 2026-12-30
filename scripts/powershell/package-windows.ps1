#!/usr/bin/env pwsh
# Package the Windows client and server executables (spec 0673,
# PowerShell counterpart of scripts/bash/package-windows.sh).
param(
    [ValidateSet('release', 'debug')][string]$Profile = 'release',
    [string]$OutputDir = 'dist/windows-x86_64',
    [switch]$SkipBuild,
    [switch]$Docker
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
try {
    if ($Docker) {
        $image = 'ion-of-notes-windows-builder:local'
        & docker build -f packaging/windows/Dockerfile -t $image .
        if ($LASTEXITCODE -ne 0) { throw 'Windows builder image failed' }
        $tempOut = Join-Path ([System.IO.Path]::GetTempPath()) ('ion-win-dist-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
        New-Item -ItemType Directory -Force -Path $tempOut | Out-Null
        # Convert host paths individually; Docker Desktop handles -v on Windows.
        & docker run --rm -v "${root}:/src" -v "${tempOut}:/out" $image bash -c "
            set -euo pipefail
            export PATH="/usr/local/cargo/bin:$PATH"
            cd /src
            flags=(); [ '$Profile' = release ] && flags+=(--release)
            cargo build --locked \"\${flags[@]}\" --bin ion-of-notes --target x86_64-pc-windows-gnu
            cargo build --locked \"\${flags[@]}\" --no-default-features --features native-tray,postgres,redis --bin ion-of-notes-server --target x86_64-pc-windows-gnu
            bash scripts/bash/package-windows.sh --profile '$Profile' --output-dir /out/windows --skip-build
        "
        if ($LASTEXITCODE -ne 0) { throw 'Windows Docker packaging failed' }
        $out = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $root $OutputDir }
        if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
        Copy-Item -LiteralPath (Join-Path $tempOut 'windows') -Destination $out -Recurse
        $dist = Join-Path $root 'dist'
        New-Item -ItemType Directory -Force -Path $dist | Out-Null
        Get-ChildItem -LiteralPath $tempOut -Filter 'ion-of-notes-*.zip' | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $dist -Force
        }
        $archive = Get-ChildItem -LiteralPath $dist -Filter "ion-of-notes-*-$Profile.zip" |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        try {
            Remove-Item -LiteralPath $tempOut -Recurse -Force -ErrorAction Stop
        } catch {
            & docker run --rm -v "${tempOut}:/out" $image bash -c 'rm -rf /out/*' | Out-Null
            Remove-Item -LiteralPath $tempOut -Recurse -Force -ErrorAction SilentlyContinue
        }
        Write-Host "package directory: $out"
        if ($archive) { Write-Host "archive: $($archive.FullName)" }
        exit 0
    }
    $out = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $root $OutputDir }
    $isWin = $IsWindows
    $triple = if ($isWin) { 'x86_64-pc-windows-msvc' } elseif ($env:ION_OF_NOTES_WINDOWS_TARGET) { $env:ION_OF_NOTES_WINDOWS_TARGET } else { 'x86_64-pc-windows-gnu' }
    $targetArgs = if ($isWin) { @() } else { @('--target', $triple) }
    $flags = @()
    if ($Profile -eq 'release') { $flags += '--release' }
    if (-not $SkipBuild) {
        if (-not $isWin) {
            $linker = if ($env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER } else { (Get-Command x86_64-w64-mingw32-gcc -ErrorAction SilentlyContinue).Source }
            if (-not $linker) { throw 'Windows cross-build needs a MinGW-w64 linker (x86_64-w64-mingw32-gcc), ION_OF_NOTES_WINDOWS_LINKER/CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, or -Docker.' }
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $linker
        }
        & cargo build --locked @flags --bin ion-of-notes @targetArgs
        if ($LASTEXITCODE -ne 0) { throw 'Windows client build failed' }
        & cargo build --locked @flags --no-default-features --features native-tray,postgres,redis --bin ion-of-notes-server @targetArgs
        if ($LASTEXITCODE -ne 0) { throw 'Windows server build failed' }
    }
    $artifactRoot = if ($isWin) { Join-Path $root "target/$Profile" } else { Join-Path $root "target/$triple/$Profile" }
    $client = Join-Path $artifactRoot 'ion-of-notes.exe'
    $server = Join-Path $artifactRoot 'ion-of-notes-server.exe'
    if (-not (Test-Path -LiteralPath $client)) { throw "missing Windows client binary: $client" }
    if (-not (Test-Path -LiteralPath $server)) { throw "missing Windows server binary: $server" }
    if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
    New-Item -ItemType Directory -Force -Path "$out/bin", "$out/share/ion-of-notes/vendor", "$out/share/licenses/ion-of-notes" | Out-Null
    Copy-Item -LiteralPath $client -Destination "$out/bin/ion-of-notes.exe"
    Copy-Item -LiteralPath $server -Destination "$out/bin/ion-of-notes-server.exe"
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination "$out/share/licenses/ion-of-notes/LICENSE"
    Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination "$out/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
    Copy-Item -LiteralPath (Join-Path $root 'vendor/dictionaries') -Destination "$out/share/ion-of-notes/vendor/dictionaries" -Recurse
    $toml = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
    $version = [regex]::Match($toml, '(?m)^version = "([^"]+)"').Groups[1].Value
    $artifacts = @()
    foreach ($file in Get-ChildItem -LiteralPath $out -Recurse -File | Sort-Object FullName) {
        if ($file.Name -in @('manifest.json', 'SHA256SUMS')) { continue }
        $rel = [System.IO.Path]::GetRelativePath($out, $file.FullName) -replace '\\', '/'
        $kind = if ($rel.EndsWith('bin/ion-of-notes.exe')) { 'client' } elseif ($rel.EndsWith('bin/ion-of-notes-server.exe')) { 'server' } else { 'support' }
        $artifacts += [ordered]@{
            name = $file.Name
            path = $rel
            kind = $kind
            size_bytes = $file.Length
            sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant()
        }
    }
    $manifest = [ordered]@{
        platform = 'windows'
        target = $triple
        profile = $Profile
        version = $version
        generated_at = (Get-Date).ToUniversalTime().ToString('o')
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
    $archive = Join-Path $dist "ion-of-notes-$version-$triple-$Profile.zip"
    if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive -Force }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory($out, $archive)
    Write-Host "package directory: $out"
    Write-Host "archive: $archive"
} finally {
    Pop-Location
}
