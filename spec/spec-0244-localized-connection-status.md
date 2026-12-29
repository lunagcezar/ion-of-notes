# Spec 244 — Localized desktop connection status

## Purpose and evidence

Review finding CQ-05 identifies status strings assembled in English
before reaching the settings panel. Some values include opaque server
responses, endpoints or local I/O details.

## Acceptance and test plan

- Given a locally generated connection, password or session status, when
  the desktop renders it, then its framing is translated in English,
  Brazilian Portuguese and Esperanto.
- Given a status containing an endpoint or error detail, then the detail
  is interpolated after translating the template.
- Given a visible status, then changing the locale also updates that
  status. Every status key must exist in the English source catalog and
  both translations.

Run the locale integration suite first with the new expectations, then
the full suite. No changes to network or persistence protocols.

## Tasks

- [x] Observe the failing translated-template check.
- [x] Carry status data to the view and render using locale keys.
- [x] Add locale coverage for all new status keys.
- [x] Run the full suite.
