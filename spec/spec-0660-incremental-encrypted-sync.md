# Spec 0660 — Incremental synchronization of encrypted pages

## Purpose and evidence

R19-08 found that the desktop shared encrypted editor refreshed by listing and
decrypting every private and MLS page every six seconds, plus devices, packages
and members. With the WebSocket/event infrastructure already present, full
catalog polling is unnecessary when nothing changed.

## Scope

Add a server-side encrypted catalog change log and delta endpoint. The desktop
editor's scheduled refresh asks for changes since its last cursor:

- unchanged catalogs return in one small metadata request with no page listing
  or decryption;
- private page changes return only changed ciphertext and removed ids for
  incremental decryption and projection update;
- MLS page changes, directory/membership/device/package changes, or an evicted
  cursor return `reset_required: true` and fall back to the full recovery
  refresh.

Explicit refresh and conflict recovery keep using the full refresh.

## Acceptance criteria

- Given a valid cursor with no encrypted changes, then the delta endpoint
  returns the same cursor with empty changed/removed/mls arrays and the editor
  doesn't fetch full page/MLS catalogs or decrypt pages.
- Given a private page update, then the delta returns only that page and the
  editor updates its projection from changed ciphertext only.
- Given a deleted page or lost access, then the delta lists it in
  `removed_pages`.
- Given membership, share, device or MLS package changes, then the delta
  forces a full refresh (`reset_required: true`).
- An out-of-range or pruned cursor forces a full refresh; change history is
  bounded to 2048 entries.

## Test scenarios

1. New sharing test `encrypted_catalog_delta_tracks_page_changes_removals_and_directory_reset`
   exercises initial empty, put, unchanged, delete and directory reset.
2. New headless loopback test
   `encrypted_editor_scheduled_refresh_uses_incremental_catalog` verifies
   unchanged scheduled polls make zero full page/MLS list calls and a remote
   private update arrives through the delta path with zero full page lists.
3. Existing full refresh/conflict tests remain green.

## Plan

1. Store bounded catalog deltas with a monotonic cursor in `CollabState` and
   record diffs during `commit_collab_candidate`.
2. Expose `GET /api/v2/e2ee/catalog?since=` with route policy and ACL filtering.
3. Add root client extension call and editor incremental job/merge/unchanged
   outcomes.
4. Update API/data-model/requirements docs.

## Verification

Red: the scheduled refresh test timed out without catalog polling/full refresh
behavior; after implementation it observed catalog-only polls on unchanged
cycles and delta-only private update. Sharing delta test and all E2EE editor
tests pass.
