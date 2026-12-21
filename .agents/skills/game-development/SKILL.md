---
name: game-development
description: Build or review an original Rust game, simulation or playable vertical slice. Use for rules, input mapping, rendering, deterministic tests, asset management and saves.
---

# Deliver a playable loop

Start with [the game outline](references/game.md). Identify the player decision, challenge, controls, feedback and end or reset condition. Honor supplied assets and usage rights. Use original creative expression and maintain asset credits.

1. Compare engine options against actual target support, input, rendering, packaging, iteration time and deterministic testing. Verify uncertain capabilities with a runnable spike. A small game can use direct state. Adopt ECS when data volume or scheduling warrants it.
2. Write a failing behavioral test for a rule. Convert physical input to semantic actions. Keep simulation decisions independent of screen coordinates and render cadence. For real-time physics define a simulation step, catch-up bound and pause policy. For turn-based games advance on accepted actions.
3. Record initial state, seed, version and ordered actions for replays. Control ordering and clocks. Compare meaningful state with appropriate numeric tolerances. State the supported determinism boundary, especially across architectures.
4. Make one round playable early with readable silhouettes, immediate feedback and a working restart. Where applicable, verify collision boundaries, input remapping, audio mute, loading failures, scene teardown and repeated restarts. Check controller disconnect and mobile suspend where supported.
5. For persistent games, version saves. Test interrupted writes and restoring a meaningful game state. Test migration when a previous format exists. Keep an existing good save recoverable on migration failure.
6. Measure frame time, simulation cost, allocations and scene transitions on representative hardware. Verify packaged asset paths and notices. Continue through the remaining [implementation batch](../project-sdd-workflow/SKILL.md#batch-delivery).
