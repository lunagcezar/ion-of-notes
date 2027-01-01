# Spec 0779: Page PATCH edit revision and confirmation-pending recovery

## Purpose and scope

Close R30-04. Full-page PATCH now carries the page edit token
(`Page.edit_revision`) and the server rejects stale tokens instead of silently
overwriting a later confirmed edit. Successful updates return the incremented
token; the desktop local commit planner and remote worker propagate returned
tokens. Remote confirmation now retries only the workspace snapshot read when
the PATCH succeeded but its confirmation fetch failed, instead of resending the
stale page PATCH.

## Evidence used

- R30-04: PATCH committed favorite change, confirmation GET failed, peer
  changed title on the same page, retrying the original PATCH overwrote peer
  title after SQLite reopen.
- `crates/ion-model/src/page.rs`, `src/server/usecases/pages.rs`,
  `src/ui/remote_worker.rs`, `src/ui/apply/remote.rs`.

## Acceptance criteria

- **Given** a page PATCH with a stale `edit_revision`, **then** the server
  rejects it and preserves the later confirmed page content.
- **Given** an accepted page PATCH/move, **then** the returned page carries the
  incremented edit token and persists it in workspace history/snapshots.
- **Given** local incremental desktop saves, **then** returned page tokens are
  applied to active and baseline workspace pages so subsequent saves work.
- **Given** a remote PATCH succeeds but the following workspace snapshot read
  fails, **then** the controller retains the saved token/base and retries the
  snapshot read; it does not resend the page PATCH and does not overwrite peer
  edits.
- **Given** stale retry after peer edit, **then** SQLite reopen preserves the
  peer title and the earlier favorite change.

## Test scenarios

- `tests/failure_matrix.rs`: `stale_page_patch_cannot_overwrite_later_confirmed_edit`
- Existing `tests/ui.rs` incremental save/duplicate tests, client/remote
  update tests, and CRDT REST edit tests.

## Plan and task list

1. Add page edit revision field, server validation/increment and token
   propagation through commit/remote confirmation.
2. Add retrying snapshot-read confirmation command/state for failed PATCH
   confirmation reads.
3. Add stale retry regression and run core/desktop suites.

## Verification

- Green: stale page PATCH is rejected and peer title/favorite survive SQLite
  reopen; core suite passes after updating two reused-page fixtures to consume
  returned edit tokens. Restores the established v2 lazy-default write path so
  workspace GET/PUT revision and empty-digest behavior stay unchanged.
