# Migration compatibility checklist

- Execute the previous writer's original INSERT/UPDATE shape after migration;
  verify defaults/triggers/functions produce valid semantic values.
- Repair legacy zero/NULL rows in a forward migration and test reopening.
- Seed pending publications and retained events before upgrade; verify the new
  node acknowledges them without allocating a new sequence.
- Simulate an old node publishing after migration, evict the event under
  retention, then retry through the new adapter and a restarted adapter.
- Keep pending identities protected from cleanup at every retention horizon.
- Document restart refusal for old images on newer schemas and separate
  recorded container rehearsal schema versions from integration-only coverage.
