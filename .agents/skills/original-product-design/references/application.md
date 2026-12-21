# Application design outline

1. Name the person, situation and task that should become easier.
2. Trace entry → action → visible result → undo or recovery → next visit.
3. Identify the owner of each durable record, local draft and preference.
4. Map the first screen, navigation and primary control at each target width. Include empty, loading, offline, failure and restored states where applicable.
5. Specify one realistic fixture and acceptance checks on each target.

Example for an offline plant journal: add a plant, record watering, correct the date and reopen the same history after restart. If saving fails, retain the draft and show retry. A cloud account is outside this journey unless requested.
