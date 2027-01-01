# Spec 0811: ADR replacing legacy commercial-plan semantics with operational capacity

## Purpose and scope

Close the R31 recommendation to formally evaluate removal of the legacy
commercial plan model. ADR-033 records the decision: self-hosted capacity is
deployment configuration (rate/block/storage budgets), commercial upgrade
wording is removed from error guidance immediately, and the `Plan` enum remains
only as a temporary compatibility profile until an explicit
`ServerCapacity` configuration migration.

## Evidence used

- R31 §R31-10 product-decision recommendation: self-hosted project should not
  center commercial plans/upgrade messaging.
- Existing `Plan`/`RequestBudget` limits and API contract.

## Acceptance criteria

- **Given** a block-capacity rejection, **then** the error message describes
  configured server capacity and contains no "upgrade" or commercial "plan"
  wording.
- **Given** ADR-033, **then** it records immediate neutral messaging,
  deployment-configured capacity direction, compatibility window for `Plan`
  and independent hard technical limits.
- **Given** existing limit behavior, **then** rate/block boundary tests remain
  unchanged apart from neutral copy.

## Test scenarios

- `tests/limits.rs::block_limit_message_uses_neutral_server_capacity_not_commercial_upgrade`
- Existing block-limit/paid-plan compatibility tests.

## Plan and task list

1. Add red neutral-capacity error message regression.
2. Write ADR-033, update API error copy and documentation catalog link.
3. Run limits tests and commit docs.

## Verification

- Red observed: error contained "Upgrade its plan".
- Green: current error reports configured server capacity without commercial
  wording; existing limit tests pass.
