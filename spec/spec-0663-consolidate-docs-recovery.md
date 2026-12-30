# Spec 0663 — Consolidate E2EE documentation, recovery evidence and release status
> Historical note (spec 0691): the production-blocked status recorded here was superseded by spec 0670 (production supported by project decision with disclaimer; independent audit remains outstanding verification).

## Purpose and evidence

R19-11 found contradictory E2EE claims: the guide said desktop encrypted page
sharing was unavailable while later describing its implemented workflow, and
the editor section still implied only the legacy workspace-key mechanism.

## Scope

Update `docs/security/e2ee.md` with one current feature-status matrix, align
the editor/sharing sections with the implemented snapshot/MLS model, remove
duplicated stale text, and consolidate recovery and release-gate evidence from
specs 0644–0662. Add a docs regression test preventing the contradiction or
duplicate line from returning.

## Acceptance criteria

- Given `docs/security/e2ee.md`, then it contains the single status matrix
  covering title/text editing, MLS sharing (experimental), readmission, missing
  features and blocked production E2EE.
- The retired "sharing unavailable until group changes" contradiction and the
  duplicated editor sentence are absent.
- Recovery evidence links specs 0645, 0660, 0661 and 0663 and keeps
  independent cryptography review/recovery drills as external gates.
- Historical specs remain dated history and are not rewritten.

## Test scenarios

New docs test `e2ee_status_matrix_is_current_and_non_contradictory`;
existing documentation/link/table/whitespace tests.

## Verification

`cargo test --offline --test docs` passed (17 tests).
