# Spec 359 - Filtered list pagination and cursor semantics

Make the v2 pagination contract explicit and correct for filtered collections:
`has_more`, `next_cursor` and page sizes must describe the filtered result set
(not the total workspace), with deterministic ordering and rejection of cursors
used with a different filter/sort.

## Purpose and scope

- Audit every v2 list endpoint that supports filtering/sorting/pagination
  (pages/search results, comments, blocks/children, views, databases, users,
  files, webhooks, etc.) and align cursor encoding/decoding with shared helpers.
- Define cursor fields to include a query fingerprint (filter/sort/scope),
  stable keyset tiebreaker (e.g., id/version) and page size; reject malformed,
  tampered or query-mismatched cursors with the documented 400 error.
- Ensure `has_more` is computed from the filtered/indexed query without
  materializing unrelated collections, and filtered results are correct when
  pages are added/removed between requests.
- Document whether snapshot-consistency guarantees apply across pages and how
  stale/reset cursors behave; keep `page_size` validation and limits existing.
- Out of scope: offset pagination, total-count endpoints, cross-workspace
  pagination, multi-node snapshot isolation.

## Evidence

- `src/server/pagination.rs` owns list envelopes, opaque cursors and
  `page_size` validation; `tests/pagination.rs` covers base behavior.
- `docs/api-contract.md` documents list/pagination responses and limits.
- The product review notes `has_more`/cursor reflect the filtered set, not the
  total workspace; views/data-source queries already materialize only the
  requested window (spec 118).
- Authorization/projection rules filter resources before serialization
  (`docs/security/authorization.md`).

## Acceptance criteria

- Given a filtered collection with more matches than `page_size`, when the
  first page is requested, then `has_more=true` and `next_cursor` is present;
  following cursors yields all and only matching items without duplicates,
  ending with `has_more=false`.
- Given a filter with zero/one page of matches while the workspace has many
  other resources, when listed, then `has_more=false` and no cursor is returned;
  the total workspace size is never used to decide `has_more`.
- Given a cursor generated for filter/sort/scope A, when it is reused with
  filter/sort/scope B, then the request returns the documented invalid-cursor
  400 error and does not leak items.
- Given a malformed/base64-invalid/tampered cursor or invalid `page_size`, then
  the documented validation error is returned with request ID.
- Given an item is inserted or removed between page requests, then keyset
  pagination does not repeat items and either includes/excludes boundary items
  according to the documented rule; this behavior is covered by tests.
- Given authorization filtering applies, then cursors never reveal or skip into
  unauthorized resources; changing principal/session is rejected or scoped as
  documented.
- Given every list endpoint, then its docs state whether filtering is applied
  before pagination and whether the count/total field exists.

## Test scenarios (written before implementation)

1. `tests/pagination.rs`: multiple filters, last-page `has_more`, cursor
   fingerprint mismatch, malformed cursors, page_size bounds, duplicates/order
   determinism, insertion/deletion between pages.
2. `tests/views.rs`/`tests/properties.rs`/`tests/comments.rs`/`tests/web.rs`:
   endpoint-level filtered pagination including unauthorized resources.
3. Remote/client helper tests (`tests/remote.rs`): cursor round trip and error
   mapping.
4. Docs checks: `docs/api-contract.md` and relevant list schema references.

## Design

- Centralize cursor payload structs/serialization in `pagination.rs` (or a
  shared submodule) with an explicit fingerprint/hash of the normalized
  query + sort + scope; keyset comparisons use a stable tiebreaker.
- Push filtering/limits into repository/model queries where they already
  support windows; avoid cloning the entire workspace just to count filtered
  rows. If a `total` is absent, keep it absent and document that `has_more` is
  filtered-relative.
- Update all list handlers and client helpers through shared code; no behavioral
  changes to unfiltered lists beyond the corrected cursor contract.

## Plan

- [ ] Add failing pagination tests for filter/limit/cursor mismatch and
  mutation-between-pages.
- [ ] Define shared cursor envelope/fingerprint and migrate handlers.
- [ ] Align client helpers and docs/api-contract.
- [ ] Run pagination, web, model/query and remote tests.

## Verification

- All list endpoints pass filtered pagination tests; cursor mismatch/malformed
  errors are consistent; `has_more` never reflects unrelated workspace totals;
  docs match behavior.
