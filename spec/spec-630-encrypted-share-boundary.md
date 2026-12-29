# Spec 630 — Disable conventional sharing in encrypted desktop workspaces until group changes are integrated

## Scope and evidence

Review R18-07 identified a gap in the shipped flow. Disable conventional sharing in encrypted desktop workspaces until group changes are integrated.

## Acceptance and regression scenarios

Given encrypted mode, when opening Share, then show management and lock status without claiming rotation or offering conventional access changes. Keep conventional workspaces unchanged.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test ui share_dialog_shows_e2ee. The batch gate is cargo test --locked --all-targets.

Roadmap slots 628 and 629 remain separate proposals for pairing and automatic delivery. Spec 630 enforces the release boundary without implementing either protocol.

Red: The encrypted popover claimed automatic rotation.
Green: targeted gate passed. The headless popover displays the restriction and opens device management. Full MLS orchestration remains gated.
