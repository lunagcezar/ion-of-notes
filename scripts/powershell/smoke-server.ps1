# Runtime smoke test for the headless server binary (spec-067).
#
# Builds the server-only binary, starts it on a free loopback port with a
# temporary SQLite database, checks the operational endpoints, writes and reads
# a page through the API, then restarts with the same database and a fresh
# authenticated session. It always stops the process and removes its temp directory.

param(
    [string]$Bind = "127.0.0.1",
    [int]$Port = 0,
    [int]$TimeoutSec = 45,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$process = $null
$tempRoot = [System.IO.Path]::GetTempPath()
$temp = Join-Path $tempRoot ("ion-smoke-" + [guid]::NewGuid().ToString("N"))
$oldPassword = $env:ION_OF_NOTES_OWNER_PASSWORD
$oldPort = $env:ION_OF_NOTES_PORT
$oldBind = $env:ION_OF_NOTES_BIND

function Fail([string]$message) {
    Write-Host "SMOKE FAILED: $message" -ForegroundColor Red
    exit 1
}

function Wait-Http([string]$url, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -UseBasicParsing -Uri $url -TimeoutSec 3
            if ($response.StatusCode -ge 200 -and $response.StatusCode -lt 300) {
                return $response
            }
        } catch {
            Start-Sleep -Milliseconds 250
        }
    }
    return $null
}

function Start-SmokeServer([string]$binary, [string]$address, [string]$database) {
    $launch = [System.Diagnostics.ProcessStartInfo]::new($binary)
    $launch.UseShellExecute = $false
    $launch.CreateNoWindow = $true
    foreach ($argument in @("--serve", $address, "--database", $database)) {
        $launch.ArgumentList.Add($argument)
    }
    return [System.Diagnostics.Process]::Start($launch)
}

function Stop-SmokeServer([System.Diagnostics.Process]$server) {
    if ($null -ne $server -and -not $server.HasExited) {
        $server.Kill()
        if (-not $server.WaitForExit(5000)) { throw "Smoke server did not stop" }
    }
}

function Open-SmokeSession([string]$base) {
    $headers = @{ "ion-of-notes-version" = "2026-11-08" }
    $credentials = @{
        email = "owner@workspace.local"
        password = $env:ION_OF_NOTES_OWNER_PASSWORD
    } | ConvertTo-Json
    $response = Invoke-RestMethod -Method Post -Uri "$base/api/v2/auth/login" `
        -ContentType "application/json" -Headers $headers -Body $credentials
    if (-not $response.data.token) { throw "Login did not return a session" }
    $headers["Authorization"] = "Bearer $($response.data.token)"
    return $headers
}

try {
    New-Item -ItemType Directory -Force -Path $temp | Out-Null
    if (-not $SkipBuild) {
        Write-Host "== build headless server =="
        & cargo build --release --locked --no-default-features --bin ion-of-notes-server
        if ($LASTEXITCODE -ne 0) { Fail "cargo build failed" }
    }
    $binary = Join-Path $root "target/release/ion-of-notes-server.exe"
    if (-not (Test-Path $binary)) { $binary = Join-Path $root "target/release/ion-of-notes-server" }
    if (-not (Test-Path $binary)) { Fail "server binary not found; run without -SkipBuild" }

    if ($Port -eq 0) {
        $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $probe.Start()
        $Port = ([System.Net.IPEndPoint]$probe.LocalEndpoint).Port
        $probe.Stop()
    }
    $base = "http://${Bind}:${Port}"
    $database = Join-Path $temp "smoke.sqlite3"
    $env:ION_OF_NOTES_OWNER_PASSWORD = "smoke-owner-password"
    $env:ION_OF_NOTES_PORT = "$Port"
    $env:ION_OF_NOTES_BIND = $Bind

    Write-Host "== start server on $base =="
    $process = Start-SmokeServer $binary "${Bind}:${Port}" $database
    $health = Wait-Http "$base/health" $TimeoutSec
    if ($null -eq $health) { Fail "server did not answer /health" }

    $ready = Wait-Http "$base/ready" $TimeoutSec
    if ($null -eq $ready) { Fail "server did not answer /ready" }
    if ($ready.Content -notmatch "ready") { Fail "/ready body did not contain ready" }

    $metrics = Invoke-WebRequest -UseBasicParsing -Uri "$base/metrics"
    if ($metrics.Content -notmatch "ion_of_notes_up 1") { Fail "/metrics missing ion_of_notes_up" }

    $headers = Open-SmokeSession $base
    $workspace = Invoke-RestMethod -Uri "$base/api/v2/workspace" -Headers $headers
    if ($null -eq $workspace.data) { Fail "v2 workspace response has no data" }

    Write-Host "== create and read a page =="
    $draft = @{ title = "Smoke page"; icon = ""; parent = $null } | ConvertTo-Json
    $created = Invoke-RestMethod -Method Post -Uri "$base/api/pages" -ContentType "application/json" -Headers $headers -Body $draft
    if ($null -eq $created.data.id) { Fail "page create response has no id" }
    $pageUrl = "$base/api/pages/$($created.data.id)"
    $page = Invoke-RestMethod -Uri $pageUrl -Headers $headers
    if ($page.data.title -ne "Smoke page") { Fail "page read did not return the created title" }

    Write-Host "== restart server and authenticate a fresh session =="
    Stop-SmokeServer $process
    $process = Start-SmokeServer $binary "${Bind}:${Port}" $database
    if ($null -eq (Wait-Http "$base/ready" $TimeoutSec)) { Fail "restarted server did not become ready" }
    $freshHeaders = Open-SmokeSession $base
    if ($freshHeaders["Authorization"] -eq $headers["Authorization"]) { Fail "restart did not issue a fresh session" }
    $restored = Invoke-RestMethod -Uri $pageUrl -Headers $freshHeaders
    if ($restored.data.title -ne $page.data.title) { Fail "page did not survive restart" }

    Write-Host "SMOKE PASSED: $base" -ForegroundColor Green
    exit 0
} catch {
    Fail $_.Exception.Message
} finally {
    try { Stop-SmokeServer $process } catch { Write-Warning $_.Exception.Message }
    $env:ION_OF_NOTES_OWNER_PASSWORD = $oldPassword
    $env:ION_OF_NOTES_PORT = $oldPort
    $env:ION_OF_NOTES_BIND = $oldBind
    $resolved = Resolve-Path -LiteralPath $temp -ErrorAction SilentlyContinue
    if ($null -ne $resolved -and
        [System.IO.Path]::GetDirectoryName($resolved.Path) -eq [System.IO.Path]::TrimEndingDirectorySeparator($tempRoot)) {
        Remove-Item -LiteralPath $resolved.Path -Recurse -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
