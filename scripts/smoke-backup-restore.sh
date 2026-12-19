#!/usr/bin/env bash
# Opt-in Docker backup/restore rehearsal (spec-367, POSIX counterpart of
# scripts/smoke-backup-restore.ps1). Usage:
#   scripts/smoke-backup-restore.sh [image] [--skip-build]
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
image="${1:-ion-of-notes-server:local}"
skip_build="${2:-}"
token="$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n')"
project="ion-backup-smoke-$token"
volume="$project-data"
restored_volume="$project-restored"
corrupt_volume="$project-corrupt"
backup_dir="$(mktemp -d)"
name="$project-server"
restored_name="$project-restored-server"
password="smoke-owner-password-$token"
version="2026-11-08"
started=()
port="${BACKUP_SMOKE_PORT:-18797}"

cleanup() {
    for container in "${started[@]:-}"; do
        [ -n "$container" ] && docker rm -f "$container" >/dev/null 2>&1 || true
    done
    for volume_name in "$volume" "$restored_volume" "$corrupt_volume"; do
        docker volume rm "$volume_name" >/dev/null 2>&1 || true
    done
    rm -rf "$backup_dir"
}
trap cleanup EXIT

want() { docker run --rm --entrypoint sh -v "$1:/data" "$image" -c "$2"; }
wait_ready() {
    for _ in $(seq 1 60); do
        if curl -fsS "http://127.0.0.1:$port/ready" >/dev/null 2>&1; then return 0; fi
        sleep 1
    done
    return 1
}
login() {
    curl -fsS -X POST "http://127.0.0.1:$port/api/v2/auth/login" \
        -H "ion-of-notes-version: $version" -H "content-type: application/json" \
        -d "{\"email\":\"owner@workspace.local\",\"password\":\"$password\"}"
}
start_server() {
    local container="$1" vol="$2"
    started+=("$container")
    docker run -d --name "$container" -p "127.0.0.1:$port:8787" \
        --read-only --tmpfs /tmp:size=64m --cap-drop ALL \
        --security-opt no-new-privileges:true \
        -e "ION_OF_NOTES_OWNER_PASSWORD=$password" \
        -v "$vol:/data" "$image" \
        --serve 0.0.0.0:8787 --database /data/ion-of-notes.sqlite3 >/dev/null
}

docker info >/dev/null
if [ "$skip_build" != "--skip-build" ]; then
    docker build -t "$image" .
fi
mkdir -p "$backup_dir"
base="http://127.0.0.1:$port"

start_server "$name" "$volume"
wait_ready
session="$(login)"
token_value="$(printf '%s' "$session" | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')"
auth=(-H "ion-of-notes-version: $version" -H "Authorization: Bearer $token_value")
page_id="$(curl -fsS -X POST "$base/api/v2/pages" "${auth[@]}" \
    -H "content-type: application/json" \
    -d '{"title":"Backup rehearsal page","icon":"","parent":null}' |
    sed -n 's/.*"id":"\([^"]*\)".*/\1/p' | head -n 1)"
[ -n "$page_id" ]
page="$(curl -fsS "$base/api/v2/pages/$page_id" "${auth[@]}")"
updated="$(printf '%s' "$page" | sed 's/Backup rehearsal page/Backup rehearsal page v1/' | \
    curl -fsS -X PATCH "$base/api/v2/pages/$page_id" "${auth[@]}" \
        -H "content-type: application/json" --data-binary @-)"
printf '%s' "$updated" | grep -q 'Backup rehearsal page v1'
before_versions="$(curl -fsS "$base/api/pages/$page_id/versions" "${auth[@]}")"

docker stop "$name" >/dev/null
docker rm "$name" >/dev/null
docker run --rm --entrypoint ion-of-notes-server \
    -v "$volume:/data" -v "$backup_dir:/backup" "$image" \
    --backup /data/ion-of-notes.sqlite3 /backup/backup.sqlite3
test -s "$backup_dir/backup.sqlite3"

# Corrupt backup must be rejected and leave no target behind.
printf 'not a sqlite database' > "$backup_dir/corrupt.sqlite3"
docker volume create "$corrupt_volume" >/dev/null
if docker run --rm --entrypoint ion-of-notes-server \
    -v "$corrupt_volume:/data" -v "$backup_dir:/backup:ro" "$image" \
    --restore /backup/corrupt.sqlite3 /data/ion-of-notes.sqlite3; then
    echo "corrupt backup restore unexpectedly succeeded" >&2
    exit 1
fi
want "$corrupt_volume" 'test ! -e /data/ion-of-notes.sqlite3'

docker volume create "$restored_volume" >/dev/null
docker run --rm --entrypoint ion-of-notes-server \
    -v "$restored_volume:/data" -v "$backup_dir:/backup:ro" "$image" \
    --restore /backup/backup.sqlite3 /data/ion-of-notes.sqlite3
start_server "$restored_name" "$restored_volume"
wait_ready
restored_session="$(login)"
restored_token="$(printf '%s' "$restored_session" | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')"
restored_auth=(-H "ion-of-notes-version: $version" -H "Authorization: Bearer $restored_token")
restored_page="$(curl -fsS "$base/api/v2/pages/$page_id" "${restored_auth[@]}")"
printf '%s' "$restored_page" | grep -q 'Backup rehearsal page v1'
after_versions="$(curl -fsS "$base/api/pages/$page_id/versions" "${restored_auth[@]}")"
before_count="$(printf '%s' "$before_versions" | grep -o '"id":' | wc -l)"
after_count="$(printf '%s' "$after_versions" | grep -o '"id":' | wc -l)"
[ "$after_count" -ge "$before_count" ]

edited="$(printf '%s' "$restored_page" | sed 's/Backup rehearsal page v1/Backup rehearsal page after restore/' | \
    curl -fsS -X PATCH "$base/api/v2/pages/$page_id" "${restored_auth[@]}" \
        -H "content-type: application/json" --data-binary @-)"
printf '%s' "$edited" | grep -q 'Backup rehearsal page after restore'
docker stop "$restored_name" >/dev/null
docker rm "$restored_name" >/dev/null
start_server "$restored_name" "$restored_volume"
wait_ready
final_session="$(login)"
final_token="$(printf '%s' "$final_session" | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')"
final_page="$(curl -fsS "$base/api/v2/pages/$page_id" \
    -H "ion-of-notes-version: $version" -H "Authorization: Bearer $final_token")"
printf '%s' "$final_page" | grep -q 'Backup rehearsal page after restore'
echo "BACKUP/RESTORE SMOKE PASSED"
