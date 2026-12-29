# ADR-018 — Desktop save and transition guarantees

Status — Proposed after review of 0c0a480

Specs 222–246 improved ordered writes, scoped state and snapshot cost. A worker
can only drain jobs already submitted. An ordinary rollback cannot run after
process termination.

Keep the existing coordinator. Before closing, resolve pending edits and
observe local durability or remote completion while the window can still
offer recovery. Before replacing the active document, checkpoint the departing
workspace under its current selection or retain a recoverable journal.
Publish the new selection only after the target is durable.

This adds work at transitions. Keep it off the normal typing path.
Verify with controlled storage failures, delayed remote replies and restart
between writes. See [review findings](../review-findings.md).

## Follow-up at b3f44ca

The departing workspace checkpoint and acknowledged close are implemented.
Extend the same save checks to client replacement. Keep the current client
until pending edits are acknowledged or the user chooses recovery. Keep
catalog retry independent of document edits. Treat temporary storage as
an explicit session mode and exclude it from durable save confirmations.

## Follow-up at 808b987

Keep one owner of workspace storage during long operations. Include catalog
publication and retries in responsiveness tests. Distinguish a delayed result
from a failed transaction. Preserve access to a recovery export when a worker
cannot return its handles.

Spec 277 resolved the catalog-publication path: one ordered background writer
serializes proposals, coalesces superseded pending revisions and keeps the
last published catalog until acknowledgment. Departure waits for a pending
publication under the same deadline and recovery rules. Spec 278 added an
explicit delayed-operation state with elapsed time, export and deferred close
without releasing storage ownership. Spec 279 makes an unexpected worker
stop enter a recovery view that preserves the visible draft, verifies the
profile on reopen and reuses the temporary-workspace recovery rules.
Spec 280 replaces placeholder client/catalog substitution with explicit
`SessionOwnership` states: workspace operations take and restore the real
handles, unavailable states fail through one boundary, and a stopped worker
enters recovery ownership.
