# Spec 574 — Documentation truth and current limitations

## Scope and evidence

The external audit at commit `41eac84` found the README still claimed a
multi-node editing defect that the project had already fixed in spec 461. The
documentation hub also ended its status at spec 572 while spec 573 already
existed. Documentation must not contradict the current review ledger or spec
catalog.

## Acceptance and tests

- Given the current review ledger, when a reader opens the README limitations
  section, then multi-node is described as supported with explicit operational
  prerequisites and without the obsolete duplication warning.
- Given the spec catalog, when a reader opens the status sections, then spec
  573 is listed and the current range includes it.
- Given the repository, when the documentation gate runs, then all Markdown
  links, tables and Mermaid fences remain valid.

## Plan

Update the README limitation, add spec 573 to the spec catalog and status
range, and record the reconciliation in the changelog.
