# Opt-in PostgreSQL + Redis smoke test (spec-137).
#
# Starts disposable PostgreSQL and Redis containers, waits for readiness, runs
# the opt-in integration tests against them and removes the containers again.
# Requires Docker. Nothing is written to the repository or to a host volume.

param(
    [int]$PostgresPort = 15432,
    [int]$RedisPort = 16379,
    [int]$TimeoutSec = 60
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$suffix = [guid]::NewGuid().ToString("N").Substring(0, 8)
$postgres = "ion-smoke-pg-$suffix"
$redis = "ion-smoke-redis-$suffix"
$server = "ion-smoke-server-$suffix"
$network = "ion-smoke-net-$suffix"
$image = "ion-of-notes-server:smoke-$suffix"
$password = "smoke-password"
$database = "ion_smoke"

function Fail([string]$message) {
    Write-Host "EXTERNAL SMOKE FAILED: $message" -ForegroundColor Red
    exit 1
}

function Wait-Container([string]$name, [string]$command, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        docker exec $name $command.Split(" ") 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) { return }
        Start-Sleep -Milliseconds 500
    }
    Fail "$name did not become ready"
}

try {
    docker network create $network | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not create the isolated network" }

    docker run -d --name $postgres --network $network `
        -e POSTGRES_PASSWORD=$password `
        -e POSTGRES_DB=$database `
        -p "127.0.0.1:${PostgresPort}:5432" `
        postgres:16-alpine | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not start PostgreSQL" }

    docker run -d --name $redis --network $network -p "127.0.0.1:${RedisPort}:6379" redis:7-alpine | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not start Redis" }

    Wait-Container $postgres "pg_isready -U postgres" $TimeoutSec
    Wait-Container $redis "redis-cli ping" $TimeoutSec

    $env:ION_OF_NOTES_POSTGRES_TEST_URL =
        "postgres://postgres:${password}@127.0.0.1:${PostgresPort}/${database}"
    $env:ION_OF_NOTES_REDIS_TEST_URL = "redis://127.0.0.1:${RedisPort}"
    $env:ION_OF_NOTES_REQUIRE_POSTGRES_TESTS = "1"
    $env:ION_OF_NOTES_REQUIRE_REDIS_TESTS = "1"

    cargo test --no-default-features --features postgres,redis `
        --test postgres_store --test redis_limits --test multi_node_postgres `
        -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { Fail "integration tests failed" }

    docker build --build-arg ION_SERVER_FEATURES=external -t $image .
    if ($LASTEXITCODE -ne 0) { Fail "external server image did not build" }
    docker run -d --name $server --network $network `
        -e "ION_OF_NOTES_POSTGRES_URL=postgres://postgres:${password}@${postgres}:5432/${database}" `
        -e "ION_OF_NOTES_REDIS_URL=redis://${redis}:6379" `
        -e "ION_OF_NOTES_OWNER_PASSWORD=$password" $image `
        --serve 0.0.0.0:8787 | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not start the external server image" }
    Wait-Container $server "curl -fsS http://127.0.0.1:8787/ready" $TimeoutSec

    Write-Host "External PostgreSQL/Redis smoke passed." -ForegroundColor Green
}
finally {
    docker rm -f $server $postgres $redis 2>$null | Out-Null
    docker network rm $network 2>$null | Out-Null
    docker image rm $image 2>$null | Out-Null
    Pop-Location
}
