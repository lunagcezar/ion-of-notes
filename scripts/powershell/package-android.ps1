#!/usr/bin/env pwsh
# Package the Android client APK and headless server executable (spec 0673,
# PowerShell counterpart of scripts/bash/package-android.sh).
param(
    [ValidateSet('release', 'debug')][string]$Profile = 'release',
    [ValidateSet('arm64-v8a', 'x86_64')][string]$Abi = 'arm64-v8a',
    [string]$OutputDir = '',
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
try {
    if (-not $OutputDir) { $OutputDir = "dist/android-$Abi" }
    $out = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $root $OutputDir }
    $target = if ($Abi -eq 'arm64-v8a') { 'aarch64-linux-android' } else { 'x86_64-linux-android' }
    $prefix = $target
    $sdk = if ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } elseif ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Android/Sdk' } else { Join-Path $HOME 'Android/Sdk' }
    $ndk = $env:ANDROID_NDK_HOME
    if (-not $ndk -and (Test-Path (Join-Path $sdk 'ndk'))) {
        $ndk = Get-ChildItem (Join-Path $sdk 'ndk') -Directory | Sort-Object Name | Select-Object -Last 1 -ExpandProperty FullName
    }
    if (-not $ndk -or -not (Test-Path $ndk)) { throw 'Android NDK not found; set ANDROID_NDK_HOME' }
    $hostTag = if ($IsWindows) { 'windows-x86_64' } elseif ($IsMacOS) { 'darwin-x86_64' } else { 'linux-x86_64' }
    $prebuilt = Join-Path $ndk "toolchains/llvm/prebuilt/$hostTag/bin"
    $exe = if ($IsWindows) { '.exe' } else { '' }
    $clang = Join-Path $prebuilt "${prefix}24-clang$exe"
    $clangxx = Join-Path $prebuilt "${prefix}24-clang++$exe"
    $ar = Join-Path $prebuilt "llvm-ar$exe"
    $env:ANDROID_NDK_HOME = $ndk
    $env:ANDROID_NDK_ROOT = $ndk
    $var = $target -replace '-', '_'
    Set-Item -Path "Env:CC_$var" -Value $clang
    Set-Item -Path "Env:CXX_$var" -Value $clangxx
    Set-Item -Path "Env:AR_$var" -Value $ar
    Set-Item -Path ("Env:CARGO_TARGET_" + ($target.ToUpperInvariant() -replace '-', '_') + "_LINKER") -Value $clang
    if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    if (-not $SkipBuild) {
        Write-Host "== build Android client APK ($Profile, $Abi) =="
        & (Join-Path $PSScriptRoot 'build-android.ps1') -Abi $Abi -Profile $Profile -Output "$out/ion-of-notes.apk"
        if ($LASTEXITCODE -ne 0) { throw 'Android APK build failed' }
        Write-Host "== build Android server ($Profile, $target) =="
        $serverFeatures = if ($env:ION_OF_NOTES_ANDROID_SERVER_FEATURES) { $env:ION_OF_NOTES_ANDROID_SERVER_FEATURES } else { 'postgres,redis' }
        $args = @('build', '--locked', '--no-default-features', '--features', $serverFeatures, '--bin', 'ion-of-notes-server', '--target', $target)
        if ($Profile -eq 'release') { $args += '--release' }
        & cargo @args
        if ($LASTEXITCODE -ne 0) { throw 'Android server build failed' }
    }
    $apk = Join-Path $out 'ion-of-notes.apk'
    if (-not (Test-Path -LiteralPath $apk)) { throw "missing Android client APK: $apk" }
    $server = Join-Path $root "target/$target/$Profile/ion-of-notes-server"
    if (-not (Test-Path -LiteralPath $server)) { throw "missing Android server binary: $server" }
    Copy-Item -LiteralPath $server -Destination "$out/ion-of-notes-server"
    if (-not $IsWindows) { & chmod 755 "$out/ion-of-notes-server" }
    New-Item -ItemType Directory -Force -Path "$out/licenses" | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination "$out/licenses/LICENSE"
    Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination "$out/licenses/THIRD_PARTY_NOTICES.md"
    $toml = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
    $version = [regex]::Match($toml, '(?m)^version = "([^"]+)"').Groups[1].Value
    $artifacts = @()
    foreach ($file in Get-ChildItem -LiteralPath $out -Recurse -File | Sort-Object FullName) {
        if ($file.Name -in @('manifest.json', 'SHA256SUMS')) { continue }
        $rel = [System.IO.Path]::GetRelativePath($out, $file.FullName) -replace '\\', '/'
        $kind = if ($rel.EndsWith('.apk')) { 'client' } elseif ($rel.EndsWith('ion-of-notes-server')) { 'server' } else { 'support' }
        $artifacts += [ordered]@{
            name = $file.Name
            path = $rel
            kind = $kind
            size_bytes = $file.Length
            sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant()
        }
    }
    $manifest = [ordered]@{
        platform = 'android'
        abi = $Abi
        target = $target
        profile = $Profile
        version = $version
        generated_at = (Get-Date).ToUniversalTime().ToString('o')
        install = [ordered]@{
            client = 'adb install -r ion-of-notes.apk'
            server = 'adb push ion-of-notes-server /data/local/tmp/ && adb shell chmod 755 /data/local/tmp/ion-of-notes-server'
        }
        artifacts = $artifacts
    }
    $manifest | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath "$out/manifest.json" -Encoding utf8
    $lines = @()
    foreach ($file in Get-ChildItem -LiteralPath $out -Recurse -File | Sort-Object FullName) {
        if ($file.Name -eq 'SHA256SUMS') { continue }
        $rel = [System.IO.Path]::GetRelativePath($out, $file.FullName) -replace '\\', '/'
        $lines += "$((Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant())  $rel"
    }
    Set-Content -LiteralPath "$out/SHA256SUMS" -Value ($lines -join "`n") -Encoding utf8
    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $archive = Join-Path $dist "ion-of-notes-$version-android-$Abi-$Profile.tar.gz"
    & tar -czf $archive -C $out .
    if ($LASTEXITCODE -ne 0) { throw 'archive creation failed' }
    Write-Host "package directory: $out"
    Write-Host "archive: $archive"
    Write-Host "client: $apk"
    Write-Host "server: $out/ion-of-notes-server"
} finally {
    Pop-Location
}
