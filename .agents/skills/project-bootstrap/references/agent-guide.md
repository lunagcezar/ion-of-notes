# Adapting AGENTS.md to a new repository

Use these sections as a starting point. Fill them with verified project facts and omit unused sections.

## Product and constraints

Summarize the primary user journey, supported targets, offline expectations and exclusions. State whether the work is original or clean-room. Identify permitted evidence and the provenance register when relevant.

## Structure and decisions

Name the entry point, owner of durable state, input and rendering boundaries, and where platform services are wired. Link the decisions that explain trade-offs. Document time, coordinate and text units where they cross APIs.

## Delivery

For implementation batches, list every requested item and dependency. Use one focused spec cycle per fix or feature. Reproduce defects or establish a failing acceptance test, implement, verify, update affected docs and commit locally. Continue automatically unless scope says otherwise. Keep unrelated edits out of commits. Push only by explicit request.

## Verification

List commands actually run from a clean checkout for build, tests, formatting, lint, packaging and relevant platform smoke tests. State prerequisites and opt-in checks. Separate compilation, runtime and recovery evidence. Record untested platforms honestly.

## Navigation

Link the project brief, requirements, architecture, testing guide, decision log and applicable skills. Keep runnable examples and spec status current. Record lessons from failures with a regression test and the decision they changed.
