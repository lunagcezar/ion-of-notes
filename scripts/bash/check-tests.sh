#!/usr/bin/env bash
# Run the core suite without the desktop stack, then the UI test crates with it.
# Full cargo output is retained under target/gate-logs (spec 549).
set -uo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
verbose=0
while [ $# -gt 0 ]; do
    case "$1" in
        --root|-Root) root="$2"; shift 2 ;;
        --verbose|-VerboseOutput) verbose=1; shift ;;
        *) shift ;;
    esac
done
cd "$root"
log_dir="$root/target/gate-logs"
mkdir -p "$log_dir"
total=0
run_pass() {
    local name="$1"; shift
    local log="$log_dir/test-$name.log"
    echo "== cargo $* =="
    echo "log: $log"
    set +e
    cargo "$@" >"$log" 2>&1
    local code=$?
    set -e
    if [ "$code" -ne 0 ] || [ "$verbose" -eq 1 ]; then cat "$log"; fi
    if [ "$code" -ne 0 ]; then
        echo "cargo test ($name) failed with exit code $code; full output is in $log"
        exit "$code"
    fi
    local passed
    passed="$(grep -Eo 'test result: ok\. [0-9]+ passed' "$log" | awk '{sum+=$4} END {print sum+0}')"
    total=$((total + passed))
    echo "$name pass: $passed passed"
    echo "$name pass: $passed passed" >> "$log"
    echo "full output also saved to $log" >> "$log"
}
set -e
run_pass core test --all-targets --no-default-features
run_pass desktop test --features desktop --test ui --test fidelity --test ui_crdt --test screenshot
echo "cargo test: $total passed (core + desktop)"
