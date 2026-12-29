#!/usr/bin/env bash
# Admin-only Restic integrity check and retention (spec 602).
set -euo pipefail
umask 077

ADMIN_REPO="${ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY:-}"
ADMIN_PASSWORD_FILE="${ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE:-}"
if [ -z "$ADMIN_REPO" ] || [ -z "$ADMIN_PASSWORD_FILE" ]; then
    printf '%s\n' "backup-restic-maintenance: ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY and ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE are required" >&2
    exit 2
fi
if [ ! -f "$ADMIN_PASSWORD_FILE" ] || [ ! -r "$ADMIN_PASSWORD_FILE" ] || [ ! -s "$ADMIN_PASSWORD_FILE" ]; then
    printf '%s\n' "backup-restic-maintenance: admin password file must be a readable non-empty file" >&2
    exit 2
fi
mode="$(stat -c %a "$ADMIN_PASSWORD_FILE" 2>/dev/null || true)"
if [ -n "$mode" ] && [ $((8#$mode & 8#022)) -ne 0 ]; then
    printf '%s\n' "backup-restic-maintenance: admin password file must not be group/world writable (use chmod 600)" >&2
    exit 2
fi
if ! command -v restic >/dev/null 2>&1; then
    printf '%s\n' "backup-restic-maintenance: restic executable not found" >&2
    exit 2
fi

require_positive() {
    name="$1"
    value="$2"
    case "$value" in
        ''|*[!0-9]*)
            printf 'backup-restic-maintenance: %s must be a positive integer\n' "$name" >&2
            exit 2
            ;;
    esac
    if [ "$value" -le 0 ]; then
        printf 'backup-restic-maintenance: %s must be a positive integer\n' "$name" >&2
        exit 2
    fi
}

KEEP_LAST="${ION_OF_NOTES_BACKUP_KEEP_LAST:-1}"
DAILY="${ION_OF_NOTES_BACKUP_KEEP_DAILY:-14}"
WEEKLY="${ION_OF_NOTES_BACKUP_KEEP_WEEKLY:-8}"
MONTHLY="${ION_OF_NOTES_BACKUP_KEEP_MONTHLY:-12}"
YEARLY="${ION_OF_NOTES_BACKUP_KEEP_YEARLY:-3}"
CHECK_SUBSET="${ION_OF_NOTES_RESTIC_CHECK_SUBSET:-5%}"
require_positive ION_OF_NOTES_BACKUP_KEEP_LAST "$KEEP_LAST"
require_positive ION_OF_NOTES_BACKUP_KEEP_DAILY "$DAILY"
require_positive ION_OF_NOTES_BACKUP_KEEP_WEEKLY "$WEEKLY"
require_positive ION_OF_NOTES_BACKUP_KEEP_MONTHLY "$MONTHLY"
require_positive ION_OF_NOTES_BACKUP_KEEP_YEARLY "$YEARLY"

JOB_LOCK="${ION_OF_NOTES_BACKUP_JOB_LOCK_FILE:-${ION_OF_NOTES_BACKUP_STAGING:-/tmp/ion-notes-backup}/.backup-job.lock}"
mkdir -p "$(dirname "$JOB_LOCK")"
exec 9>"$JOB_LOCK"
if ! flock -n 9; then
    printf '%s\n' "backup-restic-maintenance: another backup or maintenance job is already running" >&2
    exit 75
fi

export RESTIC_REPOSITORY="$ADMIN_REPO"
export RESTIC_PASSWORD_FILE="$ADMIN_PASSWORD_FILE"
RESTIC_ARGS=(restic)
if [ -n "${ION_OF_NOTES_RESTIC_SSH_COMMAND:-}" ]; then
    RESTIC_ARGS+=(-o "sftp.command=${ION_OF_NOTES_RESTIC_SSH_COMMAND}")
fi

"${RESTIC_ARGS[@]}" check --read-data-subset="$CHECK_SUBSET"
"${RESTIC_ARGS[@]}" forget \
    --tag ion-of-notes \
    --keep-last "$KEEP_LAST" \
    --keep-daily "$DAILY" \
    --keep-weekly "$WEEKLY" \
    --keep-monthly "$MONTHLY" \
    --keep-yearly "$YEARLY" \
    --prune
