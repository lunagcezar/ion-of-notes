# ADR-033 — Operational capacity without legacy commercial plans

## Status

Accepted (2027-01-01, spec 0811).

## Context

The server originated as a clean-room reproduction with a small internal
`Plan::{Free, Business, Enterprise}` model used only for rate/block limits.
The product is now self-hosted and the standing product rules explicitly avoid
presenting commercial editions, upgrade cards or plan-feature tiers. R31
recommended formally evaluating removal of the legacy commercial plan model:
self-hosted deployments should describe server capacity and operator-configured
budgets rather than sell a commercial upgrade.

## Decision

1. Remove commercial-plan wording from product and API surfaces. The
   block-capacity error now reports configured server capacity, not an upgrade
   path.
2. Treat capacity as deployment configuration: request/workspace rate budgets,
   optional lifetime block ceilings and storage/upload quotas belong to the
   self-hosted administrator's operational profile.
3. Retain the existing `Plan` enum temporarily as an internal compatibility
   profile mapping for current tests, persisted configuration and API-version
   compatibility. It no longer represents a product edition or billing tier
   and must not appear in UI copy or error guidance.
4. In a follow-up migration, replace internal plan selection with an explicit
   `ServerCapacity` configuration (per-connection/per-workspace rate limits,
   optional block capacity and quota values, default from deployment
   configuration). Keep decoding old configuration values until the next
   contract-breaking major version, then delete the legacy enum.
5. Hard technical limits (request size, rate limiting, upload safety, storage
   validation and block-element bounds) remain independent of commercial
   tiers and continue to fail closed.

## Consequences

- Self-hosted operators see capacity errors that describe server limits and
  can configure generous or restricted deployments without implying a paid
  tier.
- Existing tests/clients using `Plan::Business` continue to work during the
  compatibility window; no wire break is introduced by this ADR.
- Future capacity work must extend deployment-configured operational budgets
  rather than reintroducing commercial edition concepts.
