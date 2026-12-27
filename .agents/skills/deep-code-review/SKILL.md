---
name: deep-code-review
description: Use to conduct a new deep code review or assess or standardize another report when the user requests analysis. Produce an evidence-backed report. Route supplied reviews for implementation to $project-review-delivery.
---

# Deep code review round

For a supplied review without a narrower instruction, use
[review delivery](../project-review-delivery/SKILL.md) directly. When asked
to review and fix, complete the assessment first, then hand the finding IDs
and evidence to that workflow in the same turn. For review-only requests,
leave the repository unchanged.

Read [references/review-format.md](references/review-format.md) before writing the report.

## Choose the review profile

Match scope to the request. For architecture trace ownership and dependencies.
For UI or mobile inspect input, accessibility and resume. For games verify a
replay, scene restart and asset lifetime. For persistence interrupt a write and
reopen. For performance compare matching fixtures. For defensive assurance
check documented controls and privacy boundaries. For release inspect the
actual package. Label untested areas. In another repository use its conventions
and omit unavailable historical comparisons.

For every high-impact change, combine it with an adjacent feature. Vary order,
initialization and failure timing. Check the result after the next operation
or restart. Preserve finding IDs and distinguish a fixed original case from
a failing follow-up.

When an adapter claims ownership, isolation, ordering or idempotency, verify
the final durable application result under an interrupted operation. A
coordinator-level assertion alone is not sufficient evidence; use
`$distributed-systems-correctness` for the design and testing checklist.

For batches dominated by optimizations, verify that the optimized component
remains the dominant contributor to the complete operation. Identify work
immediately before and after the measured component (coordination, snapshot
reconstruction, authorization, serialization, background processing), require
fixture-cardinality assertions, and do not accept a scenario name as proof of
its intended workload. Review phase breakdowns when allocation and latency move
in opposite directions. Check optimization equivalence explicitly: warm/cold/
peer-invalidated/recovery projection states must be measured separately, load
counts asserted, incremental CRDT edits distinguished from full-state updates,
and p95 computed from meaningful samples (>=20, nearest-rank) rather than the
maximum of a handful.

For caching and projection optimizations, verify provenance and failure
isolation: snapshot plus revision markers from one transaction, write-returned
revisions, authoritative generation advancement for same-logical-version
mutations, candidate-state persistence with install-after-durable-success, and
mandatory recovery/fail-closed behavior after failed or uncertain writes.
Exercise rejected operations through a follow-up read, an unrelated successful
write and a restart; a coordinator-level success check without durable final
state is insufficient.

Also review **combinations of guarantees** (migration + pending publication,
snapshot + active writer, lease fencing + shared expected revision, database
clock + blocking lock, worker generation + renewal crossing expiry, event reset
+ slow/fast consumer, incremental writes + large workspace, desktop clock +
network delay). For intermittent tests, check whether test time advances with
frame count or depends on thread scheduling; require explicit clocks, barriers,
database locks and diagnostic failure reasons before accepting a reproof.
Check compensation identity within one ownership generation (successive
renewals), bounded/classified cleanup with deferred recovery, and maintenance
discovery budget/termination rather than only the happy path. For gate evidence,
retain complete failed-suite logs and run `git diff --check` against the merge
base (the working tree alone misses whitespace already committed in the range).
When timing tests use blanket upper bounds far larger than the configured
deadline, separate rejection, completion and cleanup assertions around explicit
delay and budget values.

## Establish the review baseline

- Identify the reviewed commit (or range), the previous reviewed commit, the specs covered and the diff size from git. Read `docs/review-response.md`, `docs/review-findings.md`, recent ADRs and the relevant specs to recover earlier findings, scores and pending proposals.
- If the previous review baseline or score history is unavailable, say so and adapt the comparison tables to the evidence that exists. Never invent earlier scores or prior-round results.
- Use the repository graph tools (Graphify, Serena, Code Review Graph) when they are available. If one is unavailable, state that and trace the code directly. Verify every conclusion in the current source; the graph may be stale.

## Collect evidence

- Run the project's standard test suite and record the exact command, counts, failures and exit code. Run optional benchmarks, native captures, smoke tests or external-store tests only when the review scope calls for them; list what was not run.
- For each finding, separate `Reproduzido` from static inspection, benchmark evidence, architectural observation and documentation drift. A finding is `Reproduzido` only after a targeted test or command actually failed.
- When a temporary investigative test is useful, build it against the public API in an isolated fixture, record the observed failure (expected versus actual), and remove the temporary file before finishing unless the user asked to keep it. Report that it was removed.
- Cite real files with line references using repository-relative links. Keep code excerpts short and relevant; use tables or small text diagrams when they make the failure mode or contract clearer.
- Do not modify production code, tests, docs or git history in a review-only request. Do not write tentative findings into the repository unless the user asks for that; later fixes belong to `$project-review-delivery` with specs, tests, `docs/review-response.md`, `docs/review-findings.md` and ADRs updated as applicable.
- Propose specs in the roadmap using the next free numbers found in `spec/`. Label them as proposals, not implemented work, and note any earlier proposal that is missing from the checkout.
- Write the report in the language the user requests. The canonical project format is Portuguese; keep identifiers, paths, commands, status labels and code verbatim.

## Follow the report format

Use the section order and tables in [references/review-format.md](references/review-format.md):

1. Header metadata for the analyzed commit, previous review, specs, diff size, standard suite and any investigative test.
2. Opening summary: overall evolution, main challenge, what was executed and what was not.
3. Evolution scores table and maturity summary (only include review columns with real recorded scores).
4. Verification of previous recommendations, including missing specs.
5. Findings table with ID (`R<round>-NN`), problem, severity and evidence type.
6. Deep dives for each affected area, with severity, status, relevant files, code/diagrams, scenario, observed result, scope limitation, recommendation and required tests.
7. Performance, architecture, code quality, UI/UX, security and test strategy sections as applicable.
8. Documentation updates actually made by the review (or explicitly none) and command checks such as `git diff --check`.
9. Phased roadmap with proposed specs and priorities.
10. "O que eu faria diferente nas próximas revisões" when a repeated review pattern calls for specialized review tracks.
11. Final verdict with a round-summary table and prioritized recommendations.

Keep every section proportional to the change being reviewed. Do not pad the report with generic advice, unverified claims or repeated findings. State clearly when a section was not evaluated.
