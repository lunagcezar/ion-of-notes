# Lessons from ion-of-notes

Use the applicable rows when designing acceptance tests. The review IDs refer to the source project's review ledger. They are historical examples, not requirements for every project.

| Context and failure | Design question | Regression evidence |
| --- | --- | --- |
| R3, queued saves survived in memory only | What acknowledges durability? | Delay storage, close, reopen and compare the last acknowledged edit. |
| R6, SQLite backup omitted uploads | What constitutes a complete save? | Restore into an empty directory after removing access to source fixtures. Compare referenced bytes. |
| R8, publication retry discarded later events | Who owns unfinished work? | Fail twice in the middle of a batch. Compare delivered and pending IDs with the original sequence. |
| R8, cursor advanced before recovery | When is an event applied? | Interrupt reload, recover and confirm resynchronization before later events. |
| R12, late UI completion used mutable state | Which submission owns the result? | Change the draft or session while a write is pending. Verify both accepted state and visible feedback. |
| R12, webhook success preceded durable confirmation | Can success be reconstructed? | Fail persistence and compare the response with reopened state. |
| R12, equal text hid distinct edit histories | Which representation is authoritative? | Vary initialization order, combine snapshot and incremental edits, then edit again and reload. |
| R12, full reads for small ranges | Does work scale with requested data? | Count storage bytes and lock time for a small range of a large object. |
| Android specs 434–436, launch was only the first check | Can a user complete the journey? | Enter input, suspend, resume, kill and relaunch on the target. |
