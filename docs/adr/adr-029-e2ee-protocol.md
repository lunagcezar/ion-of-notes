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

[Spec 0638](../../spec/spec-0638-encrypted-desktop-editor.md) edits encrypted
page snapshots with the workspace-derived keys used by existing records.
OpenMLS group operations and API page permissions are available as building
blocks. Desktop sharing remains disabled pending end-to-end coordination.

Enabling sharing requires a durable device group state, verified KeyPackage
and Welcome delivery, and atomic publication of permission changes with the
corresponding MLS epoch and encrypted content revision. The integration must
also cover migration of existing snapshots, revocation across devices and
recovery after an interrupted publication.
