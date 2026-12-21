# Reproducible performance report

Record the question, predeclared budget, operation start and end, fixture revision and expected output. Include the exact command and environment from the skill. Preserve raw samples alongside the summary.

| Scenario | Unit | Samples | Baseline | Candidate | Change | Budget | Verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Example, warm input p95 | ms | 1000 per build | 20 | 15 | −25% | ≤16 | Meets target |

Use (candidate − baseline) / baseline for relative change when the baseline is positive. Report absolute change for zero baselines. Identify whether higher or lower is better. Mark noisy or incomparable results inconclusive. For games include a fixed replay, camera and scene. For apps include input size, cache state and concurrent operations. Record what changed, what stayed constant and which follow-up would disprove the diagnosis.
