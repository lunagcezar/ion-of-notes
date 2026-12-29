#!/usr/bin/env bash
# Independent cross-version rolling migration rehearsal (specs 474 and 495).
# Usage: scripts/bash/smoke-rolling-migration.sh [--previous-ref REF] [--skip-build]
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 "$root/scripts/smoke_rolling_migration.py" "$@"
