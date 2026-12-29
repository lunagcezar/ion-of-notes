#!/usr/bin/env bash
# Independent multi-node container rehearsal (spec 473).
# Usage: scripts/bash/smoke-multi-node.sh [--image IMAGE] [--skip-build]
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 "$root/scripts/smoke_multi_node.py" "$@"
