# Spec 0691: Separate product support from technical verification in docs

## Purpose and scope

Close R20-14. Docs still described the retired `/app` browser editor in
AGENTS.md, README still claimed Android IME/TalkBack checks were pending, and
historical R18/R19/ADR wording still treated the independent cryptographic audit
as a production blocker despite the spec 0670 production decision. Keep dated
history while making current product support and technical verification
unambiguous.

## Evidence used

- R20-14 inspection: AGENTS.md browser UI line, README Android pending line,
  ADR-030 decision 5, review-response R18/R19 ledger wording, historical specs
  0611/0652/0663.

## Acceptance criteria

- AGENTS.md describes the minimal administrative portal at `/` and `/admin`
  and no longer calls `/app` the browser UI.
- README Android status reflects completed specs 0675–0680 and packaging
  verification, leaving only the independent cryptographic audit external.
- `docs/security/e2ee.md` has an explicit **Product support vs technical
  verification** table: production supported by project decision with
  disclaimer; independent audit and external recovery drills are outstanding
  verification items, not a deployment gate under spec 0670.
- ADR-030 carries an amendment and historical specs keep dated supersession
  notes; the R18 ledger keeps the historical blocked gate phrase with a clear
  supersession note.

## Test scenarios

- `tests/docs.rs`: `r20_release_policy_and_documentation_are_consistent`
  plus all existing docs gates.

## Verification

- `cargo test --no-default-features --test docs`
