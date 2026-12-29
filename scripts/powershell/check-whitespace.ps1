# Check trailing whitespace and leftover conflict markers in changes since a
# committed base (spec 549). The working tree, index and committed range from
# the merge base are all included; untracked files are not.
param(
    [string]$Root = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)),
    [string]$Base = ""
)

$ErrorActionPreference = "Stop"
Push-Location $Root
try {
    $git = Get-Command git -ErrorAction SilentlyContinue
    if (-not $git) {
        Write-Host "git is not available; skipping whitespace check."
        exit 0
    }
    if (-not (Test-Path .git) -and -not (git rev-parse --is-inside-work-tree 2>$null)) {
        Write-Host "not inside a git checkout; skipping whitespace check."
        exit 0
    }

    $resolved = ""
    if ($Base) {
        $resolved = $Base
    } elseif ($env:ION_OF_NOTES_WHITESPACE_BASE) {
        $resolved = $env:ION_OF_NOTES_WHITESPACE_BASE
    } else {
        foreach ($candidate in @("origin/main", "origin/master", "upstream/main")) {
            $exists = & git rev-parse --verify --quiet $candidate 2>$null
            if ($LASTEXITCODE -ne 0 -or -not $exists) {
                continue
            }
            $mergeBase = & git merge-base HEAD $candidate 2>$null
            if ($LASTEXITCODE -eq 0 -and $mergeBase) {
                $resolved = $mergeBase.Trim()
                break
            }
        }
        if (-not $resolved) {
            & git rev-parse --verify --quiet "HEAD^" 2>$null | Out-Null
            if ($LASTEXITCODE -eq 0) {
                $resolved = "HEAD^"
            }
        }
    }

    if (-not $resolved) {
        Write-Host "No committed base range resolved; checking the working tree only."
        $output = & git diff --check 2>&1
        $code = $LASTEXITCODE
        $staged = & git diff --cached --check 2>&1
        $stagedCode = $LASTEXITCODE
        if ($output) { $output | ForEach-Object { Write-Host $_ } }
        if ($staged) { $staged | ForEach-Object { Write-Host $_ } }
        if ($code -ne 0 -or $stagedCode -ne 0) {
            Write-Host "Whitespace check failed."
            exit 1
        }
        Write-Host "Whitespace check passed (working tree only)."
        exit 0
    }

    Write-Host "== git diff --check $resolved =="
    $output = & git diff --check $resolved 2>&1
    $code = $LASTEXITCODE
    if ($output) { $output | ForEach-Object { Write-Host $_ } }
    if ($code -ne 0) {
        Write-Host ("Whitespace check failed against {0}. Fix trailing whitespace or conflict markers before committing." -f $resolved)
        exit 1
    }
    Write-Host "Whitespace check passed."
    exit 0
} finally {
    Pop-Location
}
