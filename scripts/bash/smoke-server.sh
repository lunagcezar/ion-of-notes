#!/usr/bin/env bash
# Runtime smoke test for the headless server binary (spec-067, parity with PowerShell).
# Builds the server-only binary, starts it on a free loopback port with a
# temporary SQLite database, checks operational endpoints, writes/reads a page,
# then restarts with the same database and a fresh authenticated session.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
bind="127.0.0.1"
port=0
timeout=45
skip_build=0
while [ $# -gt 0 ]; do
    case "$1" in
        --bind|-Bind) bind="$2"; shift 2 ;;
        --port|-Port) port="$2"; shift 2 ;;
        --timeout|-TimeoutSec) timeout="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
cd "$root"
temp="$(mktemp -d "${TMPDIR:-/tmp}/ion-smoke-XXXXXX")"
pid=""
cleanup() {
    if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf -- "$temp"
}
trap cleanup EXIT
fail() { echo "SMOKE FAILED: $*" >&2; exit 1; }
wait_http() {
    local url="$1" seconds="$2" end
    end=$(( $(date +%s) + seconds ))
    while [ "$(date +%s)" -lt "$end" ]; do
        if curl -fsS --max-time 3 "$url" >"$temp/response" 2>/dev/null; then return 0; fi
        sleep 0.25
    done
    return 1
}
start_server() {
    local binary="$1" address="$2" database="$3"
    "$binary" --serve "$address" --database "$database" >"$temp/server.log" 2>&1 &
    pid=$!
}
stop_server() {
    if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
        kill "$pid" 2>/dev/null || true
        for _ in $(seq 1 50); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
        kill -9 "$pid" 2>/dev/null || true
    fi
    wait "$pid" 2>/dev/null || true
    pid=""
}
if [ "$skip_build" -eq 0 ]; then
    echo "== build headless server =="
    cargo build --release --locked --no-default-features --bin ion-of-notes-server
fi
binary="$root/target/release/ion-of-notes-server"
[ -x "$binary" ] || fail "server binary not found; run without --skip-build"
if [ "$port" -eq 0 ]; then
    port="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')"
fi
base="http://$bind:$port"
database="$temp/smoke.sqlite3"
export ION_OF_NOTES_OWNER_PASSWORD="smoke-owner-password"
export ION_OF_NOTES_PORT="$port"
export ION_OF_NOTES_BIND="$bind"
echo "== start server on $base =="
start_server "$binary" "$bind:$port" "$database"
wait_http "$base/health" "$timeout" || fail "server did not answer /health"
wait_http "$base/ready" "$timeout" || fail "server did not answer /ready"
grep -q ready "$temp/response" || fail "/ready body did not contain ready"
curl -fsS "$base/metrics" | grep -q 'ion_of_notes_up 1' || fail "/metrics missing ion_of_notes_up"
headers="$temp/headers"
curl -fsS -X POST "$base/api/v2/auth/login" -H 'ion-of-notes-version: 2026-11-08' \
    -H 'content-type: application/json' \
    --data "{\"email\":\"owner@workspace.local\",\"password\":\"$ION_OF_NOTES_OWNER_PASSWORD\"}" >"$temp/login.json"
token="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["data"]["token"])' "$temp/login.json")"
[ -n "$token" ] || fail "login did not return a session"
printf 'Authorization: Bearer %s\n' "$token" >"$headers"
curl -fsS -H "Authorization: Bearer $token" -H 'ion-of-notes-version: 2026-11-08' "$base/api/v2/workspace" >"$temp/workspace.json"
python3 -c 'import json,sys; assert json.load(open(sys.argv[1]))["data"] is not None' "$temp/workspace.json" || fail "v2 workspace response has no data"
echo "== create and read a page =="
curl -fsS -X POST "$base/api/pages" -H "Authorization: Bearer $token" \
    -H 'content-type: application/json' --data '{"title":"Smoke page","icon":"","parent":null}' >"$temp/created.json"
page_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["data"]["id"])' "$temp/created.json")"
[ -n "$page_id" ] || fail "page create response has no id"
curl -fsS -H "Authorization: Bearer $token" "$base/api/pages/$page_id" >"$temp/page.json"
python3 -c 'import json,sys; assert json.load(open(sys.argv[1]))["data"]["title"]=="Smoke page"' "$temp/page.json" || fail "page read did not return the created title"
echo "== restart server and authenticate a fresh session =="
stop_server
start_server "$binary" "$bind:$port" "$database"
wait_http "$base/ready" "$timeout" || fail "restarted server did not become ready"
curl -fsS -X POST "$base/api/v2/auth/login" -H 'ion-of-notes-version: 2026-11-08' \
    -H 'content-type: application/json' \
    --data "{\"email\":\"owner@workspace.local\",\"password\":\"$ION_OF_NOTES_OWNER_PASSWORD\"}" >"$temp/login2.json"
fresh="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["data"]["token"])' "$temp/login2.json")"
[ "$fresh" != "$token" ] || fail "restart did not issue a fresh session"
curl -fsS -H "Authorization: Bearer $fresh" "$base/api/pages/$page_id" >"$temp/restored.json"
python3 -c 'import json,sys; assert json.load(open(sys.argv[1]))["data"]["title"]=="Smoke page"' "$temp/restored.json" || fail "page did not survive restart"
echo "SMOKE PASSED: $base"
