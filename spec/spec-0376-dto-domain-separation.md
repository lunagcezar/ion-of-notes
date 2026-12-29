# Spec 376 - DTO/domain separation for page, database, view, file and user

Continue the DTO migration started for blocks and comments: move wire DTOs and
their conversions into `model/dto/` (or the documented DTO module) for page,
database, view, file and user families, keeping `model` public re-exports and
the external JSON/API contract unchanged. One family per commit/slice.

## Purpose and scope

- For each remaining family, split wire-format DTOs (request inputs, responses,
  projections) from domain/model types, with explicit conversions in one place;
  do not leak DTOs into domain logic or duplicate conversion logic in handlers/
  client.
- Preserve public re-exports in `model.rs`/relevant facade so existing callers
  and tests keep compiling without churn; preserve serialized JSON shape,
  defaults, omitted fields and validation errors exactly.
- Move family by family (page, database, view, file, user) with tests and
  behavior-preserving commits; update imports and conversion call sites.
- Document any intentional wire-shape mapping decisions and update
  `docs/architecture.md`/`docs/engineering/refactoring-roadmap.md`.
- Out of scope: changing API payloads, adding new fields/endpoints, extracting
  store traits, block/comment DTOs already separated.

## Evidence

- `docs/engineering/refactoring-roadmap.md` §3 defers: "Block and comment DTOs live in
  `model/dto/` with their conversions; page/database/view/file/user DTOs
  remain in their domain modules. Move the next family when its wire shape
  changes."
- `crates/ion-model/src/dto/block.rs` and `crates/ion-model/src/dto/comment.rs` show the existing
  pattern; `crates/ion-model/src/page.rs`, `database.rs`, `view.rs`, `file.rs`, `user.rs`
  hold current shapes; `docs/data-model.md` and `docs/api-contract.md` define
  wire contracts.
- `tests/model.rs`, `tests/contract.rs`, `tests/web.rs`, `tests/pages.rs` (or
  equivalents) assert serialization/behavior.

## Acceptance criteria

- Given any family after migration, when its public API/JSON is serialized/
  deserialized, then wire fields, defaults, skip rules and error behavior are
  byte-for-byte/structurally identical to before; existing serialization/
  contract tests pass with no fixture changes unless explicitly documented.
- Given the code, then DTO types and conversions live in the shared DTO module
  and handlers/client/model logic use them consistently; no duplicate conversion
  implementations remain in route handlers or UI/client where moved.
- Given the public facade, then existing imports via `model::...` still
  resolve (or a documented deprecation shim exists); no new public API is
  unintentionally exposed.
- Given each family slice, then the full test/inspection gate stays green; the
  next family starts only after the previous is complete.
- Given documentation, then `docs/architecture.md`/`refactoring-roadmap` mark
  the migrated families and any remaining ones.

## Test scenarios (written before implementation)

1. Serialization/contract tests (`tests/model.rs`, `tests/contract.rs`,
   `tests/web.rs`) per family: round-trip and legacy JSON compatibility before
   moving each DTO; compare against fixtures.
2. Client/remote tests (`tests/remote.rs`, `tests/client.rs` if present) for
   request/response encoding unchanged.
3. `tests/architecture.rs` guard if helpful: DTO module does not depend on
   server/UI; handlers do not grow duplicate conversion helpers.
4. Store round trip tests ensure domain shape persistence unchanged.

## Design

- Follow the block/comment DTO pattern: DTO structs with serde attributes,
  `From`/conversion methods in `model/dto/<family>.rs`, re-exported through the
  model facade; keep domain entity fields intact and conversion fallible where
  validation exists.
- Do not change wire behavior opportunistically; if a family reveals a needed
  wire change, handle it in a separate spec/commit with contract docs.
- Keep dependency direction `protocol -> application -> domain` clean; DTOs
  live in the domain/model boundary layer without UI/server dependencies.

## Plan

- [ ] Capture serialization fixtures/tests per family and start with page.
- [ ] Migrate page, database, view, file, user DTOs with conversions one family
  at a time; run relevant tests after each.
- [ ] Update facades/imports and architecture notes.
- [ ] Run full core/desktop gates and update roadmap.

## Verification

- Wire contract fixtures unchanged for every family; conversions centralized;
  no duplicate conversions; all tests and clippy/fmt pass; docs reflect
  migrated families.
