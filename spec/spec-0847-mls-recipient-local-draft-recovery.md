# Spec 0847: Local draft recovery for MLS recipients without workspace key

## Purpose and scope

Close R33-06. Conflict draft/copy persistence uses the workspace content key
when available and otherwise a per-workspace/member/device local recovery key
stored privately, allowing MLS shared-access recipients to protect drafts
without receiving the general workspace key.

## Evidence used

- R33 static finding: persistence/restore returned early when `content_key` was
  absent, ignoring MLS shared-access recipients.
- Existing MLS managed page editor path and spec 0829 draft storage.

## Acceptance criteria

- **Given** a recipient with no workspace content key, **then** local draft key
  is created/loaded from private credential storage and encrypts/decrypts
  conflict drafts.
- **Given** same workspace/member/device, **then** key is stable across resume;
  deleting access key produces a new key.
- **Given** draft stored with local key, **then** another key cannot decrypt it;
  all four editor persistence/restore paths resolve workspace or local key.

## Test scenarios

- `tests/e2ee_workspace.rs::mls_recipient_without_workspace_key_uses_device_local_draft_key`

## Plan and task list

1. Add local device draft-key load/create/delete helpers in E2EE storage.
2. Resolve draft storage key in all conflict-draft/copy persistence hooks.
3. Verify local-key round trip/access separation and commit.

## Verification

- Regression passed: recipient had no workspace key, local key was stable,
  conflict draft round-tripped and rejected a different key, deletion rotated
  the key.
