---
name: performance-engineering
description: Measure Rust latency, frame time, memory or throughput, investigate regressions and set comparable budgets. Use for optimization or benchmark design.
---

# Establish the workload first

1. Identify a user-visible symptom, operation boundary and representative workload. Define success before optimizing. Choose a primary metric and a countermetric, such as input latency and peak allocation. Separate cold start, first mutation and steady state.
2. Reproduce in a fixed fixture. Record commit, toolchain, profile, target, CPU, thread count, device power mode, OS, dataset size, seed, warm-up, sample count and command. For graphics record GPU, refresh rate, render resolution and quality settings. On mobile record thermal state and throttling across runs. Use release builds for user-facing budgets. Keep profiling instrumentation consistent. Use [the report](references/report.md).
3. Measure baseline and candidate on equivalent environments. Report distributions and units. A 60 Hz frame has about 16.7 ms for all work. Inspect missed frames and long stalls as well as averages. For storage distinguish queued, accepted and durable. For lock contention correlate waits and hold time on the same operation.
4. Profile before changing a boundary. Form one falsifiable hypothesis, change one cause and repeat the same measurement. Preserve correctness checks, including replay or reopened content. If asked only for analysis, stop before edits.
5. For CI classify incompatible environments, missing scenarios, changed units and insufficient samples separately from regressions. Use the same environment key for lookup and comparison. Report bootstrap as a new baseline. Keep approved baseline changes traceable. Do not silently relax a budget or replace a failing baseline.
6. Report raw artifact locations, limitations, cost trade-offs and whether the change met its goal. Keep timing comparisons out of deterministic correctness tests. For requested fixes follow [batch delivery](../project-sdd-workflow/SKILL.md#batch-delivery).
