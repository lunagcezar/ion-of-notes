# Spec 0842: Normalize page revisions before producing responses and receipts

## Purpose and scope

Close R33-04. Page PATCH determines whether content changed ignoring the edit
token before constructing the response, and create/duplicate/import initialize
server-owned revisions before response/outcome preparation. Returned DTOs match
the persisted state and remain immediately usable for subsequent PATCHes.

## Evidence used

- R33 case A: no-op PATCH returned revision 1 while persisted revision stayed
  0; next legitimate PATCH using the returned token failed stale.
- R33 case B: duplicate of revision-1 page returned inherited revision 1 while
  persisted new page was 0.

## Acceptance criteria

- **Given** a no-op PATCH, **then** response revision equals persisted revision
  and a later edit using that response succeeds.
- **Given** duplicate/create/import, **then** returned revision equals server
  policy (tombstone-aware) and subsequent GET/PATCH agree.
- **Given** prepared mutation response/receipt, **then** it uses normalized
  revision before durability outcome.

## Test scenarios

- `tests/client.rs::mutation_responses_return_normalized_page_revisions`
- Existing stale revision/replacement suites.

## Plan and task list

1. Normalize PATCH revision by content comparison before response and write.
2. Normalize create/duplicate/import revisions before response preparation.
3. Verify red/green and commit.

## Verification

- Red test failed: no-op response returned revision 1 while GET returned 0.
- Green: no-op, content PATCH, duplicate and copy PATCH responses matched GET
  and persisted revisions.
