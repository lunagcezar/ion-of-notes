# Spec 214 - People management and shared tab styles

## Evidence

The supplied screenshots show counted tabs, a search control, a trailing Add members action, per-person role menus, and a centered invitation dialog.

## Acceptance criteria

- Given a People roster, search filters names and emails and the tabs show the unfiltered counts for guests, members and groups.
- Given an owner, a guest can be promoted or removed, and roster roles can be changed. The owner entry is protected. Administrators manage ordinary members and guests without granting administrator privileges.
- Given an invitation, the dialog accepts multiple addresses, existing roster suggestions, a role and an optional note. An authenticated server creates a registration invitation when needed and queues an email if delivery is configured. The registration token is available for manual delivery. The local demo updates its roster without a sign-in invitation.
- Given shared button controls, tabs are pills with a standard gap and may include a secondary detail. Action buttons have smaller corner radii and may use accent color.

## Test scenarios

- Issue a registration invitation, capture the queued email, register using the token, and promote the account.
- Verify that administrators can manage people with ordinary access and cannot assign administrator privileges. Verify that removing a guest invalidates their session.
- Open Settings through its shortcut, visit People, check the tab and action positions, and submit an invitation in local mode.

## Plan

1. Add typed roster operations behind the existing v2 transport and reuse account cleanup and the email worker.
2. Add the counted tab strip, searchable roster, role controls, and invitation dialog.
3. Document shared button metrics and workspace role permissions.

## Verification

The invitation regression in `tests/auth.rs` returned 404 before the new route was implemented. The desktop regression exercises the existing Settings entry point and People modal with egui pointer events. The route uses the existing listener, storage and delivery queue. Tests inject a queue receiver for delivery without contacting Resend.
