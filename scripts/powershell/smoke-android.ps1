#!/usr/bin/env pwsh
# Launch the Android tablet APK in a headless emulator and capture smoke evidence (spec-396).
# Requires an installed SDK system image and a working emulator/hypervisor.
param(
    [string]$Avd = 'ion-of-notes-smoke',
    [string]$Apk = 'target/android/ion-of-notes.apk',
    [int]$TimeoutSeconds = 120,
    [int]$SettleSeconds = 12,
    [int]$Port = 5556,
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$sdk = $env:ANDROID_SDK_ROOT
if (-not $sdk) { $sdk = $env:ANDROID_HOME }
if (-not $sdk) { if ($env:LOCALAPPDATA) { $sdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk' } else { $sdk = Join-Path $HOME 'Android/Sdk' } }
if (-not (Test-Path $sdk)) { throw "Android SDK not found at $sdk" }
$adb = Join-Path $sdk (if ($IsWindows) { 'platform-tools/adb.exe' } else { 'platform-tools/adb' })
$emulator = Join-Path $sdk (if ($IsWindows) { 'emulator/emulator.exe' } else { 'emulator/emulator' })
if (-not (Test-Path $adb)) { throw "adb not found at $adb" }
if (-not (Test-Path $emulator)) { throw "Android emulator not found at $emulator" }
$toolRoot = Join-Path $sdk 'cmdline-tools'
$avdManager = Get-ChildItem $toolRoot -Recurse -Filter 'avdmanager.bat' -ErrorAction SilentlyContinue |
    Select-Object -First 1 -ExpandProperty FullName
if (-not $avdManager) { throw "avdmanager.bat not found under $toolRoot" }
$serial = "emulator-$Port"

$out = if ([System.IO.Path]::IsPathRooted($Apk)) { $Apk } else { Join-Path $root $Apk }
if (-not (Test-Path $out)) {
    if ($SkipBuild) { throw "APK not found at $out and -SkipBuild was set" }
    & (Join-Path $PSScriptRoot 'build-android.ps1') -Abi x86_64 -Output $out
    if ($LASTEXITCODE -ne 0) { throw 'Android APK build failed' }
}

$existingAvds = @(& $avdManager list avd -c 2>$null | ForEach-Object { $_.Trim() } | Where-Object { $_ })
if ($existingAvds -notcontains $Avd) {
    $imagesRoot = Join-Path $sdk 'system-images'
    $images = if (Test-Path $imagesRoot) {
        Get-ChildItem $imagesRoot -Recurse -Directory -Depth 2 |
            Where-Object { $_.Name -match '^(x86_64|arm64-v8a)$' } |
            Sort-Object FullName
    } else { @() }
    if (-not $images -or $images.Count -eq 0) {
        throw "No Android system image is installed. Install one with sdkmanager (for example 'system-images;android-35;google_apis;x86_64') before running emulator smoke. Create an AVD named '$Avd' afterward."
    }
    $imageDir = $images[-1]
    $relative = $imageDir.FullName.Substring($imagesRoot.Length).TrimStart('\', '/')
    $imageId = 'system-images;' + ($relative -replace '[\\/]', ';')
    Write-Host "Creating AVD $Avd from $imageId"
    'no' | & $avdManager create avd -n $Avd -k $imageId --force
    if ($LASTEXITCODE -ne 0) { throw "avdmanager could not create AVD $Avd" }
}

$evidence = Join-Path $root 'target/android/smoke'
New-Item -ItemType Directory -Force -Path $evidence | Out-Null
$emulatorLog = Join-Path $evidence 'emulator.log'
$emulatorErr = Join-Path $evidence 'emulator.err.log'
$logcat = Join-Path $evidence 'logcat.txt'
$screenshot = Join-Path $evidence 'first-frame.png'
$summaryPath = Join-Path $evidence 'summary.json'
$launchPath = Join-Path $evidence 'launch.txt'
$emulatorProcess = $null
$smoke = [ordered]@{
    spec = 396
    avd = $Avd
    serial = $serial
    apk = $out
    apk_sha256 = (Get-FileHash -Algorithm SHA256 $out).Hash.ToLowerInvariant()
    started_at = (Get-Date).ToUniversalTime().ToString('o')
    screenshot = $screenshot
    logcat = $logcat
    emulator_log = $emulatorLog
    status = 'starting'
}

try {
    $args = @(
        '-avd', $Avd,
        '-port', "$Port",
        '-no-window',
        '-no-audio',
        '-no-boot-anim',
        '-no-snapshot',
        '-wipe-data',
        '-gpu', 'swiftshader_indirect'
    )
    Write-Host "Starting emulator $Avd on $serial"
    $emulatorProcess = Start-Process -FilePath $emulator -ArgumentList $args -PassThru `
        -RedirectStandardOutput $emulatorLog -RedirectStandardError $emulatorErr
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ($true) {
        if ($emulatorProcess.HasExited) {
            $tail = if (Test-Path $emulatorErr) { Get-Content $emulatorErr -Tail 20 | Out-String } else { '' }
            throw "emulator exited before boot (code $($emulatorProcess.ExitCode)): $tail"
        }
        $devices = & $adb devices 2>$null | Select-String -SimpleMatch $serial
        if ($devices) { break }
        if ((Get-Date) -gt $deadline) { throw "emulator $serial did not appear within $TimeoutSeconds seconds" }
        Start-Sleep -Milliseconds 500
    }
    & $adb -s $serial wait-for-device
    while ($true) {
        $boot = (& $adb -s $serial shell getprop sys.boot_completed 2>$null | Out-String).Trim()
        $pmReady = (& $adb -s $serial shell pm path android 2>$null | Out-String).Trim()
        if ($boot -eq '1' -and $pmReady -match 'package:') { break }
        if ($emulatorProcess.HasExited) { throw 'emulator exited during boot' }
        if ((Get-Date) -gt $deadline) { throw "emulator $serial did not finish booting within $TimeoutSeconds seconds" }
        Start-Sleep -Seconds 1
    }
    $install = & $adb -s $serial install -r $out 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -or $install -notmatch 'Success') { throw "APK install failed: $install" }
    $launch = & $adb -s $serial shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 | Out-String
    Set-Content -Path $launchPath -Value $launch -Encoding utf8
    if ($LASTEXITCODE -ne 0 -or $launch -notmatch 'Status: ok') { throw "Activity launch failed: $launch" }
    Start-Sleep -Seconds $SettleSeconds
    $pidText = ''
    for ($attempt = 0; $attempt -lt 5 -and -not $pidText; $attempt++) {
        $pidText = (& $adb -s $serial shell pidof com.ionofnotes.app 2>$null | Out-String).Trim()
        if (-not $pidText) { Start-Sleep -Seconds 2 }
    }
    if (-not $pidText) {
        $logs = (& $adb -s $serial logcat -d -v threadtime 2>&1 | Out-String)
        Set-Content -Path $logcat -Value $logs -Encoding utf8
        throw 'The Android process was not alive after launch; inspect logcat.txt'
    }
    $logText = $null
    for ($attempt = 0; $attempt -lt 5 -and $null -eq $logText; $attempt++) {
        $candidate = (& $adb -s $serial logcat -d -v threadtime 2>&1 | Out-String)
        if ($candidate -match 'ionofnotes\.app|ion-of-notes Android|Displayed com\.ionofnotes') {
            $logText = $candidate
        } else {
            & $adb -s $serial wait-for-device | Out-Null
            Start-Sleep -Seconds 2
        }
    }
    if ($null -eq $logText) {
        throw 'Could not collect Android logcat evidence for ion-of-notes'
    }
    Set-Content -Path $logcat -Value $logText -Encoding utf8
    if ($logText -match 'ion-of-notes Android startup failed|Process: com\.ionofnotes\.app|panicked at') {
        throw 'Android runtime errors were found for ion-of-notes; inspect logcat.txt'
    }
    $captured = $false
    for ($attempt = 0; $attempt -lt 5 -and -not $captured; $attempt++) {
        & $adb -s $serial wait-for-device | Out-Null
        $capture = [System.Diagnostics.ProcessStartInfo]::new()
        $capture.FileName = $adb
        foreach ($arg in @('-s', $serial, 'exec-out', 'screencap', '-p')) {
            [void]$capture.ArgumentList.Add($arg)
        }
        $capture.RedirectStandardOutput = $true
        $capture.UseShellExecute = $false
        $captureProcess = [System.Diagnostics.Process]::Start($capture)
        $stream = [System.IO.File]::Create($screenshot)
        try { $captureProcess.StandardOutput.BaseStream.CopyTo($stream) }
        finally { $stream.Dispose() }
        $captureProcess.WaitForExit()
        if ($captureProcess.ExitCode -eq 0 -and (Test-Path $screenshot) -and (Get-Item $screenshot).Length -ge 1024) {
            $captured = $true
        } else {
            Start-Sleep -Seconds 2
        }
    }
    if (-not $captured) {
        throw 'Emulator screenshot capture failed or produced an empty image'
    }
    $smoke.status = 'runtime-smoke-captured'
    $smoke.pid = $pidText
    $smoke.finished_at = (Get-Date).ToUniversalTime().ToString('o')
    $smoke | ConvertTo-Json -Depth 4 | Set-Content -Path $summaryPath -Encoding utf8
    Write-Host "Android smoke evidence: $evidence"
} catch {
    $smoke.status = 'failed'
    $smoke.error = $_.Exception.Message
    $smoke.finished_at = (Get-Date).ToUniversalTime().ToString('o')
    $smoke | ConvertTo-Json -Depth 4 | Set-Content -Path $summaryPath -Encoding utf8
    throw
} finally {
    if ($emulatorProcess -and -not $emulatorProcess.HasExited) {
        & $adb -s $serial emu kill 2>$null | Out-Null
        Start-Sleep -Seconds 1
        if (-not $emulatorProcess.HasExited) { Stop-Process -Id $emulatorProcess.Id -Force -ErrorAction SilentlyContinue }
    }
}
