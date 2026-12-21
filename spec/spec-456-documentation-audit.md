# Spec 456 — Documentation audit and review traceability

## Purpose and evidence
Reconcile current guides with d8b1099 and the twelfth review. Preserve dated
decisions and distinguish implemented mechanisms from operational evidence.
This number supersedes the unfiled proposal for a regression spec. The
underlying work remains open under R12-01 and R12-02.

## Acceptance criteria
- Given the original reports, when reading the ledger, then all R8 and R12 IDs have distinct entries.
- Given a developer studying editing, when following the guide, then text units, replacement and persistence boundaries are explicit.
- Given an operator, when reading the setup guides, then single-node scope and known limitations are clear.

## Test scenarios and plan
1. Extend the documentation checks for the missing findings and run them before editing guides.
2. Audit the Markdown inventory, internal references and operational claims.
3. Reconcile guides and indexes, then run the repository gates.
No product behavior or packaged artifact changes, so no new smoke test is needed.

## Verification
- Red: `cargo test --locked --test docs eighth_and_ninth_review_ledgers_match_implemented_specs` failed on missing R8-08.
- Green: `cargo test --locked --test docs` passed all six checks.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
  `cargo clippy --all-targets --no-default-features -- -D warnings` passed.
- `cargo test --locked --all-targets --quiet --no-fail-fast` passed 799 tests.
- Checked local Markdown destinations and heading references. Dated specs
  and ADRs retain their original decisions. No external deployment tests
  or new review probes were run for this documentation change.
