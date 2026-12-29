# Spec 354 - Invite message end-to-end or removal

Fix the dead invite-message field: the desktop UI captures the optional message
(`WorkspaceInvitationInput.message` exists on the server), but the member draft
used by the local/remote path has no message and the value is silently
discarded. Either deliver the message in the invitation email/record or remove
the field and its UI; no control may imply delivery that does not happen.

## Purpose and scope

- Decide and implement one behavior: carry the optional invite message through
  `MemberDraft`/v1/v2/client/server and include it safely in the invitation
  email (and any local invitation record shown to the inviter), or remove the
  UI field and the unused server field.
- If wired: trim/length cap, reject control characters/header injection, escape
  in HTML/plain text bodies, never store or log it beyond what delivery needs.
- Keep invite token/email semantics, role validation and invite expiry
  unchanged; local mode should be honest about whether an email was queued.
- Out of scope: new invite delivery channels, custom email templates, resend
  invitation UI.

## Evidence

- `src/collab.rs` defines `MemberDraft` without `message` and
  `WorkspaceInvitationInput` with `message`.
- `src/ui/apply/sharing.rs` handles `SetInviteMessage`; `src/ui/app.rs` and
  `src/ui/apply/session.rs` hold `invite_message`; `docs/review-findings.md`
  RF-C04 and `docs/requirements.md` record the UI-only field.
- `spec/README.md` work status lists "Send or remove the invite message".

## Acceptance criteria

- Given the chosen delivery behavior, when an inviter supplies a message with
  an invite, then the server receives it on both v1 and v2 paths and either the
  queued invitation email/body contains it or the request/response exposes its
  recorded status; an inviter can tell whether it was delivered.
- Given a message over the documented limit or containing CR/LF/control
  characters, when the invite is submitted, then it is rejected/normalized with
  a clear validation error and no invite is created.
- Given HTML/email rendering, when the message is included, then it is escaped
  as text and cannot inject headers, HTML or links.
- Given no email transport is configured, when an invite with a message is
  sent, then the response/status does not falsely claim email delivery (local
  mode stored/visible vs queued email semantics are explicit).
- Given the removal choice instead, when the UI is inspected, then no message
  field or unused server field remains and invite behavior is unchanged.
- Given an invite is created, then token storage, expiry, role and registration
  rules remain as before; tests cover both text/plain and HTML output or the
  removal path.

## Test scenarios (written before implementation)

1. `tests/auth.rs`/`tests/collab.rs`: invite with/without message, length cap,
   control characters, role/email validation, invite expiry/token unchanged.
2. `tests/web.rs`: v1/v2 request/response contract for the message field and
   error envelope/status.
3. `tests/remote.rs`/client tests if the DTO changes; local mode honesty test.
4. `tests/ui.rs` + `tests/i18n.rs`: message input/visibility matches chosen
   behavior, localized labels/errors.
5. Email body/header test via the spec 347 transport fake.

## Design

- Prefer wiring if invitation emails are already rendered; pass the message as
  part of the invitation input/draft, validate at the use case boundary and
  render through the shared template. Otherwise delete the UI field and the
  server field in one commit.
- Keep the public contract documented in `docs/api-contract.md`; update
  `docs/requirements.md` and `docs/review-findings.md` status.

## Plan

- [ ] Write failing tests for the chosen option (wire or remove).
- [ ] Implement DTO/use-case/email/UI changes and validation.
- [ ] Update docs, i18n keys and review-findings/requirements status.
- [ ] Run auth/collab/web/remote/ui/i18n checks.

## Verification

- Tests prove the message is either delivered safely and observably or fully
  gone; existing invite/registration tests stay green and no dead field remains.
