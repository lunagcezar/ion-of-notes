# Spec 374 - Extract AuthService and WebhookService from WorkspaceServer

Behavior-preserving internal refactor: move auth and webhook use cases and
their owned dependencies out of `WorkspaceServer` inherent methods into
`AuthService`/`WebhookService` types while keeping routes, DTOs, persistence
and behavior identical. Only add traits where a real seam exists.

## Purpose and scope

- Define owned service structs for auth/account/session use cases and
  webhook subscription/delivery/test use cases, taking the minimal store/state
  dependencies they need; move logic from `WorkspaceServer` methods into them
  and delegate from the server.
- Keep ownership explicit (`Persistence`, `AuthStore`, `CollabState`, webhook
  runtime/outbox) and avoid shared-mutable placeholder handles; adjust
  construction in `app`/bootstrap and test helpers only.
- Do not change public HTTP/API routes, payloads, status codes, authorization or
  persistence ordering. No new trait unless a second implementation or test
  double needs it.
- Update docs/architecture/refactoring-roadmap to record the completed split.
- Out of scope: changing auth token schemes, new webhook features, service
  extraction for unrelated domains, remote/multi-node services.

## Evidence

- `docs/engineering/refactoring-roadmap.md` §2 defers: "Service split — Auth and webhook
  logic lives in `server/services/` and the methods are inherent on
  `WorkspaceServer`... Extract owned `AuthService`/`WebhookService` only if
  `CollabState`/`AuthStore` ownership moves with them."
- `src/server/services/auth.rs`, `src/server/email_notifications.rs` and
  `src/webhooks.rs` contain the logic invoked from `WorkspaceServer`;
  `src/server/routes/*` handlers call the server's `WorkspaceApi`.
- Existing tests: `tests/auth.rs`, `tests/webhooks.rs`, `tests/security.rs`,
  `tests/web.rs`, `tests/architecture.rs`.

## Acceptance criteria

- Given the refactor, when any auth/session/account or webhook route is called,
  then status, envelope, errors, rate limits, authorization, persistence and
  side effects are identical to before (existing tests pass unchanged unless
  they construct the server; construction updates are mechanical).
- Given `WorkspaceServer`, then auth/webhook code is reached through extracted
  service types rather than duplicated inherent logic; ownership of the stores/
  state is clear and no temporary placeholder handles exist.
- Given the module graph, then `server.rs`/routes do not become more coupled;
  no new public API surface is exposed unnecessarily and no trait is added
  without a real seam.
- Given the architecture/refactoring documentation, then the roadmap entry is
  updated to implemented with the new module locations.
- Given the full gate, then auth/web/security/webhook/architecture tests,
  formatting and clippy remain green.

## Test scenarios (written before implementation)

1. Existing behavior suites as the regression gate: `tests/auth.rs`,
   `tests/webhooks.rs`, `tests/security.rs`, `tests/web.rs`,
   `tests/persistence.rs`.
2. `tests/architecture.rs`: add a guard if needed so route handlers call
   service boundaries rather than re-adding duplicate webhook/auth logic;
   ensure dependency direction remains domain-independent.
3. Store failure/error injection tests confirm service extraction does not
   change error classification or persistence behavior.

## Design

- Start with one service at a time (auth first, then webhooks) in separate
  commits/slices, keeping tests green between them. Services may borrow or own
  narrow state extracted from the server; prefer explicit owned fields.
- Move helper methods and unit-testable functions without rewriting their logic;
  keep route dispatch signatures stable.
- Keep `WorkspaceApi` and public DTOs untouched.

## Plan

- [ ] Inventory auth/webhook methods and dependencies; define minimal service
  structs.
- [ ] Extract auth service and update construction/callers; run regression
  tests.
- [ ] Extract webhook service and update construction/callers; run tests.
- [ ] Update `docs/architecture.md` and `docs/engineering/refactoring-roadmap.md`.

## Verification

- All auth/webhook/security/web/architecture tests pass unchanged in behavior;
  code review confirms moved logic is not duplicated and docs reflect the new
  structure.
