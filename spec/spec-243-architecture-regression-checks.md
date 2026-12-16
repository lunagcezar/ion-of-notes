# Spec 243 — Architecture regression checks

## Purpose and evidence

The architecture review recommends executable checks for layer direction,
shared UI conventions, command gates and ignored persistence errors.

## Acceptance and test plan

- Domain and store modules reject explicit desktop crate dependencies,
  and the domain also rejects direct dependencies on persistence and
  server modules.
- Shared control and form widgets reject local RGB literals and numeric
  spacing overrides. Pixel constants in rendering code outside these
  shared widgets remain outside this check.
- The common desktop command gate retains the flush and locked-page
  policies before dispatch.
- Authentication cleanup records store errors while preserving login and
  expired-session responses.

Use narrow integration checks and existing auth tests. The source checks
guard common direct regressions and do not parse general Rust syntax.
No artifact wiring or listener changes.

## Tasks

- [x] Observe the discarded-store-result guard fail.
- [x] Report cleanup errors and document the guards.
- [x] Run the full suite.
