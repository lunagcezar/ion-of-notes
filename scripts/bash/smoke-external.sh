#!/usr/bin/env bash
# Opt-in PostgreSQL + Redis smoke test (spec-137, parity with PowerShell).
# Starts disposable containers, runs opt-in integration tests, then builds and
# probes the external-feature server image. Requires Docker.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
pg_port=15432
redis_port=16379
timeout=60
while [ $# -gt 0 ]; do
    case "$1" in
        --postgres-port|-PostgresPort) pg_port="$2"; shift 2 ;;
        --redis-port|-RedisPort) redis_port="$2"; shift 2 ;;
        --timeout|-TimeoutSec) timeout="$2"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
cd "$root"
suffix="$(python3 -c 'import uuid; print(uuid.uuid4().hex[:8])')"
postgres="ion-smoke-pg-$suffix"
redis="ion-smoke-redis-$suffix"
server="ion-smoke-server-$suffix"
network="ion-smoke-net-$suffix"
image="ion-of-notes-server:smoke-$suffix"
password="smoke-password"
database="ion_smoke"
cleanup() {
    docker rm -f "$server" "$postgres" "$redis" >/dev/null 2>&1 || true
    docker network rm "$network" >/dev/null 2>&1 || true
    docker image rm "$image" >/dev/null 2>&1 || true
}
trap cleanup EXIT
fail() { echo "EXTERNAL SMOKE FAILED: $*" >&2; exit 1; }
wait_container() {
    local name="$1" seconds="$2"; shift 2
    local end=$(( $(date +%s) + seconds ))
    while [ "$(date +%s)" -lt "$end" ]; do
        if docker exec "$name" "$@" >/dev/null 2>&1; then return 0; fi
        sleep 0.5
    done
    fail "$name did not become ready"
}
docker network create "$network" >/dev/null || fail "could not create the isolated network"
docker run -d --name "$postgres" --network "$network" -e POSTGRES_PASSWORD="$password" -e POSTGRES_DB="$database" \
    -p "127.0.0.1:${pg_port}:5432" postgres:16-alpine >/dev/null || fail "could not start PostgreSQL"
docker run -d --name "$redis" --network "$network" -p "127.0.0.1:${redis_port}:6379" redis:7-alpine >/dev/null || fail "could not start Redis"
wait_container "$postgres" "$timeout" pg_isready -U postgres
wait_container "$redis" "$timeout" redis-cli ping
export ION_OF_NOTES_POSTGRES_TEST_URL="postgres://postgres:${password}@127.0.0.1:${pg_port}/${database}"
export ION_OF_NOTES_REDIS_TEST_URL="redis://127.0.0.1:${redis_port}"
export ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1
export ION_OF_NOTES_REQUIRE_REDIS_TESTS=1
cargo test --no-default-features --features postgres,redis \
    --test postgres_store --test redis_limits --test multi_node_postgres -- --test-threads=1 || fail "integration tests failed"
docker build --build-arg ION_SERVER_FEATURES=external -t "$image" . || fail "external server image did not build"
docker run -d --name "$server" --network "$network" \
    -e "ION_OF_NOTES_POSTGRES_URL=postgres://postgres:${password}@${postgres}:5432/${database}" \
    -e "ION_OF_NOTES_REDIS_URL=redis://${redis}:6379" \
    -e "ION_OF_NOTES_OWNER_PASSWORD=$password" "$image" --serve 0.0.0.0:8787 >/dev/null || fail "could not start the external server image"
wait_container "$server" "$timeout" curl -fsS http://127.0.0.1:8787/ready || fail "external server image did not become ready"
echo "External PostgreSQL/Redis smoke passed."
