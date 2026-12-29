# Spec 0650 — Assess device revocation impact before confirmation

## Purpose and evidence

R19-06 found that revoking a device did not report which MLS pages would lose
their only administering device. It also asked not to silently block
revocation of a compromised device. An integrated remote flow also revealed
that the HTTP client dropped DELETE request bodies, so signed device
revocation could not complete over HTTP.

## Scope

Add a member-scoped revocation-impact endpoint that reports affected pages,
pages with a remaining full-access administrator and page ids that would lose
the only administering device. Display the diagnostic in the desktop revoke
confirmation before applying revocation, and always keep emergency revocation
available. Carry signed DELETE payloads through the remote HTTP transport.

## Acceptance criteria

- Given a device that participates in MLS groups, when its owner requests the
  revocation impact, then the response counts affected pages, auto-updatable
  pages and the ids of pages losing the last administering device.
- Given a page with another active trusted full-access device, then it counts
  as auto-updatable; a page with only a view/edit device or no remaining device
  counts as losing the only administrator.
- Given the user selects **Revoke device**, then the settings UI shows the
  impact diagnostic before the confirmation control; confirmation remains
  possible for an emergency revocation.
- Given a remote desktop confirms revocation over HTTP, then the signed DELETE
  body reaches the server and the device is recorded as revoked.
- Unknown or non-member devices are not exposed through the impact route.

## Test scenarios

1. New sharing test
   `device_revocation_impact_reports_losing_administrators_without_blocking_revocation`
   covers three pages (losing, auto, single), verifies the counts and confirms
   signed emergency revocation still succeeds.
2. New headless loopback UI test
   `device_revocation_shows_impact_and_allows_emergency_confirmation` opens
   Encryption settings, sees the impact diagnostic, confirms revocation and
   verifies the server record is revoked.
3. Existing device identity and sharing tests remain green.

## Plan

1. Add `DeviceRevocationImpact` and the authenticated GET route policy/handler.
2. Add client and desktop operation/effect state for the diagnostic.
3. Render impact before the device list and keep confirm/cancel controls
   available; compact copy stays visible in the settings viewport.
4. Send non-empty DELETE bodies through `ureq`'s force-send-body path.
5. Update API contract, requirements and the R19 ledger.

## Verification

Red: revocation over remote HTTP failed with `missing request body` because
DELETE bodies were dropped; the API test also needed the new impact contract.
Green: the server impact test and the headless UI test pass, including signed
DELETE emergency revocation over HTTP. All sharing tests pass.
