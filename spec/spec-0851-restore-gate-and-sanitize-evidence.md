# Spec 0851: Restore official gate and sanitize published evidence

## Purpose and scope

Close R33-08. Remove raw physical evidence with trailing whitespace/system
logcat from the current tree, update physical smoke and evidence binding to
publish only sanitized application logs and metadata with normalized
whitespace, and verify the committed-range whitespace gate endpoint passes.

## Evidence used

- R33 finding: `git diff --check 5eb390ba..c44a9907` failed on 1,377 trailing
  whitespace/blank-line occurrences in raw `physical-logcat.txt` and
  `physical-devices.txt`; raw logcat captured unrelated system components and
  device identifiers.
- Existing public/private evidence requirement from spec 0834.

## Acceptance criteria

- **Given** current tree after commit, **then** `git diff --check 5eb390ba..HEAD`
  passes and docs whitespace test passes.
- **Given** physical evidence, **then** public bundle excludes raw devices and
  system logcat, sanitizes serial/absolute paths, keeps filtered application log
  and normalized logs/checksums.
- **Given** physical smoke output, **then** application-log file is emitted in
  addition to private raw diagnostics.
- **Given** no explicit history rewrite authorization, **then** raw data remains
  only in prior local commit and is recorded as a privacy note.

## Test scenarios

- `git diff --check 5eb390ba..HEAD`
- `cargo test --no-default-features --test docs committed_changes_have_no_whitespace_errors`
- Evidence binding regression extended in specs 0852/0853.

## Plan and task list

1. Delete old raw evidence bundle from current tree.
2. Sanitize evidence binding summaries/log copies; add filtered app log output
   to physical smoke.
3. Commit and verify committed-range whitespace gate.

## Verification

- Raw evidence removed from current tree; evidence bundle script sanitizes
  summaries/logs and physical smoke emits `application-log.txt`; final gate
  verified in spec 0858.
