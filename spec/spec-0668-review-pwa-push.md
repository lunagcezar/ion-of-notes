# Spec 0668 — Retire PWA, browser push and residual web capabilities

## Purpose and evidence

With the document editor removed (spec 0667), the remaining PWA manifest,
service worker, browser notification controls and Web Push API have no
product surface: the administrative portal does not need installability or
browser push, and native clients use native notification/email paths.

## Scope

Remove `app.webmanifest`, `push-worker.js` and their routes; remove the
browser-push server module, `/api/v2/auth/push` route/policy, subscription
persistence field, `webpush` dependency and its integration test. Keep email
notifications and native/HTTP APIs unchanged.

## Acceptance criteria

- `/app.webmanifest` and `/push-worker.js` are not served and their asset files
  are gone.
- `/api/v2/auth/push` has no route policy/handler and browser subscriptions are
  no longer persisted.
- The portal has no service-worker/push registration code.
- `webpush` dependency and its notices/audit scope are removed; docs no longer
  instruct enabling browser push.

## Test scenarios

Existing web/contract/auth/architecture/docs suites; added retirement check
for removed web routes in the web test.

## Verification

`cargo test --offline --test web --test auth --test docs --test architecture`
passed; `cargo check --offline --all-targets` passed.
