# Spec 614 — Desktop E2EE workspace UI and visual sharing

## Scope and evidence

The protocol/API/cache work for E2EE workspaces was implemented in specs
604-611, but the desktop UI had no way to create an encrypted workspace, lock
or unlock it with a recovery key, or see E2EE status in the share dialog. This
spec wires the desktop UI to those existing seams.

## Acceptance and tests

- Given the workspace creation dialog, then it offers an
  "End-to-end encrypted workspace" checkbox; creating with it produces an empty
  E2EE-mode catalog workspace, enrolls a desktop device, uploads an opaque
  recovery envelope, stores key/device material through `CredentialStore` and
  opens Settings → Encryption showing the one-time recovery key.
- Given Settings → Workspace → Encryption, then a conventional empty workspace
  can be enabled for E2EE; an E2EE workspace shows mode, locked/unlocked state,
  a recovery-key display with Copy/I saved it actions, a recovery-key unlock
  field and Lock/Unlock controls, current device id/key fingerprint and the
  registered device list with refresh.
- Given an E2EE workspace, then explicit lock forgets the local workspace key
  and clears the displayed recovery key; unlocking with the saved recovery key
  decrypts the server recovery envelope, validates the content key, stores it
  and refreshes trusted devices.
- Given the share popover, then an E2EE workspace shows an "End-to-end
  encryption" section with locked/unlocked state, trusted device count,
  key-rotation note and a "Manage encryption" action that opens Settings →
  Encryption; workspace menus also expose Encryption and Create encrypted
  workspace.
- Given the desktop client, then typed E2EE mode/device/recovery/page APIs are
  available behind `Client<A: RequestTransport>` and work on the local
  in-process transport while preserving the command/render separation.
- Given docs/spec catalog, then the workflow and tests are recorded.

## Test scenarios

`tests/ui.rs`: `e2ee_settings_page_enables_locks_and_unlocks_empty_workspace`,
`workspace_dialog_creates_an_end_to_end_encrypted_workspace`,
`share_dialog_shows_e2ee_status_and_links_to_encryption_settings` exercise the
real egui surfaces, commands and worker setup with an in-memory credential
store.

## Plan

Add client E2EE method facade, root E2EE setup/unlock/key-store helpers,
desktop E2eeState and apply module, Settings Encryption page/rows, workspace
dialog checkbox, share dialog E2EE visual section and workspace-menu entries,
then add UI tests and documentation.
