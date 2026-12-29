# Spec 0637 — Documentation layout and review evidence

## Scope and evidence

The spec catalog has reached 636 entries. The documentation root contains
29 architecture decisions alongside guides and review evidence. The R18
evidence repeats material in two review documents and a standalone report.

## Acceptance and test scenarios

- Given a spec in the catalog, when its file is resolved, then its filename
  has a four-digit identifier and all repository links still resolve.
- Given an architecture decision, when a contributor navigates from the
  documentation index, then the record is in the dedicated ADR directory.
- Given any R18 finding, when a contributor looks up its disposition, then
  the review ledger contains one evidence row and the finding report links
  to that ledger. Local checks and outstanding release criteria remain visible.
- Given a contributor entering through README, AGENTS or the SDD skill, when
  following the documentation guidance, then the new paths and convention apply.

## Plan

Add a filesystem and ledger regression to the documentation gate. Relocate
the records and guides, rewrite references, and consolidate the R18 evidence.
Run the portable documentation gate. This change has no executable startup or
persistence seam that requires a runtime smoke test.

## Verification

Targeted documentation gate and link checks.

Red: the documentation regression found three-digit filenames in the old
catalog. Green: all 16 portable documentation tests passed with the rebased
links, directory layout and review ledger. `cargo fmt --all --check` and
`git diff --check` passed. The all-targets suite passed with loopback access
before the redundant R18 documentation assertion was consolidated into the
portable gate. The sandboxed run reported socket permission failures.
