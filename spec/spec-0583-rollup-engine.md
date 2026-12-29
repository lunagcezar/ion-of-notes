# Spec 583 — Rollup engine

## Scope and evidence

Rollup properties had configuration and result types but no evaluator, so
relations could not aggregate data from related rows. This spec evaluates
rollups over relation targets and integrates them with formula recomputation.

## Acceptance and tests

- Given a relation property and a target property, when a rollup is configured,
  then related rows are resolved through the relation and the target property
  values are collected.
- Given the aggregation functions, then `count`, `sum`, `average`/`avg`/`mean`,
  `min`, `max`, `show_original`/`original`/`first`, `count_empty` and unknown
  functions behave deterministically; count without a target property counts
  related rows.
- Given target values, then numeric aggregation uses exact decimals; date
  min/max returns the earliest/latest date; show-original returns the target
  value array; invalid or mixed unsupported values resolve to `Unsupported`.
- Given a rollup cycle through self-related rows, then recursive evaluation
  terminates with `Unsupported` instead of looping.
- Given a formula referencing a rollup property, then recomputation evaluates
  rollups before formulas and refreshes rollups again when target formulas
  change.
- Given the desktop schema editor, then rollup properties can be created and
  configured with relation, target property and function selectors.

## Plan

Add `model/rollup.rs`, integrate a rollup pass into workspace recomputation,
add rollup creation/configuration operations and desktop controls, and cover
aggregations, decimal results, formula integration and cycles in integration
tests.
