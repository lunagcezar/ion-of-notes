# Spec 0722 — Recoverable initial package migration

## Purpose and evidence

R22-07 found that the POSIX publisher moves the active directory and archive
separately before the generation pointer exists. A failed migration can make
one public path disappear.

## Acceptance criteria

- Given a verified legacy package and archive, when initial migration is
  interrupted while converting either public path, then both paths still
  expose the previous verified content.
- Given a partially converted publication, when publishing is retried, then
  it reuses a complete initial generation and promotes the new pair through
  the common pointer.
- Given an invalid staged package, then the existing distribution remains
  available.

## Test scenarios and plan

1. Run the real publisher with a legacy package/archive fixture.
2. Interrupt between converting the directory and archive and read both
   public paths immediately. Retry publishing and verify both manifests and
   the final generation.
3. Stage and verify a copy of the legacy pair before converting public paths.
   Atomically exchange a real Linux directory with its prepared symlink.

## Verification

The original publisher lost the publicly addressed archive when conversion
stopped after the directory link. The regression now terminates the
publisher with a direct process exit between those steps, reads the original
payload from both paths, publishes again and verifies the final pair and
shared pointer. The fixture uses the shipped Python publisher and tar
archives on Linux. Existing distribution artifacts were left untouched.

The workspace suite passed apart from an index check before the spec index
was updated. The completed documentation target and the forced-exit
deployment test passed on rerun. Formatting and both Clippy profiles passed.
Windows package publication was outside the Linux migration verification.
