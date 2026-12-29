#!/usr/bin/env pwsh
# Android eframe/egui build spike (spec-361).
# Checks the local Android SDK/NDK and explains the next build step. It never
# commits machine-specific paths or keystores.
$ErrorActionPreference = 'Stop'
$sdk = $env:ANDROID_SDK_ROOT
if (-not $sdk) { $sdk = $env:ANDROID_HOME }
if (-not $sdk) { if ($env:LOCALAPPDATA) { $sdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk' } else { $sdk = Join-Path $HOME 'Android/Sdk' } }
if (-not (Test-Path $sdk)) {
    Write-Error "Android SDK not found. Set ANDROID_SDK_ROOT or install Android Studio command-line tools (docs/operations/android-build.md)."
}
Write-Host "Android SDK: $sdk"
$ndk = $env:ANDROID_NDK_HOME
if (-not $ndk) {
    $candidate = Get-ChildItem -Path (Join-Path $sdk 'ndk') -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
    if ($candidate) { $ndk = $candidate.FullName }
}
if (-not $ndk -or -not (Test-Path (Join-Path $ndk 'toolchains'))) {
    Write-Warning "Android NDK is not installed under $sdk\ndk. Install 'NDK (Side by side)' with sdkmanager, set ANDROID_NDK_HOME, then retry."
    Write-Host "Required Rust target: aarch64-linux-android (rustup target add aarch64-linux-android)"
    Write-Host "Candidate build tools to evaluate: cargo-apk (with Android Gradle project) or xbuild/cargo-ndk."
    exit 2
}
Write-Host "Android NDK: $ndk"
Write-Host "Preflight OK. Build a signed tablet APK with: pwsh -File scripts/powershell/build-android.ps1 -Abi arm64-v8a|x86_64|both"
Write-Host "Emulator/device runtime smoke still needs an installed system image/AVD; see docs/operations/android-build.md and ADR-022."
exit 0
