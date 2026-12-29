#!/usr/bin/env bash
set -euo pipefail
tag="${ION_SMOKE_IMAGE:-ion-smoke-$$}"
if [ -z "${ION_SMOKE_IMAGE:-}" ]; then
docker build --load -t "$tag" .
docker build --load --target backup -t "$tag:backup" .
fi
test "$(docker image inspect --format '{{index .Config.Entrypoint 0}}' "$tag:backup")" = backup-restic
id=$(docker run -d -e ION_OF_NOTES_OWNER_PASSWORD="$(cat /proc/sys/kernel/random/uuid)" "$tag")
trap 'docker rm -fv "$id" >/dev/null' EXIT
docker exec "$id" curl -fsS --retry 20 --retry-connrefused --retry-delay 1 http://127.0.0.1:8787/health
docker exec "$id" curl -fsS http://127.0.0.1:8787/ready
volume=$(docker volume create)
trap 'docker rm -fv "$id" >/dev/null; docker volume rm "$volume" >/dev/null' EXIT
for image in "$tag" "$tag:backup"; do
    docker run --rm --read-only -v "$volume:/data-lock" --entrypoint sh "$image" -ec 'test "$(id -u)" = 10001 && echo ready >>/data-lock/backup.lock'
done
