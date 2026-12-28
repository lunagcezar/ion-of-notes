# Spec 582 — Safe formula engine

## Scope and evidence

`PropertyType::Formula` and `FormulaResult` existed, but there was no evaluator:
formula properties stayed unsupported. This spec adds a deterministic, safe
expression parser and evaluator over typed property values with recursive
formula references and cycle detection.

## Acceptance and tests

- Given a formula expression with decimals, arithmetic, comparisons, boolean
  operators, parentheses, string literals and property references, when it is
  evaluated against a row, then the typed result is computed with exact
  decimal arithmetic.
- Given property references, then lookup accepts a property key/id, its display
  name (case-insensitive) and `prop("Name")`.
- Given the helper functions, then `if`, `sum`, `min`, `max`, `abs`, `round`,
  `floor`, `ceil`, `concat`, `length`, `lower`, `upper`, `contains`, `empty`,
  `and`, `or`, `not`, `toString`/`text` and `toNumber`/`value` evaluate safely
  without code execution.
- Given formula properties that reference other formulas, then they evaluate
  recursively; direct or indirect cycles resolve to `FormulaResult::Unsupported`
  rather than looping.
- Given an invalid expression, unknown property/function, wrong arity,
  division by zero or type error, then the computed value is `Unsupported` and
  the public evaluator returns a typed error.
- Given a row cell or schema edit, when values are recomputed (including before
  server view queries and desktop rendering), then dependent formula values
  update; cycle detection leaves both cycle members unsupported.
- Given the desktop schema editor, then a formula property can be created and
  its expression edited.

## Plan

Add `model/formula.rs` with a tokenizer/parser/AST/evaluator and a fixed
function table, wire recomputation into database normalization/mutations and
the desktop schema editor, add model and server-query regressions, and document
the behavior.
