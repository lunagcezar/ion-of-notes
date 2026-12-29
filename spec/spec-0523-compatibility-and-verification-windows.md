# Spec 523 - Mixed-version compatibility windows and verification boundaries

## Purpose and scope

Make mixed-version and operational verification boundaries explicit in ADR-026,
deployment and multi-node guides after schema v12-v14 additions and the
fifteenth review.

## Acceptance criteria

- Compatibility matrix distinguishes:
  - old schema v8/v9 publication writers after v12-v14 migration: timestamp
    default, identity trigger and retention index protect their inserts;
  - schema-v7 nodes with no identity table: retained events are backfilled on
    migration; later inserts are captured by the schema v13 trigger; events
    evicted before migration keep at-least-once republish-once policy;
  - old binary restart after newer schema: fails closed with newer-schema error;
    rolling deployment replaces old nodes rather than restarting them on the
    migrated database;
  - current schema v14 vs last recorded Docker rolling rehearsal schema 6→11:
    v12-14 migration shapes are integration verified, full Docker rehearsal
    pending.
- `docs/adr/adr-026-publication-identity-retention.md`, `docs/operations/deployment.md` and
  `docs/operations/multi-node.md` state these windows and recovery limitations without
  claiming v6→v14 Docker operational verification.
- Current open findings remain the single current status ledger.

## Verification

`scripts/powershell/check-docs.ps1`, `tests/docs.rs`, and final gates pass.

## Residual limitations

- A fresh Docker rolling rehearsal through schema v14 remains the next
  operational verification step; physical Android checks require hardware.
