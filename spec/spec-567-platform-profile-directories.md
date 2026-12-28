# Spec 567 — Platform profile directories

## Scope and evidence

Use the platform's configuration and data directories as requested. Keep explicit
deployment overrides and the existing Android app-private root.

## Acceptance and tests

- Given a fresh Linux profile, when the application resolves its paths, then
  configuration uses XDG_CONFIG_HOME or .config and data uses XDG_DATA_HOME or
  .local/share. Relative XDG values are ignored.
- Given a fresh Windows profile, when the application resolves its paths, then
  data uses Local AppData and preferences use Roaming AppData.
- Given an existing legacy Linux profile and no new data root, when loading its
  data, then the same profile is opened. Preferences use the legacy file until
  the first write to the configuration directory.
- Given ION_OF_NOTES_DATA_DIR, when resolving either path, then both stay under
  the configured root so deployments and isolated tests keep their behavior.

Integration tests in tests/store.rs run the resolver in a subprocess with an
isolated environment. Exercise the shipped screenshot entry point where available.

## Plan

Resolve the paths in the store, wire desktop preferences to the configuration
root, verify override and legacy behavior, and document the locations.

## Verification

`cargo test --locked --test store platform_profile_directories` initially
failed to compile at the missing configuration resolver. The store tests
passed on Windows and on x86-64 Linux in WSL. The Linux run exercised default
XDG locations, explicit overrides and the legacy profile fallback.

The Windows sandbox suite passed with `ION_OF_NOTES_DATA_DIR` set to the
process temporary directory. The default profile path was outside the
sandbox's writable locations for tests that probe upload storage.
