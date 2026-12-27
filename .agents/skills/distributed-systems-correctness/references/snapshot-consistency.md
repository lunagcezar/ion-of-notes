# Snapshot and discontinuity consistency checklist

- Load mutually dependent workspace/collaboration state from one repeatable-read
  snapshot established after any initialization lock wait.
- Revision-aware projection reuse: cheaply read authoritative versions plus
  change markers (including row identity for versionless collaboration edits);
  reuse only when cache, local state and authoritative markers all match.
- Any mismatch reloads one complete coherent snapshot; explicit resets force
  reload. Test repeated same-node reads/writes add zero snapshot loads and a
  second node reloads once then reuses, including share revocation freshness.
- Test event cursors both before retained history and ahead of the latest
  authoritative sequence; both must produce explicit reset semantics and
  subscription recovery/resume.
- Propagate initialization lookup failures instead of silently starting at 0.
