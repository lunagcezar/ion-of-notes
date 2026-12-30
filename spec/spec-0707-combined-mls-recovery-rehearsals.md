# Spec 0707: Combined MLS recovery and concurrency rehearsals

## Purpose and scope

Exercise the full R21 MLS failure journey in one rehearsal: lost save
acknowledgement, peer-confirmed intermediate revision, conflict rejection,
consistent catalog reload, successful save after refresh, and SQLite/device
restart verification.

## Evidence used

- R21-02/R21-03 reproductions and specs 0698/0699.
- Roadmap 0707.

## Acceptance criteria

- **Given** editor save A confirmed at revision 3 with a lost acknowledgement,
  **when** owner saves B as revision 4 and editor submits a draft based on
  revision 2, **then** the draft is rejected without overwriting B.
- **Given** the editor refreshes after the conflict, **then** the catalog
  returns revision 4 with the peer content and a draft based on revision 4
  saves as revision 5.
- **Given** SQLite and MLS credentials reopened after the rehearsal, **then**
  revision 5 and the recovered content are durable and decryptable.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  `mls_combined_recovery_conflict_and_restart_rehearsal`

## Plan and task list

1. Add the combined two-participant rehearsal over SQLite-backed MLS storage.
2. Verify conflict rejection, consistent catalog reload, post-refresh save and
   persisted revision/content after reopening SQLite.
3. Update docs and commit.
