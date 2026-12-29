# Run the core suite without the desktop stack, then the UI test crates with it.
# Full cargo output is always retained under target/gate-logs so a failed gate
# keeps its diagnostics even when the console output is truncated or the
# process is interrupted (spec 549).
param(
    [string]$Root = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)),
    [switch]$VerboseOutput
)

$ErrorActionPreference = "Stop"
Push-Location $Root
try {
    # Core tests build without eframe/egui/wgpu; the four UI crates need the
    # default-on `desktop` feature. No `-j` or CARGO_INCREMENTAL override is
    # used: Cargo keeps its default parallelism and incremental compilation.
    $passes = @(
        @{
            Name = "core"
            Args = @("test", "--all-targets", "--no-default-features")
        },
        @{
            Name = "desktop"
            Args = @(
                "test", "--features", "desktop",
                "--test", "ui",
                "--test", "fidelity",
                "--test", "ui_crdt",
                "--test", "screenshot"
            )
        }
    )

    $logDir = Join-Path $Root "target/gate-logs"
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null

    $total = 0
    foreach ($pass in $passes) {
        $name = $pass.Name
        $logPath = Join-Path $logDir ("test-{0}.log" -f $name)
        Write-Host ("== cargo " + ($pass.Args -join " ") + " ==")
        Write-Host ("log: {0}" -f $logPath)
        $previous = $ErrorActionPreference
        # Native stderr becomes an error record when redirected; keep the
        # native command from throwing before we capture its full output.
        $ErrorActionPreference = "Continue"
        try {
            $output = & cargo @($pass.Args) 2>&1
            $exitCode = $LASTEXITCODE
        } catch {
            $output = @("cargo test invocation raised: $($_.Exception.Message)")
            $exitCode = 1
        } finally {
            $ErrorActionPreference = $previous
        }
        $output | Set-Content -Path $logPath -Encoding utf8
        if ($exitCode -ne 0 -or $VerboseOutput) {
            $output | ForEach-Object { Write-Host $_ }
        }
        if ($exitCode -ne 0) {
            Write-Host ("cargo test ({0}) failed with exit code {1}; full output is in {2}" -f $name, $exitCode, $logPath)
            exit $exitCode
        }

        $passed = 0
        foreach ($line in $output) {
            if ($line -match 'test result: ok\. (\d+) passed') {
                $passed += [int]$Matches[1]
            }
        }
        $total += $passed
        Write-Host ("{0} pass: {1} passed" -f $name, $passed)
        Add-Content -Path $logPath -Value ("{0} pass: {1} passed" -f $name, $passed) -Encoding utf8
        Add-Content -Path $logPath -Value ("full output also saved to {0}" -f $logPath) -Encoding utf8
    }

    Write-Host "cargo test: $total passed (core + desktop)"
    exit 0
} finally {
    Pop-Location
}
