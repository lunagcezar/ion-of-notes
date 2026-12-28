# Spec 581 — Exact decimal number values

## Scope and evidence

The audit found number properties, formula results and rollup results stored
as `i64`, preventing fractional values for finance, measurements and tracked
hours. This spec replaces numeric storage with an exact fixed-point decimal
while preserving JSON number compatibility.

## Acceptance and tests

- Given decimal text such as `12.50`, `-0.125` or `1e-3`, when parsed, then it
  normalizes to a canonical decimal with at most nine fractional digits and
  rejects invalid input or excess precision.
- Given two decimals, when added, subtracted, multiplied, divided or compared,
  then arithmetic is exact for decimal values (for example `0.1 + 0.2 = 0.3`)
  and division rounds to nine fractional digits.
- Given a number property value, when serialized and deserialized through
  JSON, then the number remains a JSON number and round-trips exactly.
- Given numeric filters and sorts in views, then fractional thresholds and
  ordering work through the shared decimal type.
- Given the desktop number cell, when the user types a fractional value, then
  it is stored as a decimal instead of being truncated or rejected.

## Plan

Add a fixed-point `Decimal` value type with serde support, use it for number
property values, formula/rollup numeric results and numeric view filters,
update the desktop cell parser, and cover parsing, arithmetic, JSON round-trip
and fractional view filtering/sorting.
