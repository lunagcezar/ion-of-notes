#!/usr/bin/env bash
# Linux + Android multi-node rehearsal over PostgreSQL/Redis (spec 0677).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 "$root/scripts/smoke_android_node.py" "$@"
