# Spec 0832: Preserve node logs per startup and detect panics

## Purpose and scope

Close R32-07 operational harness gaps. Preserve Linux and Android node logs
per startup instead of overwriting them, record all run log paths and binary
hashes in the summary, and fail the rehearsal when any preserved log contains a
Rust panic or runtime-within-runtime message.

## Evidence used

- R32 finding that `scripts/smoke_android_node.py` opened Linux log with `wb`
  and succeeded despite a panic in the Linux log.
- Panic fixed by spec 0831 and re-verified in the full Linux+Android rehearsal.

## Acceptance criteria

- **Given** multiple node starts, **then** each startup log is preserved with a
  run-numbered file and all paths are listed in `summary.json`.
- **Given** any panic message in Linux or Android logs, **then** the script
  fails instead of reporting success.
- **Given** the R31/R32 rehearsal with the fixed binary, **then** all logs are
  clean and the script passes.

## Test scenarios

- `bash scripts/bash/smoke-android-node.sh --serial RXGL80HHHSP --profile debug --output target/android-node-r32`
- `tests/docs.rs` smoke script requirements.

## Plan and task list

1. Number Linux and Android logs per start, pull every Android run log.
2. Scan preserved logs for panics before writing success summary; include
   Linux/Android binary hashes and run log lists.
3. Run the full physical rehearsal and verify no panic.

## Verification

- Full Linux+Android rehearsal passed on SM-X230 (`RXGL80HHHSP`) against
  disposable PostgreSQL/Redis; `target/android-node-r32/summary.json` lists
  two Linux and two Android run logs, all clean, and both binary SHA-256 hashes.
- Linux logs contain only listening lines; Android stopped/restarted logs
  preserve both starts without panic; `assert_logs_have_no_panics` passed.
