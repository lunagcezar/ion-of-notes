# Spec 457 — Batch review and feature delivery

## Purpose and evidence
The user wants a supplied review or feature set completed in one request,
with a local commit after each verified fix or feature. The old skills made
that behavior conditional on repeating the sequencing instruction.

## Acceptance criteria
- Given a supplied review, when no narrower instruction applies, then triage every finding and deliver each confirmed fix in its own local commit.
- Given a feature set, when one feature is committed, then continue through the remaining features without waiting for another prompt.
- Given a review-only or plan-only request, then preserve that scope.
- Given unrelated edits or a blocked item, then preserve user work and continue independent items where safe.

## Test scenarios and plan
Check routing, commit scope, continuation, resume and no-push instructions.
Align the three skills, agent guidance and spec lifecycle. Validate skill
metadata and run documentation checks. No runtime or artifact changes,
so no smoke test is needed.

## Verification
- The initial filesystem assertion failed because the batch section was absent.
  It now passes along with the skill reference and anchor checks.
- The skill creator's `quick_validate.py` passed for all three skills.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
  `cargo clippy --all-targets --no-default-features -- -D warnings` passed.
- `cargo test --locked --all-targets --quiet --no-fail-fast` passed 799 tests.
  `cargo test --locked --test docs` passed all six checks.
- Routing was reviewed against the scenarios above. No independent agent
  implementation batch was launched.
