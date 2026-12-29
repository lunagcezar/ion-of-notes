#!/usr/bin/env bash
# Opt-in Linux rehearsal. No published ports or external repository.
set -euo pipefail
umask 077
d=$(mktemp -d)
id=""
cleanup() {
    if [ -n "$id" ]; then docker rm -fv "$id" >/dev/null; fi
    rm -rf -- "$d"
}
trap cleanup EXIT
sftp=${SFTP_SERVER:-/usr/lib/ssh/sftp-server}
test -x "$sftp"
export RESTIC_REPOSITORY="sftp:localhost:$d/repo" RESTIC_PASSWORD_FILE="$d/password" RESTIC_CACHE_DIR="$d/cache"
echo disposable >"$RESTIC_PASSWORD_FILE"
export ION_OF_NOTES_RESTIC_SSH_COMMAND="$sftp"
restic init -o "sftp.command=$sftp"
export ION_OF_NOTES_SERVER_BIN="$PWD/target/debug/ion-of-notes-server"
export ION_OF_NOTES_DATABASE="$d/source.sqlite3" ION_OF_NOTES_UPLOADS="$d/uploads"
export ION_OF_NOTES_BACKUP_STAGING="$d/staging" ION_OF_NOTES_BACKUP_MODE=once
mkdir "$d/uploads"
export ION_OF_NOTES_DATA_DIR="$d" ION_OF_NOTES_OWNER_PASSWORD="$(cat /proc/sys/kernel/random/uuid)"
"$ION_OF_NOTES_SERVER_BIN" --serve 127.0.0.1:0 --database "$ION_OF_NOTES_DATABASE" >"$d/server.log" 2>&1 &
pid=$!
for _ in {1..100}; do
    if grep -qi 'listening' "$d/server.log"; then break; fi
    sleep 0.1
done
kill "$pid"
wait "$pid" || true
bash scripts/bash/backup-restic.sh --once
"$ION_OF_NOTES_SERVER_BIN" --verify-restic-backup
id=$(docker run -d --network none -e POSTGRES_HOST_AUTH_METHOD=trust postgres:16-bookworm)
for _ in {1..90}; do
    if docker exec "$id" pg_isready -U postgres -h 127.0.0.1 >/dev/null; then break; fi
    sleep 1
done
docker cp scripts/bash/backup-postgres.sh "$id:/tmp/backup.sh"
docker cp scripts/bash/restore-postgres.sh "$id:/tmp/restore.sh"
docker exec -i -u postgres "$id" bash -se <<'PG'
set -eu
createdb source_db
createdb restored_db
psql -v ON_ERROR_STOP=1 source_db -c 'CREATE TABLE sample(id int); INSERT INTO sample VALUES(73)'
mkdir /tmp/media
echo fixture >/tmp/media/file
export ION_OF_NOTES_POSTGRES_BACKUP_DIR=/tmp/bundles
ION_OF_NOTES_POSTGRES_URL=postgresql:///source_db ION_OF_NOTES_SHARED_CONTENT_DIR=/tmp/media bash /tmp/backup.sh
ION_OF_NOTES_POSTGRES_URL=postgresql:///restored_db ION_OF_NOTES_SHARED_CONTENT_DIR=/tmp/restored bash /tmp/restore.sh /tmp/bundles/postgres-*
test "$(psql -At restored_db -c 'SELECT id FROM sample')" = 73
cmp /tmp/media/file /tmp/restored/file
PG
