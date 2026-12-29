#!/usr/bin/env bash
set -euo pipefail
umask 077
d=$(mktemp -d)
trap 'rm -rf -- "$d"' EXIT
export RESTIC_REPOSITORY="$d/repo" RESTIC_PASSWORD_FILE="$d/pass" RESTIC_CACHE_DIR="$d/cache"
echo fixture >"$d/pass"
restic init --quiet
for i in 1 2 3 4; do
    host=alpha
    if [ "$i" = 4 ]; then host=beta; fi
    echo fixture >"$d/$i"
    restic backup --quiet --time "2026-01-01 00:00:0$i" --host "$host" --tag ion-smoke "$d/$i"
done
export ION_OF_NOTES_BACKUP_TAG=ion-smoke ION_OF_NOTES_BACKUP_STAGING="$d"
export ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY="$RESTIC_REPOSITORY" ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE="$RESTIC_PASSWORD_FILE"
ION_OF_NOTES_RESTIC_DRY_RUN=1 bash scripts/bash/backup-restic-maintenance.sh >"$d/output"
grep -E '^remove [12] snapshots' "$d/output"
grep 'beta' "$d/output"
