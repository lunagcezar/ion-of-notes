# Spec 627 — Publish verified media before database restore with a resumable marker

## Scope and evidence

Review R18-14 identified a gap in the shipped flow. Publish verified media before database restore with a resumable marker.

## Acceptance and regression scenarios

Given a fresh offline destination, when database restore fails, then verified media and a bundle marker remain. Retry only the same verified content and clear the marker on success. A completed destination refuses reuse.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test postgres_backup. The batch gate is cargo test --locked --all-targets.

Red: Failure left no resume marker.
Green: targeted gate passed. Real shell and archive with injected pg_restore failure, retry and duplicate refusal. Native PostgreSQL rehearsal separate.
