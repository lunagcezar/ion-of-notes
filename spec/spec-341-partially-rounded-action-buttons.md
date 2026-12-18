# Spec 341 - Partially rounded action buttons

Return all action buttons to a consistent partial corner radius (the shared
8 px action radius), matching the earlier button style. Fully rounded pill
ends remain reserved for tab controls (such as database/table view tabs and
the sidebar tab strip), not title-bar tabs.

## Acceptance criteria

- Given every `ButtonStyle` action variant (`Primary`, `Small`, `Danger`,
  `Dropdown`), when rendered through `action_button` or `primary_button_auto`,
  then it uses the shared partial action radius instead of half-height pill
  ends.
- Given tab buttons (`tab_button`, `tab_button_with_detail`,
  `animated_icon_tab`), when rendered, then they keep their pill ends.
- Given the title-bar tabs, when rendered, then they keep their existing
  partial radius (`TAB_RADIUS`).

## Test scenarios and plan

1. Update the shared-button regression test to assert action buttons use
   `ACTION_BUTTON_RADIUS`, tabs keep pill ends and no `PrimaryPill` remains.
2. Remove `Primary` from the pill-radius branch and align
   `primary_button_auto` to `ACTION_BUTTON_RADIUS`.
3. Update UI guidelines and the historical spec 332 note; run UI, formatting
   and documentation checks.

## Verification

- `ButtonStyle::Primary` and `primary_button_auto` now use
  `ACTION_BUTTON_RADIUS`; `ButtonStyle::Tab` and `ButtonStyle::AnimatedTab`
  keep half-height pill ends, and title-bar tabs keep `TAB_RADIUS`.
- `cargo test --test ui action_buttons_share_partial_radius_and_tabs_keep_pill_ends`
  passes.
