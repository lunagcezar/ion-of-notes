# Spec 584 — Offline conflict resolution across checkpoint resets

## Scope and evidence

After a CRDT checkpoint generation reset, same-block text conflicts previously
favoured the local text unconditionally and non-text page edits could resolve to
the authoritative checkpoint snapshot (R15-08 residual). The audit called out
the meeting-text example and the loss of offline structural/property changes.

## Acceptance and tests

- Given a base block text and non-overlapping local and remote edits, when a
  checkpoint reset is rebased, then both edits merge into the block, the local
  and remote copies are preserved and no conflict is reported.
- Given overlapping local and remote text edits, then the local offline text is
  kept and an explicit conflict record carries the base, local and remote copies.
- Given an offline page property change while the remote property is unchanged,
  then the local value is kept; if both changed differently, the local value is
  kept and an explicit conflict record preserves the remote value.
- Given a locally created block or non-text block change, then it survives
  rebasing and is included in the additional merged document update.
- Given a local deletion of an unchanged remote block, then the deletion is
  respected; if remote changed the block, the remote block is kept with a
  conflict record.
- Given merged title/properties/structure, then the reset result carries an
  additional update and the desktop dispatches it with the new generation.

## Plan

Replace the local-wins text rebase with a character-edit three-way merge,
merge title, block structure and property maps recursively against the base and
server checkpoint, emit explicit conflict records, return the combined metadata
update, and cover merging, overlapping conflicts, property preservation and
new-block preservation in `tests/ui_crdt.rs`.
