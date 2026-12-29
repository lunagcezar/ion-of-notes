#!/usr/bin/env bash
# Stage a verified workspace bundle and ship it with Restic (spec 601).
set -euo pipefail
umask 077

SERVER_BIN="${ION_OF_NOTES_SERVER_BIN:-ion-of-notes-server}"
DATABASE="${ION_OF_NOTES_DATABASE:-/data/ion-of-notes.sqlite3}"
UPLOADS="${ION_OF_NOTES_UPLOADS:-/data/ion-of-notes/uploads}"
STAGING_ROOT="${ION_OF_NOTES_BACKUP_STAGING:-/tmp/ion-notes-backup}"
JOB_LOCK="${ION_OF_NOTES_BACKUP_JOB_LOCK_FILE:-${STAGING_ROOT%/}/.backup-job.lock}"
HOST="${ION_OF_NOTES_BACKUP_HOST:-$(hostname 2>/dev/null || printf '%s' ion-of-notes)}"
TAG="${ION_OF_NOTES_BACKUP_TAG:-ion-of-notes}"
INTERVAL="${ION_OF_NOTES_BACKUP_INTERVAL_SECS:-21600}"
if [ -z "${TAG// /}" ] || [[ "$TAG" =~ [[:space:]] ]]; then
    printf '%s\n' "backup-restic: ION_OF_NOTES_BACKUP_TAG must be a non-empty token without whitespace" >&2
    exit 2
fi
CURRENT_STAGE=""

cleanup() {
    if [ -n "$CURRENT_STAGE" ]; then
        rm -rf -- "$CURRENT_STAGE"
        CURRENT_STAGE=""
    fi
}
trap cleanup EXIT INT TERM

if [ -z "${RESTIC_REPOSITORY:-}" ]; then
    printf '%s\n' "backup-restic: RESTIC_REPOSITORY is required" >&2
    exit 2
fi
if [ -z "${RESTIC_PASSWORD_FILE:-}" ] || [ ! -f "$RESTIC_PASSWORD_FILE" ] || [ ! -r "$RESTIC_PASSWORD_FILE" ]; then
    printf '%s\n' "backup-restic: RESTIC_PASSWORD_FILE must point to a readable file" >&2
    exit 2
fi
if [ -s "$RESTIC_PASSWORD_FILE" ]; then
    :
else
    printf '%s\n' "backup-restic: RESTIC_PASSWORD_FILE is empty" >&2
    exit 2
fi
mode="$(stat -c %a "$RESTIC_PASSWORD_FILE" 2>/dev/null || true)"
if [ -n "$mode" ] && [ $((8#$mode & 8#022)) -ne 0 ]; then
    printf '%s\n' "backup-restic: RESTIC_PASSWORD_FILE must not be group/world writable (use chmod 600)" >&2
    exit 2
fi
if ! command -v restic >/dev/null 2>&1; then
    printf '%s\n' "backup-restic: restic executable not found" >&2
    exit 2
fi
if ! command -v "$SERVER_BIN" >/dev/null 2>&1; then
    printf '%s\n' "backup-restic: ion-of-notes-server executable not found" >&2
    exit 2
fi
for path in "$DATABASE" "$UPLOADS"; do
    if [ ! -e "$path" ]; then
        printf 'backup-restic: source path missing: %s\n' "$path" >&2
        exit 2
    fi
done

mkdir -p "$STAGING_ROOT"
chmod 700 "$STAGING_ROOT" 2>/dev/null || true
mkdir -p "$(dirname "$JOB_LOCK")"
run_once() {
    if ! flock -n 9; then
        printf '%s\n' "backup-restic: another backup job is already running" >&2
        return 75
    fi
    local status=0
    CURRENT_STAGE="$(mktemp -d "${STAGING_ROOT%/}/ion-backup.XXXXXX")"
    chmod 700 "$CURRENT_STAGE" 2>/dev/null || true
    local bundle="${CURRENT_STAGE%/}/bundle"
    "$SERVER_BIN" --backup-workspace "$DATABASE" "$UPLOADS" "$bundle" || status=$?
    if [ "$status" -ne 0 ]; then
        cleanup
        return "$status"
    fi
    if [ ! -f "$bundle/COMMITTED" ] || [ ! -f "$bundle/manifest.json" ]; then
        printf '%s\n' "backup-restic: staged bundle is missing COMMITTED or manifest.json" >&2
        cleanup
        return 1
    fi
    if [ -n "${ION_OF_NOTES_RESTIC_SSH_COMMAND:-}" ]; then
        restic -o "sftp.command=${ION_OF_NOTES_RESTIC_SSH_COMMAND}" backup --tag "$TAG" --host "$HOST" "$bundle" || status=$?
    else
        restic backup --tag "$TAG" --host "$HOST" "$bundle" || status=$?
    fi
    cleanup
    return "$status"
} 9>"$JOB_LOCK"

mode="${1:-${ION_OF_NOTES_BACKUP_MODE:-once}}"
if [ "$mode" = "--loop" ] || [ "$mode" = "loop" ]; then
    while true; do
        if run_once; then
            printf '%s\n' "backup-restic: snapshot completed"
        else
            status=$?
            printf 'backup-restic: snapshot failed with status %s\n' "$status" >&2
        fi
        sleep "$INTERVAL"
    done
elif [ "$mode" = "--once" ] || [ "$mode" = "once" ]; then
    run_once
else
    printf 'backup-restic: unknown mode: %s\n' "$mode" >&2
    exit 2
fi
