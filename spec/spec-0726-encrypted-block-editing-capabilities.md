# Spec 0726: Unified encrypted block editing capabilities

## Purpose and scope

Close R23-03: accessibility treated every encrypted block as plain-text
editable, and SetValue called `Block::apply_plain_text`, replacing multi-span
or formatted rich text with one plain span. Add one model-level plain-text
editing capability and use it in graphical rendering, accessibility
projection/actions and command validation.

## Evidence used

- R23-03 reproduction: bold + plain spans became one plain span after
  accessibility edit and SQLite reopen.
- Specs 0688/0715 encrypted editor accessibility and save policy.

## Acceptance criteria

- **Given** a block with multiple spans, bold/italic annotations, a link, a
  mention or an equation, **then** `Block::supports_plain_text_editing()` is
  false and accessibility exposes it read-only with no SetValue action.
- **Given** a formatted block, **when** a SetValue action is attempted, **then**
  it is rejected and the rich text remains unchanged.
- **Given** a standard plain block, **then** graphical and accessibility
  editing continue to work.
- **Given** a non-E2EE formatted block, **then** general accessibility also
  preserves rich text.

## Test scenarios

- `tests/model.rs`: `block_plain_text_editability_preserves_rich_content`
- `tests/accessibility.rs`:
  `accessibility_represents_encrypted_editor_projection_and_actions`
  (formatted block read-only and rejected SetValue)

## Plan and task list

1. Add the shared `Block::supports_plain_text_editing()` policy.
2. Use it in encrypted graphical rendering, accessibility projection/actions
   and general accessibility SetValue.
3. Extend accessibility and model regressions.
4. Run suites; update docs.

## Verification

- Formatted block is exposed read-only; SetValue returns false and value stays
  unchanged; model policy test passes.
