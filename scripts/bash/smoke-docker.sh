#!/usr/bin/env bash
# Opt-in Docker Compose smoke test (spec-067, parity with PowerShell).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
port=0
timeout=90
while [ $# -gt 0 ]; do
    case "$1" in
        --port|-Port) port="$2"; shift 2 ;;
        --timeout|-TimeoutSec) timeout="$2"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
cd "$root"
override="$(mktemp "${TMPDIR:-/tmp}/ion-compose-smoke-XXXXXX.yml")"
secret="$root/secrets/owner_password.txt"
created_secret=0
project="ion-of-notes-smoke"
pid=""
fail() { echo "DOCKER SMOKE FAILED: $*" >&2; exit 1; }
wait_http() {
    local url="$1" seconds="$2" end
    end=$(( $(date +%s) + seconds ))
    while [ "$(date +%s)" -lt "$end" ]; do
        if curl -fsS --max-time 3 "$url" >"$tmpout" 2>/dev/null; then return 0; fi
        sleep 0.5
    done
    return 1
}
cleanup() {
    docker compose -p "$project" -f compose.yml -f "$override" down -v --remove-orphans >/dev/null 2>&1 || true
    if [ "$created_secret" -eq 1 ]; then rm -f "$secret"; fi
    rm -f "$override"
}
trap cleanup EXIT
tmpout="$(mktemp "${TMPDIR:-/tmp}/ion-compose-out-XXXXXX")"
trap 'rm -f "$tmpout"; cleanup' EXIT
if ! docker info >/dev/null 2>&1; then
    echo "Docker is not running; the Docker smoke test is opt-in and was skipped."
    exit 0
fi
if [ "$port" -eq 0 ]; then
    port="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')"
fi
base="http://127.0.0.1:$port"
export ION_OF_NOTES_PORT="$port"
export ION_OF_NOTES_BIND="127.0.0.1"
if [ ! -f "$secret" ]; then
    mkdir -p "$(dirname "$secret")"
    python3 -c 'import uuid; print("smoke-"+uuid.uuid4().hex)' >"$secret"
    created_secret=1
fi
cat >"$override" <<YAML
services:
  ion-of-notes:
    ports:
      - "127.0.0.1:${port}:8787"
volumes:
  ion-data:
    name: ion-of-notes-smoke-data
YAML
echo "== docker compose build and start =="
docker compose -p "$project" -f compose.yml -f "$override" up -d --build || fail "docker compose up failed"
wait_http "$base/health" "$timeout" || fail "container did not answer /health"
wait_http "$base/ready" "$timeout" || fail "container did not answer /ready"
curl -fsS "$base/metrics" | grep -q 'ion_of_notes_up 1' || fail "/metrics missing ion_of_notes_up"
curl -fsS -H 'ion-of-notes-version: 2026-11-08' -H 'Authorization: Bearer owner-token' "$base/api/v2/workspace" >"$tmpout"
python3 -c 'import json,sys; assert json.load(open(sys.argv[1]))["data"] is not None' "$tmpout" || fail "v2 workspace response has no data"
echo "== create and read a page =="
curl -fsS -X POST "$base/api/pages" -H 'content-type: application/json' \
    --data '{"title":"Docker smoke page","icon":"","parent":null}' >"$tmpout"
page_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["data"]["id"])' "$tmpout")"
[ -n "$page_id" ] || fail "page create response has no id"
curl -fsS "$base/api/pages/$page_id" >"$tmpout"
python3 -c 'import json,sys; assert json.load(open(sys.argv[1]))["data"]["title"]=="Docker smoke page"' "$tmpout" || fail "page read did not return the created title"
echo "== recreate and verify the volume =="
docker compose -p "$project" -f compose.yml -f "$override" up -d --force-recreate || fail "docker compose recreate failed"
wait_http "$base/health" "$timeout" || fail "recreated container did not answer /health"
curl -fsS "$base/api/pages/$page_id" >"$tmpout"
python3 -c 'import json,sys; assert json.load(open(sys.argv[1]))["data"]["title"]=="Docker smoke page"' "$tmpout" || fail "page did not survive the recreate"
echo "DOCKER SMOKE PASSED: $base"
