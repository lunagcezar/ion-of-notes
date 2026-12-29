# Spec 616 — Code-confirmed trusted device verification

## Scope and evidence

Spec 615 lets a trusted device keep workspace access across restarts and makes
the recovery key a fallback. The user additionally asked for the
Element/Matrix-style trust rule: a newly enrolled device must not be treated as
trusted until a verification challenge is exchanged and the short confirmation
code is matched on both devices. The comparison with Element/Matrix and the
other products is in `docs/security/e2ee-device-ux.md`.

## Acceptance criteria

- Given the first device of a member enrolls, then it is trusted immediately;
  a subsequent approved device is pending (`trusted_at` absent) until explicit
  code confirmation completes.
- Given a trusted active initiator device and an active pending target device,
  when the initiator creates a challenge, then the server stores an opaque HPKE
  envelope sealed to the target device's public key together with the signed
  challenge transcript; no plaintext code is stored or returned by the server.
- Given the target device, when it lists pending challenges, then it can open
  only its own envelope, obtain the comparison code and acknowledge the
  challenge with its device signature; the initiator can then confirm the same
  challenge only after the target acknowledgement, and only the signature of
  the trusted initiator can mark the target trusted.
- Given an untrusted initiator, tampered signature, wrong device id, unknown
  challenge or revoked target, then challenge creation/ack/confirm fails closed.
- Given the desktop Settings → Workspace → Encryption page, then trusted
  devices show their trust state, pending devices can be verified from a trusted
  device, both sides see the comparison code, incoming target verification can
  be confirmed with "They match", and state refreshes after each step.
- Given documentation and tests, then API routes/DTOs, data model, requirements,
  E2EE UX reference, changelog and spec index describe the flow.

## Test scenarios

- `tests/e2ee_identity.rs`:
  `verification_challenge_requires_both_device_confirmations_before_trust`.
- `tests/ui.rs`: pending-device verification UI flow (start from trusted device
  and acknowledge an incoming challenge on the target device).
- Existing enrollment/device tests remain green with first-device trust and
  pending second-device status.

## Plan and tasks

1. Add trust metadata to `DeviceRecord`, verification challenge/DTO types,
   code generation, HPKE code sealing/opening, signed transcript payloads and
   verification helpers in the model.
2. Persist pending challenges in `CollabState`, add v2 list/create/ack/confirm
   routes with device signatures, trusted-initiator checks and route policy.
3. Add client methods and desktop helpers for creating, acking and confirming
   challenges.
4. Extend the Encryption settings device list with trust states, "Verify
   device", comparison code and "They match" actions; refresh after actions;
   add localization and UI tests.
5. Update docs and run the local gates; commit locally.

## Verification

- Red observed before implementation: `cargo test --locked --no-default-features
  --test e2ee_identity verification_challenge_requires_both_device_confirmations_before_trust`
  failed to compile because the verification DTOs, challenge helpers and
  `DeviceRecord::is_trusted` did not exist.
- Green: `cargo test --locked --no-default-features --test e2ee_identity`
  passed 9 tests including the full create/ack/confirm challenge lifecycle and
  rejected untrusted/tampered cases.
- `cargo test --locked --features desktop --test ui e2ee_` passed the
  trusted-device start, target confirmation and initiator confirmation UI
  flows; full UI suite passed 179 tests.
- `cargo fmt --check`, `cargo clippy --locked --all-targets
  --no-default-features -- -D warnings`, `cargo clippy --locked --all-targets
  -- -D warnings` and `cargo test --locked --all-targets` passed before commit.
