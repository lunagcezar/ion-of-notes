#!/usr/bin/env bash
# Verified restore of a PostgreSQL multi-node backup bundle (spec 612).
set -euo pipefail
umask 077

BUNDLE="${1:-}"
if [ -z "$BUNDLE" ] || [ ! -d "$BUNDLE" ]; then
    printf '%s\n' "restore-postgres: bundle directory is required" >&2
    exit 2
fi
DB_URL="${ION_OF_NOTES_POSTGRES_URL:-}"
if [ -z "$DB_URL" ]; then
    printf '%s\n' "restore-postgres: ION_OF_NOTES_POSTGRES_URL is required" >&2
    exit 2
fi
if [[ "$DB_URL" =~ ^(postgres(ql)?://[^:/@]+):([^@]+)@(.*)$ ]]; then
    export PGPASSWORD="${BASH_REMATCH[3]}"
    SAFE_URL="${BASH_REMATCH[1]}@${BASH_REMATCH[4]}"
else
    SAFE_URL="$DB_URL"
fi
PG_RESTORE_BIN="${ION_OF_NOTES_PG_RESTORE_BIN:-pg_restore}"
for bin in "$PG_RESTORE_BIN" sha256sum tar; do
    if ! command -v "$bin" >/dev/null 2>&1; then
        printf 'restore-postgres: required command not found: %s\n' "$bin" >&2
        exit 2
    fi
done

if [ ! -f "$BUNDLE/COMMITTED" ] || [ "$(cat "$BUNDLE/COMMITTED")" != "COMMITTED" ]; then
    printf '%s\n' "restore-postgres: bundle is incomplete (missing COMMITTED)" >&2
    exit 1
fi
if [ ! -f "$BUNDLE/manifest.json" ]; then
    printf '%s\n' "restore-postgres: bundle is missing manifest.json" >&2
    exit 1
fi
MANIFEST="$BUNDLE/manifest.json"
json_string() {
    sed -n "s/.*\"$1\":\"\([^\"]*\)\".*/\1/p" "$MANIFEST" | head -n 1
}
FORMAT="$(sed -n 's/.*"format_version":\([0-9][0-9]*\).*/\1/p' "$MANIFEST" | head -n 1)"
if [ "$FORMAT" != "1" ]; then
    printf 'restore-postgres: unsupported manifest format: %s\n' "${FORMAT:-missing}" >&2
    exit 1
fi
sha_file() {
    sha256sum "$1" | cut -d' ' -f1
}

DB_NAME="$(json_string database)"
DB_SHA="$(json_string database_sha256)"
if [ -z "$DB_NAME" ] || [ ! -f "$BUNDLE/$DB_NAME" ]; then
    printf '%s\n' "restore-postgres: database dump is missing" >&2
    exit 1
fi
if [ -z "$DB_SHA" ] || [ "$(sha_file "$BUNDLE/$DB_NAME")" != "$DB_SHA" ]; then
    printf '%s\n' "restore-postgres: database dump integrity check failed" >&2
    exit 1
fi
# The manifest names database.dump and optional content.tar.gz.
CONTENT_NAME="$(json_string content)"
CONTENT_SHA="$(json_string content_sha256)"
CONTENT_INCLUDED=false
if grep -q '"shared_content_included":true' "$MANIFEST"; then
    CONTENT_INCLUDED=true
fi

CONTENT_DEST="${ION_OF_NOTES_SHARED_CONTENT_DIR:-}"
STAGED_CONTENT=""
cleanup() {
    if [ -n "$STAGED_CONTENT" ]; then
        rm -rf -- "$STAGED_CONTENT"
        STAGED_CONTENT=""
    fi
}
trap cleanup EXIT INT TERM

if [ "$CONTENT_INCLUDED" = true ]; then
    if [ -z "$CONTENT_NAME" ] || [ ! -f "$BUNDLE/$CONTENT_NAME" ]; then
        printf '%s\n' "restore-postgres: content archive is missing" >&2
        exit 1
    fi
    if [ -z "$CONTENT_SHA" ] || [ "$(sha_file "$BUNDLE/$CONTENT_NAME")" != "$CONTENT_SHA" ]; then
        printf '%s\n' "restore-postgres: content archive integrity check failed" >&2
        exit 1
    fi
    tar -tzf "$BUNDLE/$CONTENT_NAME" >/dev/null
    if [ -z "$CONTENT_DEST" ]; then
        printf '%s\n' "restore-postgres: ION_OF_NOTES_SHARED_CONTENT_DIR is required for this bundle" >&2
        exit 2
    fi
    CONTENT_DEST="${CONTENT_DEST%/}"
    PARENT="$(dirname "$CONTENT_DEST")"
    mkdir -p "$PARENT"
    MARKER="$CONTENT_DEST.restore-pending"
    exec 9>"$CONTENT_DEST.restore-lock"
    flock -n 9 || exit 75
    FINGERPRINT="$(sha_file "$MANIFEST")"
    if [ -e "$MARKER" ]; then
        if [ "$(cat "$MARKER")" != "$FINGERPRINT" ]; then
            echo "restore-postgres: pending restore belongs to another bundle" >&2
            exit 1
        fi
    elif [ -e "$CONTENT_DEST" ] && { [ ! -d "$CONTENT_DEST" ] || [ -n "$(ls -A "$CONTENT_DEST")" ]; }; then
        echo "restore-postgres: shared content destination must be fresh or empty" >&2
        exit 1
    fi
    STAGED_CONTENT="$(mktemp -d "${PARENT%/}/.postgres-content.XXXXXX")"
    chmod 700 "$STAGED_CONTENT" 2>/dev/null || true
    tar -xzf "$BUNDLE/$CONTENT_NAME" -C "$STAGED_CONTENT"
    if [ ! -e "$MARKER" ]; then
        printf '%s\n' "$FINGERPRINT" >"$MARKER"
    fi
    if [ -d "$CONTENT_DEST" ] && [ -n "$(ls -A "$CONTENT_DEST")" ]; then
        diff -qr "$STAGED_CONTENT" "$CONTENT_DEST"
    else
        if [ -d "$CONTENT_DEST" ]; then rmdir "$CONTENT_DEST"; fi
        mv -T "$STAGED_CONTENT" "$CONTENT_DEST"
        STAGED_CONTENT=""
    fi
    sync -f "$PARENT"
fi

"$PG_RESTORE_BIN" --exit-on-error --single-transaction --no-owner --no-privileges \
    --dbname "$SAFE_URL" "$BUNDLE/$DB_NAME"

if [ "$CONTENT_INCLUDED" = true ]; then
    rm -- "$MARKER"
    sync -f "$PARENT"
fi
printf 'postgres backup restored: %s\n' "$BUNDLE"
