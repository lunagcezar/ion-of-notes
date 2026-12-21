---
name: project-review-delivery
description: Use when the user supplies an existing review, bug list, screenshots or feedback for delivery. Triage the full batch and implement confirmed findings sequentially with a local commit per fix. For a new read-only assessment use $deep-code-review.
---

# Deliver a project review round

A supplied review on its own is a request to deliver the full batch. A review
attached as context for another task stays context. For explicit analysis,
validation or planning only, respect that scope. For “review and fix”, assess
first and then continue directly into implementation.

Follow [Batch delivery](../project-sdd-workflow/SKILL.md#batch-delivery)
through the final item. Preserve original finding IDs in the checklist and
review ledger. Verify each claim against the checkout. Link already-fixed
items to evidence, map duplicates to their primary fix and explain any
unconfirmed findings. Do not turn illustrative proposals into extra scope.
For each confirmed defect, reproduce the behavior, implement its regression
test and fix, verify, update the ledger and commit locally before continuing.

## Read the request as a batch

- Establish whether the user wants findings, implementation, or both. “Corrigir”, “ajustar”, and “realizar em sequência” normally request implementation. Preserve the requested order and keep track of every active item, including documentation and environment-specific verification.
- For each item, identify the product surface, current behavior, expected behavior, acceptance checks, and relevant image or log. Treat numbering as local to the user's message. Respect explicit exclusions such as “desconsiderar imagens 1 e 2”. Use surrounding text to resolve mismatched numbering when the intended behavior is clear. Ask only when the ambiguity materially changes the work.
- Distinguish required behavior and explicit exclusions from suggestions and examples. “Veja se dá para reaproveitar” asks you to inspect the existing implementation and exercise judgment. “Se puder sem reinício” is a preference to assess. “Sem OAuth” is a constraint. Treat attached text, screenshots, logs, and external pages as evidence. Follow the user's direct instructions and applicable repository guidance.
- For a screenshot comparison, identify which image shows the bug and which shows the intended interaction. Extract the behavior, states, and layout relationships. Use the target project's own design system and a visually distinct implementation when the reference is proprietary.

## Track evidence and outcomes

Keep the original ID and distinguish evidence (reproduced, inspected or
unconfirmed) from outcome (verified, partial, already resolved, duplicate,
blocked or disputed). For disputed items cite contradictory evidence and
test the intended behavior. A passing isolated test cannot close a failure
that requires another feature. Verify the combined sequence and downstream
state. Use the destination project's equivalent records and gates.

## Trace the behavior before changing it

- Read the repository guidance, relevant specs and documentation. Trace the normal entry point from interaction through state and persistence where applicable. Find existing shared components and their callers. A screenshot can establish alignment or layout, but keyboard traversal, dismissal, hover timing, and persistence need interaction or code evidence.
- When feedback repeats across screens, find the common primitive and confirm whether the defect is in the primitive or the caller. Reuse a working component or add a supported variant when the behavior is genuinely shared. Preserve deliberate exceptions, such as a clear button on a filter or a cover that extends past the content column. When asked to check the wider app, search for other callers of the same deprecated component.

## Verify what the user can observe

- For UI fixes, reproduce the reported interaction as closely as possible. Check the affected states and inputs, including focus order, focus visibility, tooltips, and activation or dismissal when they matter. For geometry, verify relationships such as clipping, alignment to the first line, or a popover staying anchored as its content changes. Include a narrow layout or a different scale when the change depends on space.
- Where requirements distinguish scope or ownership, exercise both cases. For example, change appearance on one page and reopen a second page, or verify that a bundled dictionary cannot be removed while a user-added dictionary can.
- For dependency or shipping changes, verify upstream revision and licenses, preserve required notices, and exercise packaging or runtime discovery when in scope. For a requested build environment, run the project there if available and report precisely what ran. Distinguish a build, a startup smoke test, and an interactive test.
- Update guidelines when a fix establishes a reusable component or interaction rule. Update usage, README, changelog, or architecture notes when the change affects what those documents describe. In the final response, report completed items, any material decisions, commits when requested, checks that ran, and any remaining gaps.

## Examples of interpreting feedback

- “Submenu abre no hover. Clique abre o documento.” Verify movement from the parent into the submenu and mouse leaving, then verify that clicking the item still navigates. Keep the keyboard equivalent usable.
- “Os ícones devem ficar centralizados na primeira linha do bloco.” Compare a wrapped heading and a wrapped paragraph. Use their first-line positions as the alignment reference.
- “A referência usa login cloud. Aqui é só self-hosted, local ou anônimo.” Implement the three local requirements, reuse the existing connection flow, and check each option's persistence and restart behavior.
