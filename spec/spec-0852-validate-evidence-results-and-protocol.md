# Spec 0852: Validate evidence protocol, status and required checks

## Purpose and scope

Close R33-07. Public evidence binding and verification require typed protocol
metadata, successful status and all required physical/operational checks, not
just matching artifact hashes. Failed, incomplete or unknown-protocol evidence
is rejected before publication or certification.

## Evidence used

- R33 reproduction: a physical summary with true APK hash but `status=failed`
  and false checks bound and verified successfully.
- Evidence bundle layout from spec 0834.

## Acceptance criteria

- **Given** failed status or missing/false physical check, **then** bind fails
  explicitly and no validated component is produced.
- **Given** operational summary missing required scenario or non-passed status,
  **then** bind/verify rejects it.
- **Given** summary with protocol metadata, **then** verify requires supported
  version and re-runs all status/check validations.
- **Given** sanitized public evidence, **then** no serial/absolute paths/raw
  unrelated log lines appear and logs have no trailing whitespace.

## Test scenarios

- `tests/release.rs::evidence_bundle_binds_validated_components_to_package_bytes`
  extended with sanitized log assertions and failed-status rejection.

## Plan and task list

1. Define protocol version and required physical/operational checks.
2. Enforce validation in bind and verify; embed protocol in summary/components.
3. Extend evidence regression and commit.

## Verification

- Release regression passed: sanitized bundle verified, failed status/checks
  rejected with explicit diagnostics, mismatched APK still rejected.
