# Spec 325 - Current toolchain, app rename and prompt visual review

Move the build to the current stable Rust toolchain, align the desktop app
type with the `ion-of-notes` name and make visual review use the pictures
supplied with each task prompt instead of local image folders.

## Acceptance criteria

- Given local, GitHub, GitLab and container builds, when they run, then they
  use Rust 1.100.1 (`rust-toolchain.toml`, workflows, GitLab image digest and
  `Dockerfile`).
- Given the desktop UI type, its re-export and its tests, when compiled, then
  the application shell is named `IonOfNotesApp` and no `NotionApp` symbol
  remains in code, tests or current documentation.
- Given current contributor documentation, when reviewed, then visual review
  refers to reference pictures supplied with the task prompt rather than local
  image folders; historical specs and changelog entries keep their dated
  observations.

## Test scenarios and plan

1. Update `rust-toolchain.toml`, GitHub workflows, the GitLab image digest,
   `Dockerfile` and current toolchain references. Run formatting, both clippy
   profiles, tests, documentation checks and a container build.
2. Rename `NotionApp` to `IonOfNotesApp` across code, tests, architecture
   guards and documentation; run the affected suites.
3. Remove local image-folder instructions and the stale visual inventory;
   update `AGENTS.md`, README, `docs/index.md`, clean-room, testing,
   contributor and architecture references; run the documentation checks.

## Verification

- Rust 1.100.1 is the stable release dated 2026-11-27; the pinned container is
  `rust:1.100.1-bookworm@sha256:348bbd81d9ca743b08e1093f830fb4c0460cedbf34e99689bb8f68872a33efd8`.
- `cargo fmt --check`, both `-D warnings` clippy passes, all 623 tests in a
  serial `cargo test --locked --all-targets` run, `cargo audit --deny warnings`
  and `scripts/powershell/check-docs.ps1` pass on the updated toolchain.
- The server container builds with the updated Rust image (exit 0) and keeps
  the non-root `ion` user (`uid=10001`).
