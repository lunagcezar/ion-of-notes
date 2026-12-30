#!/usr/bin/env pwsh
# Package the Windows client and server executables (spec 0673; transactional
# staging and manifest identity in specs 0685/0686).
param(
    [ValidateSet('release', 'debug')][string]$Profile = 'release',
    [string]$OutputDir = 'dist/windows-x86_64',
    [switch]$SkipBuild,
    [switch]$Docker,
    [string]$TestedSha256 = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$stage = $null
$archiveTmp = $null
try {
    if (-not $TestedSha256 -and $env:ION_OF_NOTES_TESTED_SHA256) { $TestedSha256 = $env:ION_OF_NOTES_TESTED_SHA256 }
    $out = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $root $OutputDir }
    $features = 'native-tray,postgres,redis'
    if ($Docker) {
        $image = 'ion-of-notes-windows-builder:local'
        & docker build -f packaging/windows/Dockerfile -t $image .
        if ($LASTEXITCODE -ne 0) { throw 'Windows builder image failed' }
        $tempOut = Join-Path ([System.IO.Path]::GetTempPath()) ('ion-win-dist-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
        New-Item -ItemType Directory -Force -Path $tempOut | Out-Null
        try {
            & docker run --rm -v "${root}:/src" -v "${tempOut}:/out" $image bash -c "
                set -euo pipefail
                export PATH="/usr/local/cargo/bin:$PATH"
                cd /src
                flags=(); [ '$Profile' = release ] && flags+=(--release)
                cargo build --locked \"\${flags[@]}\" --bin ion-of-notes --target x86_64-pc-windows-gnu
                cargo build --locked \"\${flags[@]}\" --no-default-features --features $features --bin ion-of-notes-server --target x86_64-pc-windows-gnu
                bash scripts/bash/package-windows.sh --profile '$Profile' --output-dir /out/windows --skip-build --tested-sha256 '$TestedSha256'
            "
            if ($LASTEXITCODE -ne 0) { throw 'Windows Docker packaging failed' }
            $stage = "$out.stage.$PID"
            if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
            Copy-Item -LiteralPath (Join-Path $tempOut 'windows') -Destination $stage -Recurse
            $archiveSrc = Get-ChildItem -LiteralPath $tempOut -Filter 'ion-of-notes-*.zip' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
            if (-not $archiveSrc) { throw 'missing Windows archive in container output' }
            $dist = if ($env:ION_OF_NOTES_DIST_DIR) { $env:ION_OF_NOTES_DIST_DIR } else { Join-Path $root 'dist' }
            New-Item -ItemType Directory -Force -Path $dist | Out-Null
            $archive = Join-Path $dist $archiveSrc.Name
            $archiveTmp = "$archive.tmp.$PID"
            Copy-Item -LiteralPath $archiveSrc.FullName -Destination $archiveTmp -Force
            & python3 (Join-Path $root 'scripts/package_manifest.py') verify --out $stage --archive $archiveTmp
            if ($LASTEXITCODE -ne 0) { throw 'package verification failed' }
            if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
            Move-Item -LiteralPath $stage -Destination $out
            $stage = $null
            Move-Item -LiteralPath $archiveTmp -Destination $archive -Force
            $archiveTmp = $null
            Write-Host "package directory: $out"
            Write-Host "archive: $archive"
        } finally {
            try { Remove-Item -LiteralPath $tempOut -Recurse -Force -ErrorAction Stop } catch {
                & docker run --rm -v "${tempOut}:/out" $image bash -c 'rm -rf /out/*' | Out-Null
                Remove-Item -LiteralPath $tempOut -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        exit 0
    }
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
        & cargo build --locked @flags --no-default-features --features $features --bin ion-of-notes-server @targetArgs
        if ($LASTEXITCODE -ne 0) { throw 'Windows server build failed' }
    }
    $artifactRoot = if ($isWin) { Join-Path $root "target/$Profile" } else { Join-Path $root "target/$triple/$Profile" }
    $client = Join-Path $artifactRoot 'ion-of-notes.exe'
    $server = Join-Path $artifactRoot 'ion-of-notes-server.exe'
    if (-not (Test-Path -LiteralPath $client)) { throw "missing Windows client binary: $client" }
    if (-not (Test-Path -LiteralPath $server)) { throw "missing Windows server binary: $server" }
    $stage = "$out.stage.$PID"
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    New-Item -ItemType Directory -Force -Path "$stage/bin", "$stage/share/ion-of-notes/vendor", "$stage/share/licenses/ion-of-notes" | Out-Null
    Copy-Item -LiteralPath $client -Destination "$stage/bin/ion-of-notes.exe"
    Copy-Item -LiteralPath $server -Destination "$stage/bin/ion-of-notes-server.exe"
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination "$stage/share/licenses/ion-of-notes/LICENSE"
    Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination "$stage/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
    Copy-Item -LiteralPath (Join-Path $root 'vendor/dictionaries') -Destination "$stage/share/ion-of-notes/vendor/dictionaries" -Recurse
    $toml = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
    $version = [regex]::Match($toml, '(?m)^version = "([^"]+)"').Groups[1].Value
    & python3 (Join-Path $root 'scripts/package_manifest.py') write --root $root --out $stage `
        --platform windows --version $version --profile $Profile --target $triple `
        --features $features --server-mode native --tested-sha256 $TestedSha256
    if ($LASTEXITCODE -ne 0) { throw 'manifest generation failed' }
    # manifest.json and SHA256SUMS are written by scripts/package_manifest.py.
    $dist = if ($env:ION_OF_NOTES_DIST_DIR) { $env:ION_OF_NOTES_DIST_DIR } else { Split-Path -Parent $out }
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $archive = Join-Path $dist "ion-of-notes-$version-$triple-$Profile.zip"
    $archiveTmp = "$archive.tmp.$PID"
    & python3 (Join-Path $root 'scripts/package_manifest.py') archive-zip --out $stage --archive $archiveTmp
    if ($LASTEXITCODE -ne 0) { throw 'archive creation failed' }
    & python3 (Join-Path $root 'scripts/package_manifest.py') verify --out $stage --archive $archiveTmp
    if ($LASTEXITCODE -ne 0) { throw 'package verification failed' }
    if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
    Move-Item -LiteralPath $stage -Destination $out
    $stage = $null
    Move-Item -LiteralPath $archiveTmp -Destination $archive -Force
    $archiveTmp = $null
    Write-Host "package directory: $out"
    Write-Host "archive: $archive"
} finally {
    if ($stage -and (Test-Path -LiteralPath $stage)) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }
    if ($archiveTmp -and (Test-Path -LiteralPath $archiveTmp)) { Remove-Item -LiteralPath $archiveTmp -Force -ErrorAction SilentlyContinue }
    Pop-Location
}
