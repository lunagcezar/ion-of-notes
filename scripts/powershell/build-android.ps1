#!/usr/bin/env pwsh
# Build a NativeActivity APK for Android tablets (spec-361).
# Prerequisites: installed Android SDK + NDK side-by-side, JDK, Rust targets
# (`rustup target add aarch64-linux-android x86_64-linux-android`).
param(
    [ValidateSet('arm64-v8a', 'x86_64', 'both')]
    [string]$Abi = 'arm64-v8a',
    [ValidateSet('debug', 'release')]
    [string]$Profile = 'debug',
    [string]$Output = 'target/android/ion-of-notes.apk',
    [switch]$SkipCargo
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$sdk = $env:ANDROID_SDK_ROOT
if (-not $sdk) { $sdk = $env:ANDROID_HOME }
if (-not $sdk) { if ($env:LOCALAPPDATA) { $sdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk' } else { $sdk = Join-Path $HOME 'Android/Sdk' } }
if (-not (Test-Path $sdk)) { throw "Android SDK not found at $sdk" }
$ndk = $env:ANDROID_NDK_HOME
if (-not $ndk) {
    $candidate = Get-ChildItem (Join-Path $sdk 'ndk') -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
    if ($candidate) { $ndk = $candidate.FullName }
}
if (-not $ndk -or -not (Test-Path $ndk)) { throw "Android NDK not installed under $sdk\ndk" }
$hostTag = if ($IsWindows) { 'windows-x86_64' } elseif ($IsMacOS) { 'darwin-x86_64' } else { 'linux-x86_64' }
$prebuilt = Join-Path $ndk "toolchains/llvm/prebuilt/$hostTag/bin"
$exe = if ($IsWindows) { '.exe' } else { '' }
if (-not (Test-Path $prebuilt)) { throw "NDK LLVM toolchain not found at $prebuilt" }
$javaHome = $env:JAVA_HOME
if (-not $javaHome) { throw 'JAVA_HOME is not set' }
$keytool = Join-Path $javaHome (if ($IsWindows) { 'bin/keytool.exe' } else { 'bin/keytool' })

$platforms = Get-ChildItem (Join-Path $sdk 'platforms') -Directory | Sort-Object Name
$androidJar = Join-Path $platforms[-1].FullName 'android.jar'
$buildTools = Get-ChildItem (Join-Path $sdk 'build-tools') -Directory | Where-Object { $_.Name -notmatch 'rc' } | Sort-Object Name | Select-Object -Last 1
if (-not $buildTools) { $buildTools = Get-ChildItem (Join-Path $sdk 'build-tools') -Directory | Sort-Object Name | Select-Object -Last 1 }
$aapt2 = Join-Path $buildTools.FullName ("aapt2$exe")
$zipalign = Join-Path $buildTools.FullName ("zipalign$exe")
$apksigner = Join-Path $buildTools.FullName (if ($IsWindows) { 'apksigner.bat' } else { 'apksigner' })
$d8 = Join-Path $buildTools.FullName (if ($IsWindows) { 'd8.bat' } else { 'd8' })
$javac = Join-Path $javaHome (if ($IsWindows) { 'bin/javac.exe' } else { 'bin/javac' })
if (-not (Test-Path $javac)) { $javac = (Get-Command javac -ErrorAction SilentlyContinue).Source }
if (-not (Test-Path $d8)) { throw "d8 not found at $d8" }
if (-not $javac) { throw 'javac not found; JDK required' }

$abis = switch ($Abi) {
    'arm64-v8a' { @('arm64-v8a') }
    'x86_64' { @('x86_64') }
    default { @('arm64-v8a', 'x86_64') }
}
$targets = @{ 'arm64-v8a' = 'aarch64-linux-android'; 'x86_64' = 'x86_64-linux-android' }
$libs = @{}
foreach ($name in $abis) {
    $target = $targets[$name]
    $env:ANDROID_NDK_HOME = $ndk
    $env:ANDROID_NDK_ROOT = $ndk
    $env:CC_aarch64_linux_android = Join-Path $prebuilt "aarch64-linux-android24-clang$exe"
    $env:CXX_aarch64_linux_android = Join-Path $prebuilt "aarch64-linux-android24-clang++$exe"
    $env:AR_aarch64_linux_android = Join-Path $prebuilt "llvm-ar$exe"
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = Join-Path $prebuilt "aarch64-linux-android24-clang$exe"
    $env:CC_x86_64_linux_android = Join-Path $prebuilt "x86_64-linux-android24-clang$exe"
    $env:CXX_x86_64_linux_android = Join-Path $prebuilt "x86_64-linux-android24-clang++$exe"
    $env:AR_x86_64_linux_android = Join-Path $prebuilt "llvm-ar$exe"
    $env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER = Join-Path $prebuilt "x86_64-linux-android24-clang$exe"
    $cargoArgs = @('build', '--no-default-features', '--features', 'android', '--lib', '--target', $target)
    if ($Profile -eq 'release') { $cargoArgs += '--release' }
    if (-not $SkipCargo) {
        Push-Location $root
        try { & cargo @cargoArgs; if ($LASTEXITCODE -ne 0) { throw "cargo build failed for $target" } }
        finally { Pop-Location }
    }
    $profileDir = if ($Profile -eq 'release') { 'release' } else { 'debug' }
    $lib = Join-Path $root "target/$target/$profileDir/libion_of_notes.so"
    if (-not (Test-Path $lib)) { throw "Missing built library $lib" }
    $libs[$name] = $lib
}

$work = Join-Path $root 'target/android'
New-Item -ItemType Directory -Force -Path $work | Out-Null
$unsigned = Join-Path $work 'unsigned.apk'
$aligned = Join-Path $work 'aligned.apk'
$manifest = Join-Path $root 'android/AndroidManifest.xml'
$classesDir = Join-Path $work 'classes'
$dexDir = Join-Path $work 'dex'
if (Test-Path $classesDir) { Remove-Item -LiteralPath $classesDir -Recurse -Force }
if (Test-Path $dexDir) { Remove-Item -LiteralPath $dexDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $classesDir, $dexDir | Out-Null
& $javac -encoding UTF-8 --release 11 -classpath $androidJar -d $classesDir (Join-Path $root 'android/java/com/ionofnotes/app/IonActivity.java')
if ($LASTEXITCODE -ne 0) { throw 'javac failed' }
$classFiles = Get-ChildItem -LiteralPath $classesDir -Recurse -Filter '*.class' | ForEach-Object { $_.FullName }
& $d8 --lib $androidJar --min-api 28 --output $dexDir @classFiles
if ($LASTEXITCODE -ne 0 -or -not (Test-Path (Join-Path $dexDir 'classes.dex'))) { throw 'd8 failed' }
& $aapt2 link -o $unsigned -I $androidJar --manifest $manifest --min-sdk-version 28 --target-sdk-version 36
if ($LASTEXITCODE -ne 0) { throw 'aapt2 link failed' }

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open($unsigned, [System.IO.Compression.ZipArchiveMode]::Update)
try {
    foreach ($name in $abis) {
        $entryName = "lib/$name/libion_of_notes.so"
        $existing = $zip.GetEntry($entryName)
        if ($existing) { $existing.Delete() }
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, $libs[$name], $entryName, [System.IO.Compression.CompressionLevel]::NoCompression
        ) | Out-Null
    }
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
        $zip, (Join-Path $dexDir 'classes.dex'), 'classes.dex', [System.IO.Compression.CompressionLevel]::Optimal
    ) | Out-Null
} finally { $zip.Dispose() }

& $zipalign -f 4 $unsigned $aligned
if ($LASTEXITCODE -ne 0) { throw 'zipalign failed' }
$homeDir = if ($env:USERPROFILE) { $env:USERPROFILE } else { $HOME }
$keystore = Join-Path $homeDir '.android/debug.keystore'
if (-not (Test-Path $keystore)) {
    New-Item -ItemType Directory -Force -Path (Split-Path $keystore) | Out-Null
    & $keytool -genkeypair -v -keystore $keystore -storepass android -alias androiddebugkey -keypass android -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Android Debug,O=Android,C=US'
    if ($LASTEXITCODE -ne 0) { throw 'debug keystore creation failed' }
}
$outPath = if ([System.IO.Path]::IsPathRooted($Output)) { $Output } else { Join-Path $root $Output }
New-Item -ItemType Directory -Force -Path (Split-Path $outPath) | Out-Null
& $apksigner sign --ks $keystore --ks-pass pass:android --key-pass pass:android --out $outPath $aligned
if ($LASTEXITCODE -ne 0) { throw 'apksigner failed' }
& $apksigner verify --verbose $outPath
Write-Host "APK: $outPath"
