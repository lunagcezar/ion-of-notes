# Spec 460 — Performance and release assurance

## Purpose and evidence
Phase C of the requested reusable skill set. Deliver performance-engineering release-readiness.
Keep the host workspace behavior unchanged.

## Acceptance criteria
Given a fresh Rust project, when an agent selects these skills, then the
instructions identify concrete decisions and evidence without inheriting
ion-of-notes dependencies. Given an existing repository, when its rules
differ, then keep its explicit scope and verification requirements.

## Test scenarios and plan
Check for missing entry points, add the workflows, validate metadata and
relative links, exercise representative requests and run the repository gates.
No production artifact changes, so no application smoke test is required.

## Verification
The initial filesystem assertion failed for the missing skill entry points.
The bundled quick_validate.py and local reference checks passed. An isolated copy passed the portable checker. Wrong name, missing file and
broken heading fixtures were rejected. An independent dry run covered
cross-device benchmarks and signed APK evidence. The first all-targets run
passed 797 with two remote-write failures. On a targeted rerun disconnect
passed and close timed out at tests/remote.rs:904. The full rerun passed
without changing application code or tests. Intermittency remains unresolved.
Passed cargo fmt --check, cargo clippy --all-targets -- -D warnings,
cargo clippy --all-targets --no-default-features -- -D warnings,
cargo test --locked --test docs (6) and cargo test --locked --all-targets
--quiet --no-fail-fast (799).
