# Spec 617 — Reject conventional editor writes in encrypted workspaces

## Scope and evidence

Review R18-01 identified a gap in the shipped flow. Reject conventional editor writes in encrypted workspaces.

## Acceptance and regression scenarios

Given an encrypted desktop catalog entry, when page creation, import or a conventional snapshot is submitted, then reject content before recording history and verify the empty workspace after SQLite reopen. Keep empty catalog switches possible.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_workspace.

Red: The desktop client accepted a conventional page.
Green: targeted gate passed. SQLite reopen covered in the regression.
