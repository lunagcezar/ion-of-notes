#!/usr/bin/env pwsh
# Package the Linux client and server binaries (spec 0673; transactional
# staging and manifest identity in specs 0685/0686).
param(
    [ValidateSet('release', 'debug')][string]$Profile = 'release',
    [string]$OutputDir = 'dist/linux-x86_64',
    [switch]$SkipBuild,
    [switch]$DockerServer,
    [string]$TestedSha256 = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$stage = $null
$archiveTmp = $null
try {
    $out = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $root $OutputDir }
    $triple = ((& rustc -vV) | Where-Object { $_ -match '^host: ' }) -replace '^host: ', ''
    $flags = @()
    if ($Profile -eq 'release') { $flags += '--release' }
    $features = 'native-tray,postgres,redis'
    if (-not $SkipBuild) {
        Write-Host "== build Linux client ($Profile) =="
        & cargo build --locked @flags --bin ion-of-notes
        if ($LASTEXITCODE -ne 0) { throw 'Linux client build failed' }
        Write-Host "== build Linux server ($Profile) =="
        & cargo build --locked @flags --no-default-features --features $features --bin ion-of-notes-server
        if ($LASTEXITCODE -ne 0) { throw 'Linux server build failed' }
    }
    $client = Join-Path $root "target/$Profile/ion-of-notes"
    $server = Join-Path $root "target/$Profile/ion-of-notes-server"
    if (-not (Test-Path -LiteralPath $client)) { throw "missing client binary: $client" }
    if (-not $DockerServer -and -not (Test-Path -LiteralPath $server)) { throw "missing server binary: $server" }
    $stage = "$out.stage.$PID"
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    New-Item -ItemType Directory -Force -Path "$stage/bin", "$stage/share/ion-of-notes/vendor", "$stage/share/licenses/ion-of-notes" | Out-Null
    Copy-Item -LiteralPath $client -Destination "$stage/bin/ion-of-notes"
    if (-not $IsWindows) { & chmod 755 "$stage/bin/ion-of-notes" }
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination "$stage/share/licenses/ion-of-notes/LICENSE"
    Copy-Item -LiteralPath (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination "$stage/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
    Copy-Item -LiteralPath (Join-Path $root 'vendor/dictionaries') -Destination "$stage/share/ion-of-notes/vendor/dictionaries" -Recurse
    if (-not $DockerServer) {
        Copy-Item -LiteralPath $server -Destination "$stage/bin/ion-of-notes-server"
        if (-not $IsWindows) { & chmod 755 "$stage/bin/ion-of-notes-server" }
    } else {
        $image = "ion-of-notes-server:package-$Profile"
        & docker build --build-arg ION_SERVER_FEATURES=external -t $image .
        if ($LASTEXITCODE -ne 0) { throw 'docker build failed' }
        & docker save -o "$stage/ion-of-notes-server-docker.tar" $image
        if ($LASTEXITCODE -ne 0) { throw 'docker save failed' }
        Set-Content -LiteralPath "$stage/ion-of-notes-server-docker.txt" -Value $image -Encoding utf8
    }
    $toml = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
    $version = [regex]::Match($toml, '(?m)^version = "([^"]+)"').Groups[1].Value
    if (-not $TestedSha256 -and $env:ION_OF_NOTES_TESTED_SHA256) { $TestedSha256 = $env:ION_OF_NOTES_TESTED_SHA256 }
    $serverMode = if ($DockerServer) { 'docker' } else { 'native' }
    & python3 (Join-Path $root 'scripts/package_manifest.py') write --root $root --out $stage `
        --platform linux --version $version --profile $Profile --target $triple `
        --features $features --server-mode $serverMode --tested-sha256 $TestedSha256
    if ($LASTEXITCODE -ne 0) { throw 'manifest generation failed' }
    # manifest.json and SHA256SUMS are written by scripts/package_manifest.py.
    $dist = if ($env:ION_OF_NOTES_DIST_DIR) { $env:ION_OF_NOTES_DIST_DIR } else { Join-Path $root 'dist' }
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $archive = Join-Path $dist "ion-of-notes-$version-$triple-$Profile.tar.gz"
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
} finally {
    if ($stage -and (Test-Path -LiteralPath $stage)) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }
    if ($archiveTmp -and (Test-Path -LiteralPath $archiveTmp)) { Remove-Item -LiteralPath $archiveTmp -Force -ErrorAction SilentlyContinue }
    Pop-Location
}
