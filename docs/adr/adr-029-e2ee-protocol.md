# ADR-029 — Optional E2EE workspaces with OpenMLS and HPKE

- Status: Accepted (2026-12-28)
- Context: the product audit and subsequent design review approved optional
  end-to-end encrypted workspaces after the backup work (specs 600-603). The
  existing vault from spec 596 is an opaque snapshot container and is not
  transparent collaborative E2EE.

## Decision

Implement transparent E2EE as an explicit opt-in workspace mode in incremental
specs 605-611, using:

- **MLS (RFC 9420) through OpenMLS** for page-level group membership, epoch key
  schedule and add/remove/update commits; page groups follow effective page
  permissions rather than giving every workspace member a single master key;
- **HPKE (RFC 9180)** for recipient envelopes (key packages, encrypted key
  bundles and recovery/device payloads);
- **AES-256-GCM** for content/object payloads with AAD binding workspace, page,
  generation and epoch; **Ed25519** for device/checkpoint signatures;
  **Argon2id** only for local passphrase-based key protection; OS CSPRNG for
  randomness.

We will not design a custom group key agreement or rollback protocol. The
server remains blind for content, stores ciphertext and minimal routing
metadata, enforces authentication/authorization/leases/revisions, and never
receives private keys or passphrases. Clients implement local search, history,
export and CRDT merge; local Ollama AI is supported, while server-side AI,
content webhooks and server export are disabled by default and require explicit
plaintext disclosure if ever enabled.

The browser client has **reduced trust** because the server serves its
JavaScript; it must display a warning and E2EE workspaces are desktop-first. A
compromised browser or server-modified web client cannot be defended by this
protocol.

Recovery uses a high-entropy recovery key plus trusted-device approval, kept
separate from login passwords; organizations may opt into explicit escrow.
Server rollback/equivocation is addressed with signed hash chains/Merkle
checkpoints, device-local trusted heads and peer head comparison. Security
libraries are pinned and reviewed; spec 611 blocks release until cryptographic
tests, recovery drills and independent review criteria pass.

## Consequences

- Conventional workspaces and all existing v1/v2 behavior remain unchanged.
- E2EE mode loses server-side search/export/webhooks-with-content and requires
  client-side features and key lifecycle UX.
- Metadata leakage, lost-key risk and reduced browser trust are documented
  limits, not hidden guarantees.

## Shipped integration status

The desktop can migrate legacy page snapshots into per-page MLS groups and
grant view, edit or full access to trusted devices. The server commits grants,
commits and ciphertext with revision and epoch checks. The desktop stores
device-bound checkpoints and journals a transition before submission. See
[spec 0639](../../spec/spec-0639-durable-mls-device-state.md),
[spec 0640](../../spec/spec-0640-atomic-mls-sharing.md), [spec 0641](../../spec/spec-0641-desktop-mls-sharing.md) and
[spec 0642](../../spec/spec-0642-desktop-mls-revocation.md).

Shared snapshots recover through rejoining a remaining full-access member's
group. Legacy attachments and sync logs require content migration before the
page can switch to an MLS exporter key. The release gate still requires
independent review and operational evidence.
