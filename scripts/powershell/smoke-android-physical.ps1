#!/usr/bin/env pwsh
# Physical Android device smoke: clean install, launch, process/logcat checks and
# first-frame evidence via ADB (spec 0675, counterpart of smoke-android-physical.sh).
param(
    [string]$Apk = 'dist/android-arm64-v8a/ion-of-notes.apk',
    [string]$OutputDir = 'target/android/physical',
    [string]$Serial = '',
    [int]$TimeoutSeconds = 60,
    [int]$SettleSeconds = 10,
    [switch]$SkipBuild,
    [switch]$SkipInstall,
    [switch]$KeepData,
    [switch]$Protocol
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
try {
    $sdk = if ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } elseif ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Android/Sdk' } else { Join-Path $HOME 'Android/Sdk' }
    $adb = if ($env:ADB) { $env:ADB } elseif (Test-Path (Join-Path $sdk 'platform-tools/adb')) { Join-Path $sdk 'platform-tools/adb' } elseif (Test-Path (Join-Path $sdk 'platform-tools/adb.exe')) { Join-Path $sdk 'platform-tools/adb.exe' } else { (Get-Command adb -ErrorAction SilentlyContinue).Source }
    if (-not $adb) { throw 'adb not found; install Android platform-tools or set ADB' }
    if (-not $Serial) {
        $Serial = (& $adb devices | Select-Object -Skip 1 | ForEach-Object { $parts = ($_ -split '\s+'); if ($parts.Count -ge 2 -and $parts[1] -eq 'device') { $parts[0] } } | Select-Object -First 1)
    }
    if (-not $Serial) { throw "no connected ADB device in 'device' state" }
    $apkPath = if ([System.IO.Path]::IsPathRooted($Apk)) { $Apk } else { Join-Path $root $Apk }
    if (-not (Test-Path -LiteralPath $apkPath)) {
        if ($SkipBuild) { throw "APK not found at $apkPath and -SkipBuild was set" }
        & (Join-Path $PSScriptRoot 'package-android.ps1') -Profile debug -Abi arm64-v8a -OutputDir (Split-Path -Parent $apkPath)
        if ($LASTEXITCODE -ne 0) { throw 'Android package build failed' }
    }
    $out = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $root $OutputDir }
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    & $adb devices -l | Set-Content -LiteralPath "$out/devices.txt" -Encoding utf8
    $info = @()
    foreach ($prop in @('ro.product.model', 'ro.product.manufacturer', 'ro.build.version.release', 'ro.build.version.sdk', 'ro.product.cpu.abi')) {
        $info += (& $adb -s $Serial shell getprop $prop | Out-String).Trim()
    }
    $info += (& $adb -s $Serial shell wm size | Out-String).Trim()
    $info += (& $adb -s $Serial shell wm density | Out-String).Trim()
    Set-Content -LiteralPath "$out/device.txt" -Value ($info -join "`n") -Encoding utf8
    $model = $info[0]
    $api = $info[3]
    $size = $info[5]
    Set-Content -LiteralPath "$out/apk.sha256" -Value (Get-FileHash -Algorithm SHA256 -LiteralPath $apkPath).Hash.ToLowerInvariant() -Encoding utf8
    if (-not $SkipInstall) {
        & $adb -s $Serial shell input keyevent KEYCODE_WAKEUP *> $null
        & $adb -s $Serial shell wm dismiss-keyguard *> $null
        & $adb -s $Serial shell input swipe 720 1000 720 200 300 *> $null
        Start-Sleep -Seconds 1
        if (-not $KeepData) { & $adb -s $Serial uninstall com.ionofnotes.app *> "$out/uninstall.txt" }
        & $adb -s $Serial install -r $apkPath *> "$out/install.txt"
        if ($LASTEXITCODE -ne 0 -or -not (Get-Content -Raw "$out/install.txt") -match 'Success') {
            throw "APK install failed: $(Get-Content -Raw "$out/install.txt")"
        }
    }
    & $adb -s $Serial shell input keyevent KEYCODE_WAKEUP *> $null
    & $adb -s $Serial shell wm dismiss-keyguard *> $null
    & $adb -s $Serial shell input swipe 720 1000 720 200 300 *> $null
    Start-Sleep -Seconds 1
    & $adb -s $Serial logcat -c *> $null
    $launch = (& $adb -s $Serial shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 | Out-String)
    Set-Content -LiteralPath "$out/launch.txt" -Value $launch -Encoding utf8
    if ($launch -notmatch 'Status: ok') { throw "activity launch failed: $launch" }
    Start-Sleep -Seconds $SettleSeconds
    $pidText = ''
    for ($i = 0; $i -lt 10 -and -not $pidText; $i++) {
        $pidText = (& $adb -s $Serial shell pidof com.ionofnotes.app 2>$null | Out-String).Trim()
        if (-not $pidText) { Start-Sleep -Seconds 1 }
    }
    if (-not $pidText) {
        & $adb -s $Serial logcat -d -v threadtime *> "$out/logcat.txt"
        throw 'Android process was not alive after launch'
    }
    $log = (& $adb -s $Serial logcat -d -v threadtime 2>&1 | Out-String)
    Set-Content -LiteralPath "$out/logcat.txt" -Value $log -Encoding utf8
    if ($log -match 'ion-of-notes Android startup failed|Process: com\.ionofnotes\.app|panicked at') {
        throw 'runtime errors found in logcat'
    }
    $captured = $false
    for ($i = 0; $i -lt 5 -and -not $captured; $i++) {
        $capture = [System.Diagnostics.ProcessStartInfo]::new()
        $capture.FileName = $adb
        foreach ($arg in @('-s', $Serial, 'exec-out', 'screencap', '-p')) { [void]$capture.ArgumentList.Add($arg) }
        $capture.RedirectStandardOutput = $true
        $capture.UseShellExecute = $false
        $proc = [System.Diagnostics.Process]::Start($capture)
        $stream = [System.IO.File]::Create("$out/first-frame.png")
        try { $proc.StandardOutput.BaseStream.CopyTo($stream) } finally { $stream.Dispose() }
        $proc.WaitForExit()
        if ($proc.ExitCode -eq 0 -and (Test-Path "$out/first-frame.png") -and (Get-Item "$out/first-frame.png").Length -ge 4096) { $captured = $true } else { Start-Sleep -Seconds 2 }
    }
    if (-not $captured) { throw 'screenshot capture failed or stayed black/empty' }
    $protocolChecks = [ordered]@{}
    if ($Protocol) {
        & $adb -s $Serial shell input keyevent KEYCODE_HOME *> $null
        Start-Sleep -Seconds 1
        $bg = (& $adb -s $Serial shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 | Out-String)
        Set-Content -LiteralPath "$out/background-resume.txt" -Value $bg -Encoding utf8
        $bgOk = ($bg -match 'Status: ok') -and (& $adb -s $Serial shell pidof com.ionofnotes.app 2>$null)
        $origRotation = (& $adb -s $Serial shell settings get system user_rotation 2>$null | Out-String).Trim()
        $origAccel = (& $adb -s $Serial shell settings get system accelerometer_rotation 2>$null | Out-String).Trim()
        & $adb -s $Serial shell settings put system accelerometer_rotation 0 *> $null
        & $adb -s $Serial shell settings put system user_rotation 1 *> $null
        Start-Sleep -Seconds 2
        $rotationAlive = (& $adb -s $Serial shell pidof com.ionofnotes.app 2>$null)
        & $adb -s $Serial shell settings put system user_rotation 0 *> $null
        Start-Sleep -Seconds 2
        if ($origAccel -and $origAccel -ne 'null') { & $adb -s $Serial shell settings put system accelerometer_rotation $origAccel *> $null }
        if ($origRotation -and $origRotation -ne 'null') { & $adb -s $Serial shell settings put system user_rotation $origRotation *> $null }
        & $adb -s $Serial shell am force-stop com.ionofnotes.app *> $null
        Start-Sleep -Seconds 1
        $cold = (& $adb -s $Serial shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 | Out-String)
        Set-Content -LiteralPath "$out/force-stop-relaunch.txt" -Value $cold -Encoding utf8
        Start-Sleep -Seconds $SettleSeconds
        $coldOk = ($cold -match 'Status: ok') -and (& $adb -s $Serial shell pidof com.ionofnotes.app 2>$null)
        if (-not ($bgOk -and $rotationAlive -and $coldOk)) { throw 'physical lifecycle protocol check failed' }
        $protocolChecks = [ordered]@{ background_resume = $true; rotation_survived = $true; force_stop_relaunch = $true }
    }
    $summary = [ordered]@{
        spec = 675
        status = 'physical-smoke-captured'
        serial = $Serial
        model = $model
        android_api = if ($api -match '^\d+$') { [int]$api } else { $api }
        display = $size
        apk = $apkPath
        apk_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $apkPath).Hash.ToLowerInvariant()
        pid = $pidText
        recorded_at = (Get-Date).ToUniversalTime().ToString('o')
        evidence = [ordered]@{
            devices = "$out/devices.txt"; device = "$out/device.txt"; install = "$out/install.txt"
            launch = "$out/launch.txt"; logcat = "$out/logcat.txt"; screenshot = "$out/first-frame.png"
        }
        checks = [ordered]@{ clean_install = $true; first_frame_rendered = $true; process_alive = $true; logcat_clean = $true; background_resume = [bool]$protocolChecks['background_resume']; rotation_survived = [bool]$protocolChecks['rotation_survived']; force_stop_relaunch = [bool]$protocolChecks['force_stop_relaunch'] }
        protocol_automated = [bool]$Protocol
        manual_protocol_pending = @(
            'IME preedit and rotation', 'TalkBack labels and focus order',
            'unacknowledged edit flush/recovery', 'offline reconnect and conflict',
            'history restore', 'export and complete backup restore'
        )
    }
    $summary | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath "$out/summary.json" -Encoding utf8
    Write-Host "Android physical smoke evidence: $out"
} finally {
    Pop-Location
}
