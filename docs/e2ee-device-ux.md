# E2EE trusted-device UX references

Date: 2026-12-29. This note compares how established encrypted products let a
trusted device keep access while keeping account recovery separate. It informs
specs 615-616. Sources are first-party documentation; no product internals,
logos or assets are copied.

## Primary-source observations

| Product | Device linking and trust | Keep/restore access | Recovery and fallback |
| --- | --- | --- | --- |
| Signal | A new Desktop/iPad displays a QR code; the primary phone scans it after local authentication and sends an HPKE/Curve25519-protected provisioning message with account keys and a one-time linking token. Each linked device has independent keys. The primary lists linked devices and can unlink them. [Linked Devices](https://support.signal.org/hc/en-us/articles/360007320551-Linked-Devices), [A Synchronized Start for Linked Devices](https://signal.org/blog/a-synchronized-start-for-linked-devices/) | Linked devices keep working independently between syncs; linked devices unlink after 45 days of inactivity and the primary phone must be opened regularly. | The Signal PIN is for re-registration/account recovery, not a prompt on every normal device unlock. |
| WhatsApp | A primary phone links up to four devices by scanning the device's QR code from Linked devices; each linked device connects independently with E2EE and appears in the linked-device list. [About linked devices](https://faq.whatsapp.com/378279804439436?cms_platform=android&lang=en), [How to link a device](https://faq.whatsapp.com/1317564962315842) | Linked devices reconnect after restarts/shutdowns; the primary phone is needed periodically for link maintenance. | End-to-end encrypted backup uses a separate recovery key/password flow, not a daily device unlock prompt. |
| Tailscale | Device approval is an explicit gate: a new device shows "Needs approval" and cannot send/receive traffic until an Owner/Admin/IT admin approves it on the Machines page; pre-approved auth keys can skip manual approval. [Device approval](https://tailscale.com/docs/features/access-control/device-management/device-approval) | Device keys survive normal restarts; key expiry can be disabled for trusted devices. [Key expiry](https://tailscale.com/docs/features/access-control/key-expiry) | Key expiry/reauthentication is an administrative recovery path; previously approved devices keep access without a daily secret prompt. |
| Element / Matrix | On the first login the session is marked verified. A new login is unverified until the user either uses a security key/recovery or requests verification from another verified session; the two sessions compare emoji or decimal SAS codes and press "They match". New sessions receive backed-up keys only after verification. [Verify new Login](https://element-hq.github.io/element-docs/ess-classic-lts-24.10/element-support/cross-signing/verify-new-login/), [Securing a Matrix Account](https://docs.element.io/latest/element-support/matrix-account-management/securing-a-matrix-account/) | Verified sessions persist across app restarts and are listed with verification status; cross-signing links new sessions to the same identity. | Recovery/security keys restore keys when no verified session is available; if all verified sessions and recovery methods are lost, the user must reset and loses encrypted history. |

## UX rules adopted for ion-of-notes

1. **Trust is a property of a device, not of the app being open.** The first
   device that creates an encrypted workspace is trusted. A later device is
   pending until a trusted device verifies it.
2. **Trusted devices keep access across restarts and shutdowns.** The local
   device identity lives in `CredentialStore`; the server stores the workspace
   content key sealed to that device's public key. Reopening the app restores
   the key without recovery-key input.
3. **Recovery key is the emergency path, not the main unlock.** When a trusted
   device is present, Settings → Encryption offers "Unlock on this device" as
   the primary action and keeps "Use recovery key instead" as a secondary link.
   When no trusted device exists, the recovery form is shown directly.
4. **Verification is explicit and human-confirmed.** A new device is listed as
   "Needs verification". Verification starts from a trusted device, shows a
   short comparison code on both devices, and completes only after both sides
   confirm the code. This follows the Element/Matrix comparison pattern and
   prevents silent trust of an enrolled-but-unconfirmed device.
5. **Devices are visible and revocable.** Settings lists each device with
   "This device", "Trusted" / "Needs verification" / "Revoked" states. Revoking
   a device blocks its sealed envelope; access falls back to recovery key.
6. **No forced expiry by default for this local-first note workspace.** Unlike
   Signal/WhatsApp/Tailscale cloud networks, a self-hosted notes workspace may
   be offline for long periods; explicit revocation plus recovery fallback is
   the default. Configurable expiry can be added later if needed.
