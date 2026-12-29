# Spec 388 — Private temporary media lifecycle

## Purpose and evidence

Resolve sixth-review finding R6-05. Desktop playback stages downloaded bytes
under a shared temporary directory. Files passed to an external player stay
there without a retention policy, and unrelated sessions share the same base.

## Acceptance criteria

- Given two desktop sessions playing videos with equal names, when bytes are
  staged, then each session has a private directory and independently owned
  files. The path uses a safe filename and the stored video type.
- Given a cancelled or failed playback handoff, when the owned staging handle
  is dropped, then its media and staging marker are removed.
- Given a successful handoff, when the session closes, then the player can
  still access the staged file. A bounded startup cleanup removes eligible
  staging entries older than 24 hours and can retry locked files later.
- Given unexpected files or links under the staging root, when cleanup runs,
  then it preserves those entries and leaves paths outside the root alone.

## Test scenarios

- Stage duplicate names for different sessions and verify file ownership and
  content. Exercise discarded, failed and successful player handoffs.
- Run cleanup at synthetic times after staging and verify retention, deletion
  and preservation of unrelated files.
- Inspect ACLs on Windows and permission bits on Unix in the staging tests.

## Plan

- [x] Observe the missing private staging contract.
- [x] Introduce a profile-owned adapter, scoped handoff and startup cleanup.
- [x] Verify filesystem lifecycle and update the operating boundary docs.

## Verification

- Red, `cargo test --locked --no-default-features --test media staged_video_is_private_and_has_a_bounded_handoff_lifecycle`
  — the test could not compile because the profile staging adapter was absent.
- Green, `cargo test --locked --test media --test remote` — 24 passed, including
  the native Windows DACL and the stage and handoff lifecycle.
- Linux builder container with read-only `src`, `tests` and `locales` mounts,
  `cargo test --release --locked --no-default-features --test media staged_video_is_private_and_has_a_bounded_handoff_lifecycle`
  — passed, including mode checks and preservation of a linked session outside
  the staging root.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 478 core
  tests, 187 desktop tests and Markdown validation passed.
