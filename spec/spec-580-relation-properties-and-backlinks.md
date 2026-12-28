# Spec 580 — Relation properties, relation cells and backlinks

## Scope and evidence

Relations existed in the property model and v2 DTOs, but the desktop schema
editor could not create a relation property and relation cells could not link
rows or show target titles. The conlang lexicon needs words linked to roots and
examples.

## Acceptance and tests

- Given two data sources, when a relation property is created with a target
  data source and cardinality, then the target must exist and every row gets an
  empty relation value.
- Given a row and relation property, when targets are assigned, then only rows
  from the configured target data source are accepted, duplicates are rejected,
  single-valued relations reject more than one target, and canonical page refs
  are stored.
- Given a relation property, when its target data source or backlinks are
  requested, then the target data source resolves and backlinks report the
  source row and property id.
- Given the desktop schema editor, when the user chooses the relation type and
  a target data source, then the property is created; relation cells display
  target titles and update links through single/multi selection.

## Plan

Add relation creation, assignment, target resolution and backlink lookup to the
domain operations, cover them in properties tests, extend the desktop schema
and relation-cell editors with target selection, and document the behavior.
