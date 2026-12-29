# Spec 360 - Local-mode sharing flow consistency

Review and fix sharing in local/single-user mode: the Share dialog currently
writes through the owner connection path, bypassing the normal client/actor
semantics used for other local edits. Define local-mode sharing clearly and
route it through the same command/client boundary as remote workspaces.

## Purpose and scope

- Trace the Share dialog/invite/share actions in local mode (NoAuthStore or
  local profile with owner connection) and identify every place that writes
  directly or assumes an owner identity.
- Decide behavior for local workspaces: either sharing is explicitly disabled
  with an explanatory UI (no fake persistence) or share records are written via
  `Client` with the correct actor/member identity and persisted like other local
  data.
- Ensure authorization checks, member selection/role rules, actor attribution
  for audit/history/webhooks and save ordering match remote behavior; avoid
  generating an owner-token or synthetic session that would confuse audit logs.
- Add user-facing feedback and localized copy; document local vs remote sharing
  in requirements/deployment docs.
- Out of scope: remote multi-user sharing redesign, new permission levels,
  invites/email templates (spec 354).

## Evidence

- `docs/review-response.md`/product review notes: "Share dialog in local mode
  still saves via owner connection (more a client/flow issue)."
- `src/ui/apply/sharing.rs` handles share/member commands; `src/ui/app.rs`
  holds sharing state; `src/server/authorization.rs` resolves principals for
  shares.
- Local mode uses `NoAuthStore` with the in-process owner connection; remote
  uses session bearers (`docs/security/authorization.md`, `docs/adr/adr-008`).
- Existing sharing tests: `tests/collab.rs`, `tests/authorization.rs`,
  `tests/ui.rs`, `tests/web.rs`.

## Acceptance criteria

- Given a local workspace, when the user opens sharing UI, then either the
  action is clearly unavailable with an explanation of local-only mode, or it
  operates through `Client` and persists share/member changes normally with no
  synthetic/owner-token bypass; the chosen behavior is consistent across menu,
  sidebar and People surfaces.
- Given a sharing mutation in local mode, when it is saved, then it uses the
  same ordered edit queue/actor path as other local document changes and
  survives reload/reopen; failures preserve previous state and report an error.
- Given a remote/authenticated workspace, when shares/members are edited, then
  existing authorization, actor attribution and persistence behavior are
  unchanged.
- Given any sharing action, then no `owner-token` connection is created or used
  outside the documented `NoAuthStore` local test/owner path; audit/version
  history records the real member id.
- Given UI state, failures/rejections show localized messages and do not leave
  optimistic rows stuck.
- Given the docs, then local-mode sharing behavior and limitations are clearly
  stated.

## Test scenarios (written before implementation)

1. `tests/authorization.rs`/`tests/collab.rs`: local-mode share creation/list
   through the chosen path, actor/member attribution, persistence round trip
   and failure.
2. `tests/web.rs`: remote sharing regression (roles, access checks, envelope
   errors); ensure local owner shortcut doesn't leak into authenticated builds.
3. `tests/ui.rs`: dialog/controls state in local vs remote mode, disabled/
   explained case or normal save path, localized errors.
4. Store test: share records survive JSON/SQLite reopen in local mode.

## Design

- Keep one sharing use case on the server; local mode should call the same
  `Client`/API path with the local owner principal rather than a UI-only write.
- If local sharing is disabled, hide/disable all entry points consistently and
  document why; avoid half-working dialogs.
- Update `docs/requirements.md`, `docs/security/authorization.md` and deployment notes.

## Plan

- [ ] Add failing tests for local-mode sharing behavior and actor attribution.
- [ ] Refactor UI sharing commands to use the shared client/command path or
  disable consistently; remove direct owner-connection shortcuts.
- [ ] Add localization and docs updates.
- [ ] Run authorization, collab, web, UI and i18n tests.

## Verification

- Local-mode tests prove consistent persistence/attribution (or consistent
  refusal), remote sharing tests stay green, and no unauthorized owner-token
  path remains outside the documented local seam.
