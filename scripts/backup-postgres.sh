#!/usr/bin/env bash
# Verified PostgreSQL + optional shared-content bundle backup (spec 612).
set -euo pipefail
umask 077

DB_URL="${ION_OF_NOTES_POSTGRES_URL:-}"
if [ -z "$DB_URL" ]; then
    printf '%s\n' "backup-postgres: ION_OF_NOTES_POSTGRES_URL is required" >&2
    exit 2
fi
if [[ "$DB_URL" =~ ^(postgres(ql)?://[^:/@]+):([^@]+)@(.*)$ ]]; then
    export PGPASSWORD="${BASH_REMATCH[3]}"
    SAFE_URL="${BASH_REMATCH[1]}@${BASH_REMATCH[4]}"
else
    SAFE_URL="$DB_URL"
fi

DEST="${ION_OF_NOTES_POSTGRES_BACKUP_DIR:-/backups/postgres}"
CONTENT_DIR="${ION_OF_NOTES_SHARED_CONTENT_DIR:-}"
PG_DUMP_BIN="${ION_OF_NOTES_PG_DUMP_BIN:-pg_dump}"
PG_RESTORE_BIN="${ION_OF_NOTES_PG_RESTORE_BIN:-pg_restore}"
JOB_LOCK="${ION_OF_NOTES_POSTGRES_JOB_LOCK_FILE:-${DEST%/}/.postgres-backup-job.lock}"

for bin in "$PG_DUMP_BIN" "$PG_RESTORE_BIN" sha256sum tar; do
    if ! command -v "$bin" >/dev/null 2>&1; then
        printf 'backup-postgres: required command not found: %s\n' "$bin" >&2
        exit 2
    fi
done
if [ -n "$CONTENT_DIR" ] && [ ! -d "$CONTENT_DIR" ]; then
    printf 'backup-postgres: ION_OF_NOTES_SHARED_CONTENT_DIR is not a directory\n' >&2
    exit 2
fi

mkdir -p "$DEST"
chmod 700 "$DEST" 2>/dev/null || true
mkdir -p "$(dirname "$JOB_LOCK")"
exec 9>"$JOB_LOCK"
if ! flock -n 9; then
    printf '%s\n' "backup-postgres: another PostgreSQL backup is already running" >&2
    exit 75
fi

STAGE=""
cleanup() {
    if [ -n "$STAGE" ]; then
        rm -rf -- "$STAGE"
        STAGE=""
    fi
}
trap cleanup EXIT INT TERM

sha_file() {
    sha256sum "$1" | cut -d' ' -f1
}

STAGE="$(mktemp -d "${DEST%/}/.postgres-backup.XXXXXX")"
chmod 700 "$STAGE"
"$PG_DUMP_BIN" --format=custom --dbname "$SAFE_URL" --file "$STAGE/database.dump"
"$PG_RESTORE_BIN" --list "$STAGE/database.dump" >/dev/null
DB_SHA="$(sha_file "$STAGE/database.dump")"

CONTENT_NAME=""
CONTENT_SHA=""
CONTENT_INCLUDED=false
if [ -n "$CONTENT_DIR" ]; then
    tar -czf "$STAGE/content.tar.gz" -C "$CONTENT_DIR" .
    tar -tzf "$STAGE/content.tar.gz" >/dev/null
    CONTENT_NAME="content.tar.gz"
    CONTENT_SHA="$(sha_file "$STAGE/content.tar.gz")"
    CONTENT_INCLUDED=true
fi

CREATED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
MANIFEST="{\"format_version\":1,\"created_at\":\"$CREATED_AT\",\"database\":\"database.dump\",\"database_sha256\":\"$DB_SHA\",\"content\":\"$CONTENT_NAME\",\"content_sha256\":\"$CONTENT_SHA\",\"shared_content_included\":$CONTENT_INCLUDED}"
printf '%s\n' "$MANIFEST" > "$STAGE/manifest.json"
printf 'COMMITTED\n' > "$STAGE/COMMITTED"

STAMP="$(date -u +%Y%m%d-%H%M%S)"
FINAL="${DEST%/}/postgres-${STAMP}-$$"
mv "$STAGE" "$FINAL"
STAGE=""
printf 'postgres backup written: %s\n' "$FINAL"
