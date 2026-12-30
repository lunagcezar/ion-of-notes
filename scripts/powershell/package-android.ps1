#!/usr/bin/env pwsh
# Package the Android client APK and headless server executable (spec 0673;
# transactional staging and manifest identity in specs 0685/0686).
param(
    [ValidateSet('release', 'debug')][string]$Profile = 'release',
    [ValidateSet('arm64-v8a', 'x86_64')][string]$Abi = 'arm64-v8a',
    [string]$OutputDir = '',
    [switch]$SkipBuild,
    [string]$TestedSha256 = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$stage = $null
$archiveTmp = $null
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
    $stage = "$out.stage.$PID"
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    $serverFeatures = if ($env:ION_OF_NOTES_ANDROID_SERVER_FEATURES) { $env:ION_OF_NOTES_ANDROID_SERVER_FEATURES } else { 'postgres,redis' }
    if (-not $SkipBuild) {
        Write-Host "== build Android client APK ($Profile, $Abi) =="
        & (Join-Path $PSScriptRoot 'build-android.ps1') -Abi $Abi -Profile $Profile -Output "$stage/ion-of-notes.apk"
        if ($LASTEXITCODE -ne 0) { throw 'Android APK build failed' }
        Write-Host "== build Android server ($Profile, $target) =="
        $args = @('build', '--locked', '--no-default-features', '--features', $serverFeatures, '--bin', 'ion-of-notes-server', '--target', $target)
        if ($Profile -eq 'release') { $args += '--release' }
        & cargo @args
        if ($LASTEXITCODE -ne 0) { throw 'Android server build failed' }
    } else {
        $existingApk = Join-Path $out 'ion-of-notes.apk'
        if (-not (Test-Path -LiteralPath $existingApk)) { throw "missing Android client APK: $existingApk" }
        Write-Host "== reuse Android client APK already in $out =="
        Copy-Item -LiteralPath $existingApk -Destination "$stage/ion-of-notes.apk"
    }
    $apk = Join-Path $stage 'ion-of-notes.apk'
    if (-not (Test-Path -LiteralPath $apk)) { throw "missing Android client APK: $apk" }
    $server = Join-Path $root "target/$target/$Profile/ion-of-notes-server"
    if (-not (Test-Path -LiteralPath $server)) { throw "missing Android server binary: $server" }
    Copy-Item -LiteralPath $server -Destination "$stage/ion-of-notes-server"
    if (-not $IsWindows) { & chmod 755 "$stage/ion-of-notes-server" }
    New-Item -ItemType Directory -Force -Path "$stage/licenses" | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination "$stage/licenses/LICENSE"
    Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination "$stage/licenses/THIRD_PARTY_NOTICES.md"
    $toml = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
    $version = [regex]::Match($toml, '(?m)^version = "([^"]+)"').Groups[1].Value
    if (-not $TestedSha256 -and $env:ION_OF_NOTES_TESTED_SHA256) { $TestedSha256 = $env:ION_OF_NOTES_TESTED_SHA256 }
    & python3 (Join-Path $root 'scripts/package_manifest.py') write --root $root --out $stage `
        --platform android --version $version --profile $Profile --target $target `
        --abi $Abi --features $serverFeatures --server-mode native `
        --tested-sha256 $TestedSha256 --install 'adb install -r ion-of-notes.apk'
    if ($LASTEXITCODE -ne 0) { throw 'manifest generation failed' }
    # manifest.json and SHA256SUMS are written by scripts/package_manifest.py.
    $dist = if ($env:ION_OF_NOTES_DIST_DIR) { $env:ION_OF_NOTES_DIST_DIR } else { Join-Path $root 'dist' }
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $archive = Join-Path $dist "ion-of-notes-$version-android-$Abi-$Profile.tar.gz"
    $archiveTmp = "$archive.tmp.$PID"
    & tar -czf $archiveTmp -C $stage .
    if ($LASTEXITCODE -ne 0) { throw 'archive creation failed' }
    & python3 (Join-Path $root 'scripts/package_manifest.py') verify --out $stage --archive $archiveTmp
    if ($LASTEXITCODE -ne 0) { throw 'package verification failed' }
    & python3 (Join-Path $root 'scripts/package_publish.py') --package $stage --archive-temp $archiveTmp --output-dir $out --archive $archive
    if ($LASTEXITCODE -ne 0) { throw 'package publication failed' }
    $stage = $null
    $archiveTmp = $null
    Write-Host "package directory: $out"
    Write-Host "archive: $archive"
    Write-Host "client: $out/ion-of-notes.apk"
    Write-Host "server: $out/ion-of-notes-server"
} finally {
    if ($stage -and (Test-Path -LiteralPath $stage)) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }
    if ($archiveTmp -and (Test-Path -LiteralPath $archiveTmp)) { Remove-Item -LiteralPath $archiveTmp -Force -ErrorAction SilentlyContinue }
    Pop-Location
}
