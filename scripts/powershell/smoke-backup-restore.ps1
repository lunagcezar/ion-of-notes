# Run the complete Docker recovery rehearsal (spec-383).
param(
    [string]$Image = "ion-of-notes-server:local",
    [int]$Port = 0,
    [int]$TimeoutSec = 120,
    [switch]$SkipBuild
)

$scriptPath = Join-Path $PSScriptRoot "../smoke_backup_restore.py"
$arguments = @($scriptPath, $Image, "--port", "$Port", "--timeout", "$TimeoutSec")
if ($SkipBuild) { $arguments += "--skip-build" }
if (Get-Command py -ErrorAction SilentlyContinue) {
    & py -3 @arguments
} else {
    & python3 @arguments
}
exit $LASTEXITCODE
