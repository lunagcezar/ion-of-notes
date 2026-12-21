---
name: rust-architecture
description: Choose or revise Rust boundaries, framework and storage for an application, game, library or service. Use when a design decision has meaningful alternatives.
---

# Choose the smallest sufficient architecture

Start with target constraints and a concrete operation. Trace input → state transition → effects → output. Name the owner of each state, its lifetime, concurrency model, failure policy and test seam. Preserve existing conventions unless a demonstrated problem warrants change.

| Workload | Initial shape | Reason to grow |
| --- | --- | --- |
| Small tool or library | One crate, private modules and a small facade | Separate packaging, stability or reuse needs |
| Offline app | Model, editor state and storage adapter wired at startup | Multiple platforms or independently failing storage |
| Network client | Typed client, explicit operation ownership and server acceptance | Retry, offline drafts or synchronization |
| Game | Simulation, input actions, presentation and asset lifetime | Interacting entity populations or engine scheduling justify ECS |
| Service | Use cases and durable state with transport adapters | Measured contention or independent deployment needs |

For each consequential choice, compare viable options against the same platform, accessibility, packaging, maintenance, licensing, performance and testability constraints. Verify uncertain platform support using official sources and a small runnable experiment. Record the decision in [the ADR outline](references/decision.md).

Keep domain rules independent of framework and I/O where practical. Start with concrete functions. Introduce a port for real substitution, isolation or testing needs. Prefer private fields for invariants, narrow visibility and typed errors that preserve cause and recovery choices. Document cancellation versus loss of a receiver, coordinate and time units, and ownership across restarts. Avoid importing a network, database or distributed architecture just because a reference used it.

Verify one normal interaction, one interrupted operation and one boundary case through a public interface. Hand off to [the implementation workflow](../project-sdd-workflow/SKILL.md) with the test plan.
