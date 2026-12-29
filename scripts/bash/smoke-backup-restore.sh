#!/usr/bin/env bash
# Run the complete Docker recovery rehearsal (spec-383).
# Usage: scripts/bash/smoke-backup-restore.sh [image] [--skip-build]
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 "$root/scripts/smoke_backup_restore.py" "$@"
