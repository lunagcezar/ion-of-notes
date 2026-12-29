#!/usr/bin/env pwsh
# Linux + Android multi-node rehearsal over PostgreSQL/Redis (spec 0677,
# counterpart of scripts/bash/smoke-android-node.sh; shared Python engine).
param(
    [string]$Serial = '',
    [string]$Profile = 'debug',
    [string]$Output = 'target/android-node',
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$arguments = @((Join-Path $root 'scripts/smoke_android_node.py'), '--profile', $Profile, '--output', $Output)
if ($Serial) { $arguments += @('--serial', $Serial) }
if ($SkipBuild) { $arguments += '--skip-build' }
if (Get-Command py -ErrorAction SilentlyContinue) {
    & py -3 @arguments
} else {
    & python3 @arguments
}
exit $LASTEXITCODE
