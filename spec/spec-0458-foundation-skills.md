# Spec 458 — Portable Rust project foundations

## Purpose and evidence
Phase A of the requested reusable skill set. Deliver project-bootstrap project-discovery rust-architecture.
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
The bundled quick_validate.py and local reference checks passed. Independent routing review covered a plan-only plant journal and a duplicate review finding. Clarified installation scope.
Passed cargo fmt --check, cargo clippy --all-targets -- -D warnings,
cargo clippy --all-targets --no-default-features -- -D warnings,
cargo test --locked --test docs (6) and cargo test --locked --all-targets
--quiet --no-fail-fast (799).
