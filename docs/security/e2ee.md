# End-to-end encryption model and threat model

The [R18 verification record](../review-response.md#r18-verification-and-release-decision) describes the experimental desktop implementation. Device setup, verification and recovery are available. Desktop users can create pages and edit titles and plain text blocks after
unlocking. Desktop page sharing uses explicit member grants and an MLS group
per shared page. The conventional import path remains disabled in encrypted
workspaces.

## Target modes under ADR-029

| Capability | Conventional workspace | E2EE workspace |
| --- | --- | --- |
| Search | Server or client | Client-only local index |
| Real-time collaboration | Server merges CRDT, client renders | Clients merge CRDT; server relays ciphertext |
| History | Server snapshots | Encrypted versions restored by clients |
| Attachments | Conventional server validation/media | Client-encrypted chunks; opaque blobs on server |
| Local Ollama AI | Supported | Supported on the client |
| Server-side AI | Supported | Disabled unless the user explicitly discloses plaintext |
| Webhooks | Content events | Metadata-only events or encrypted payloads |
| Export | Server or client | Client-only decryption/export |
| Workspace administrator | Can read stored plaintext | Cannot read content unless explicit recovery escrow exists |
| Access recovery | Password/account recovery | Requires recovery key or a trusted authorized device |

The default remains the conventional workspace. E2EE is an explicit per
workspace creation choice; converting an existing workspace in place requires
export/import and server-side plaintext purging, so it is not automatic.

## Protected assets and adversaries

E2EE protects page titles, block text, databases, comments, history, file names
and attachment bytes from:

- a curious or compromised server operator and a stolen server database;
- an offsite copy of server data without client keys;
- a network or storage provider observing server data;
- a workspace member without a page permission who tries to use server data.

The following are **not** protected and must be documented to users:

- metadata leaks: workspace/page identifiers needed for routing, membership,
  timestamps, sizes, edit frequency, number of pages and access patterns;
- device compromise, malware, keyloggers, screenshots, clipboard capture and
  plaintext in memory while a workspace is unlocked;
- a malicious collaborator who has legitimate access and exports content;
- loss of all authorized devices and the recovery key;
- a compromised browser client: the server delivers the web JavaScript, so a
  malicious server can alter the client and steal keys. The desktop Rust client
  is the trusted client for E2EE. The browser portal is administrative only
  workspaces or explicitly marked **reduced trust** and must display that
  warning to the user; no full E2EE guarantee is claimed there;
- server-side search, server-side export, content webhooks or server AI if an
  operator explicitly enables plaintext disclosure for a request;
- rollback or equivocation by a malicious server unless clients verify
  checkpoints, hash chains and peer state as described below.

## Cryptographic protocol decision

ADR-029 selects **MLS (RFC 9420) via OpenMLS** for group membership, epoch key
schedule and member add/remove/update, and **HPKE (RFC 9180)** for hybrid
public-key envelopes used to protect key packages, recovery/device key bundles
and per-object keys. Additional primitives come from the same vetted ecosystem:

- AEAD: AES-256-GCM (already used by the opaque vault) for page/update/object
  payloads; HPKE's standard ciphersuite is used for recipient envelopes;
- Argon2id: only for local passphrase-based protection/unlocking of device key
  material and recovery bundles, not as a group key agreement protocol;
- Ed25519: device/credential signatures and signed directory/checkpoint records;
- random keys and nonces: OS CSPRNG; no custom cryptographic construction.

MLS is used per page group (or an explicitly chosen page subtree), not as one
workspace-wide key handed to every member, so granular page permissions remain
enforced: only devices of members with access to that page are added to the
page's MLS group. Leaving/removal triggers an MLS commit that rotates the epoch.
HPKE protects key packages/envelopes and recovery material. Libraries must be
pinned and audited; independent review remains outstanding verification under
the spec 0670 production decision (see the status matrix below).

## Key hierarchy

1. Each device has a long-term identity/signature key and is registered with a
   signed binding to its member; new devices require approval by an existing
   trusted device or recovery key.
2. A workspace has metadata visible to the server and encrypted page content;
   a separate recovery key wraps the user's identity/key backup outside the
   server. The recovery key is high entropy, never sent to the server, and is
   itself protected locally.
3. Each page has an MLS group and per-epoch exporter secret. Page snapshots,
   CRDT updates, history versions and attachment manifests/keys are encrypted
   with keys derived from that epoch; AAD binds workspace, page, generation and
   key epoch.
4. Sharing adds the recipient's device KeyPackage to the page group; revocation
   removes it and commits a new epoch. Historical data already downloaded by a
   removed member is not erased cryptographically.
5. Authentication passwords remain separate from encryption keys: changing or
   resetting a server login password does not rotate page keys; local
   passphrase/OS credential storage protects device keys; optional
   organization escrow is an explicit policy decision.

## Integrity, rollback and equivocation

A server-controlled ciphertext log can omit, reorder or present an older view.
Clients therefore sign updates and checkpoints, maintain a local last-seen
trusted checkpoint per page/device, verify hash chains or Merkle consistency
proofs across epochs, and exchange signed checkpoint heads opportunistically
with peer devices to detect split views. A reset to an older generation is
rejected unless explicitly authorized by the user/recovery flow; withholding
is detected when a peer or later checkpoint advances past the local head.

## Administrative portal warning and reduced trust

The server-served portal at `/` and `/admin` displays a persistent notice that
document editing and E2EE require native desktop or Android clients and that
the browser portal is administrative only with reduced trust because the
server delivers its code. The portal deliberately exposes no document
editing, private keys, recovery keys, decryption, device approval or MLS
mutations (specs 0664–0668). A server able to modify portal JavaScript cannot
break native E2EE keys because those keys never enter the browser.

## Implementation sequence

Specs 604-611 implement this in stages: threat model/ADR; device identity and
recovery; optional encrypted workspace/local persistence; encrypted
attachments; permission-aware sharing/rotation; encrypted CRDT sync with
rollback detection; local search/history/export/AI/webhooks plus the web
notice; and security verification/recovery gates (spec 0670 later recorded
the project production decision with disclaimer and outstanding audit).

## Desktop workspace workflow (spec 614)

The desktop UI exposes the E2EE lifecycle through the existing local catalog
and command/render architecture:

- **Create:** the workspace dialog has an "End-to-end encrypted workspace"
  option (also reachable from Workspace → Encryption and the workspace menu).
  Creation generates a workspace content key, recovery key and desktop device
  identity; it enrolls the device, uploads the opaque recovery envelope and
  stores key/device references through `CredentialStore`.
- **Encrypt empty workspace:** Workspace settings → Encryption can enable E2EE
  on an empty conventional workspace; non-empty workspaces must use the
  encrypted workspace creation flow instead of migrating plaintext silently.
- **Lock/unlock:** Settings → Workspace → Encryption shows the lock state,
  device id/key fingerprint, trusted devices and the one-time recovery key
  (Copy / I saved it). Creation seals the workspace content key to the desktop
  device's HPKE public key (`key_envelope`, spec 615). "Lock workspace" clears
  the in-memory and locally stored workspace key; on a trusted device, "Unlock
  on this device" opens that device envelope without the recovery key.
  "Use recovery key instead" remains the explicit fallback for a new or revoked
  device: it decrypts the server recovery envelope, validates the content key
  and restores the unlocked state. See [trusted-device UX](e2ee-device-ux.md).
- **Device verification:** the first device is trusted when it creates the
  workspace; later enrolled devices show as "Needs verification" (spec 616). A
  trusted device starts a challenge, the server stores only an HPKE envelope
  with a random six-digit comparison code sealed to the pending device, both
  devices display the code, and both must confirm "They match" with their
  device signatures before the server records `trusted_at`/`trusted_by`.
  Pending verification codes live in the local credential store only while the
  challenge is open and are removed after confirmation.
- **Visual sharing:** the share popover shows an End-to-end encryption section
  with lock status, trusted-device count and a "Manage encryption" action.
  Desktop page sharing uses per-page MLS snapshot groups; the desktop makes no
  automatic rotation guarantee.

The browser client still shows the reduced-trust notice; this UI is the
desktop trusted-client path.

## Edit encrypted pages on desktop

Open an unlocked encrypted workspace, then select a page or choose **New
encrypted page**. Edit its title and text blocks in the workspace. Edits save
automatically after typing pauses. **Save encrypted page** sends the current
draft immediately. **Refresh encrypted pages** fetches current saved pages
when there is no pending edit.

The editor decrypts existing page snapshots in memory. Private pages use the
workspace-derived page key; shared pages use the page group's MLS exporter key.
Each save uses the expected page revision. The conventional workspace and its
catalog never receive these drafts. A revision conflict preserves the draft
and offers compare, save-as-new-page and confirmed reload of the remote
version. While a page is in conflict, the desktop and accessibility controls
disable normal saving. Leaving or locking the workspace preserves the pending
draft and reports the conflict. Sharing requires a saved, conflict-free
revision. Confirmed device revocation
drops the editor projection. Remote save acknowledgments participate in close
and workspace-change handling. Scheduled refresh uses the incremental catalog
delta (spec 0660) and falls back to full refresh for recovery (spec 0663).

This editor covers titles and text blocks. Complex rich text and other block
types retain their stored content. See
[spec 0638](../../spec/spec-0638-encrypted-desktop-editor.md).

## Share encrypted pages on desktop

The recipient opens the encrypted workspace and uses **Enable shared encrypted
pages**. This publishes a package for an enrolled, trusted device. A recipient
can receive pages without the legacy workspace key. Removed devices rejoin on
the same device through a fresh KeyPackage/Welcome (spec 0645); devices whose
offline history was pruned are recovered atomically by a full-access device
(spec 0661).

Open a saved page, select **Share**, choose a workspace member and apply **Can
view**, **Can edit** or **Full access**. Full access permits group administration.
The first grant re-encrypts the existing snapshot with the MLS exporter key.
The access panel lists the current grants. The recipient can use **Refresh
encrypted pages** to fetch and apply the Welcome and any subsequent commits.

Use **No access** to remove all devices for a member and rotate to a new epoch.
To revoke another device of your own account, open **Encryption**, select
**Revoke device** and confirm. A remaining full-access device uses **Rotate
keys for remaining devices** to remove stale leaves. Until rotation, the
server rejects same-epoch saves to affected pages. With an unchanged roster,
**Rotate page keys** applies an OpenMLS self-update. A removed device can
retain content it already decrypted. The retired key cannot open subsequent
snapshots.

If an access change loses its acknowledgement, the original signed request
and sealed candidate state are kept in the private profile. Reopening or
refreshing retries that request. A new device can rejoin through a remaining
full-access group device. Legacy workspace recovery restores legacy snapshots.
Shared pages require a remaining device with the corresponding MLS group
state to grant a fresh Welcome. A recipient can verify an additional device
by comparing codes without accessing the legacy workspace key. The new
device can then publish a KeyPackage for a full-access member to admit.

Legacy encrypted attachments, encrypted sync logs and the old encrypted vault
are retired by spec 0654; this desktop flow uses revisioned snapshots and MLS
groups only. Media, database
editing and real-time co-editing are outside its scope. See
[spec 0641](../../spec/spec-0641-desktop-mls-sharing.md).

## Security verification and release gate (spec 611)

Local implementation evidence includes:

- identity signatures, TLS KeyPackages, HPKE sealing/opening, recovery bundles,
  page-snapshot encryption/decryption and MLS group add/join/remove/message
  tests in `tests/e2ee_identity.rs`, `tests/e2ee_security.rs`,
  `tests/e2ee_workspace.rs` and `tests/e2ee_sharing.rs`;
- encrypted backup and restore: a complete SQLite/uploads bundle contains no
  plaintext title, workspace key or recovery key; after restore the recovery
  envelope recovers the workspace key and decrypts page snapshots
  (`tests/e2ee_security.rs`);
- tamper, wrong-key, wrong-AAD, replay/gap, rollback/equivocation, MLS
  readmission, save replay, history retention and incremental catalog tests
  across page/MLS/recovery envelopes (specs 0644–0662);
- local ciphertext caches and status/metrics files use private permissions and
  never store keys/plaintext; webhook payloads are redacted in E2EE mode.

### Product support vs technical verification (spec 0691)

| Dimension | Current status |
| --- | --- |
| Product support | Supported for production by project decision with the README **E2EE production disclaimer** (spec 0670) |
| Local/integration verification | Implemented and covered by `tests/e2ee_*.rs`; R20 fixes add idempotent failover, pending-save reconciliation, consistent catalog snapshots and incremental MLS updates |
| Independent cryptographic audit | Not completed; outstanding external verification item, not a deployment gate under the spec 0670 decision |
| External recovery drills | Recommended/outstanding operational verification; local SQLite recovery drills pass |

### Feature status matrix (spec 0663)

| Feature | Status |
| --- | --- |
| Title editing | Implemented |
| Plain text block editing | Implemented |
| Snapshot sharing via MLS | Experimental |
| Removed-device readmission | Fixed |
| Simultaneous encrypted editing | Pending |
| MLS-integrated encrypted attachments | Pending |
| Recovery after all devices lost | Declared loss unless another device has MLS state |
| Production E2EE | Supported by project decision (disclaimer; independent audit pending) |

The R19 specs 0644–0662 added draft-preserving refresh, readmission, per-page
isolation, save replay reconciliation, conflict resolution, confirmed-revision
sharing, revocation impact, explicit recovery policy, legacy retirement,
crate boundaries, incremental encrypted sync, bounded MLS history and the
catalog/device/history benchmark. Spec 0670 records the project decision that
E2EE may be used in production with the README disclaimer; independent
third-party cryptographic audit and external recovery drills remain
recommended/outstanding verification rather than a deployment blocker.

**Release-gate checklist (retained as verification guidance):**

1. Pin and record versions of OpenMLS (RFC 9420), HPKE (RFC 9180) and the
   crypto provider; review updates and advisories (`cargo audit` plus lockfile
   review).
2. No custom cryptographic primitives/protocols; independent third-party
   cryptographic review by a qualified external reviewer is recommended and
   remains outstanding.
3. Key lifecycle review: device approval/revocation, recovery key custody,
   lost-key paths, MLS epoch rotation, multi-device and permission changes.
4. Recovery drills: backup/restore plus cryptographic recovery using test keys
   must pass; status/metrics alerts must cover failed drills.
5. No plaintext in server logs, metrics, traces, error messages, temporary
   files, backups, local caches or webhook payloads; run leak scans on bundle and
   temp artifacts.
6. Rollback/equivocation/withholding tests against malicious-server
   simulations, including peer head comparison and trusted local heads.
7. Release notes must state residual risks (metadata visibility, compromised
   endpoints, lost keys, reduced-trust administrative portal, lack of server search/AI)
   and the scope of the desktop-first E2EE mode.

**Current status (spec 0670):** local verification passes and the project
permits production use of E2EE under the README **E2EE production disclaimer**.
No independent third-party cryptographic audit has been completed; the
disclaimer, recovery guidance and residual-risk list are the binding
operational conditions. The project makes no absolute security guarantee.

### Desktop editing boundary (spec 617)

Encrypted workspaces support setup and opaque APIs. Conventional page editing and imports are unavailable. Existing conventional data needs separate review before use.

Explicit recovery detaches a missing or revoked active device. Recovery restores local content access without granting device trust. Device unlock remains unavailable until a valid device is enrolled.

Setup stages the identity, content and recovery material in a private CredentialStore entry before publication. If interrupted, reopen Encryption on the same profile and retry Enable E2EE. Setup reconciles the original device and envelope before clearing the pending entry. Never discard a pending profile during recovery.

The initiator tracks pending challenge IDs locally. Replacement and successful refresh reconcile removed challenges. Revocation retires pending challenges involving that device. Failed cleanup is retried at refresh.

The desktop refreshes devices and pending challenges every two seconds while the workspace is unlocked or Encryption or Share is visible. The count is scoped to active trusted devices of the current workspace member.

Remote desktop setup, unlock, verification and directory requests use detached jobs. Each active session owns its completion channel. A session reset abandons that channel, and results must match the selected workspace and account. Local in-process operations remain synchronous.

On the new desktop open Encryption and copy the public pairing request. Transfer it to a trusted desktop on the same account and workspace. Paste it there and approve pairing. Verify the pending device separately by comparing the codes on both screens.

After target acknowledgement, the initiator confirms the matching code. A
legacy workspace device delivers the sealed key to the pinned recipient.
Use **Unlock on this device** on the new desktop. For an MLS-only device, use
**Enable shared encrypted pages** to publish its KeyPackage. A full-access
group device can then admit the new device. Independent
protocol review remains recommended but is not a blocker under the spec 0670
production decision and disclaimer.

Spec 634 adds a desktop-client recovery drill to tests/e2ee_security.rs. It uses typed encrypted page and attachment calls, a real catalog, SQLite and the shipped backup and restore binaries. Conventional editing remains gated. This verifies recovery through the client API and does not certify the graphical editor.

## Recovery and device-loss policy (spec 0652)

Recovery behavior is defined per incident; server backups alone never claim to
recover MLS-evaluated content without device state.

| Incident | Required outcome | Current implementation / test evidence |
| --- | --- | --- |
| Server data loss | Restore the SQLite/uploads bundle; existing devices keep their credentials and resume reading/saving shared pages. | Specs 634–635 and the SQLite restore rehearsal; shared page state is in `CollabState.mls_pages` and ciphertext in `e2ee_pages`. |
| One device lost | Pair another authorized device of the same account, confirm the comparison code and admit it to each shared page with a fresh KeyPackage/Welcome. | Specs 0628–0629, 0643 and the MLS-only pairing tests; removed-device readmission is verified in spec 0645. |
| Last administering device lost or revoked | Before emergency revocation the impact diagnostic lists pages that lose the only full-access device; such pages require restoring an administering device state or are declared unrecoverable for administration. Emergency revocation is never silently blocked. | Spec 0650 impact and emergency-revocation tests. |
| All devices lost | Private pages can be recovered only with the workspace recovery key; shared MLS snapshot pages are not recoverable from the server backup alone and require a remaining device's MLS checkpoint or are declared lost. | Recovery envelope tests; `docs/security/e2ee.md` trusted-device boundary. |
| Restored old server backup | Devices reconcile against restored revisions; local newer drafts stay local and a conflicting save is reported explicitly rather than overwritten. | Specs 0644, 0647 and 0648 conflict resolution tests. |
| Device offline for a long period | The device either catches up from retained MLS transitions or is readmitted through a fresh Welcome after its stale group state is replaced. | Specs 0645–0646; bounded transition retention follows spec 0661. |
| Compromised device revocation | Revocation is allowed immediately; remaining full-access devices rotate page keys and remove stale leaves, or the page is recorded as losing administration. | Specs 0642 and 0650. |

The recovery matrix is a release-gate input alongside the independent
cryptographic review recommended by spec 0611. Under spec 0670, E2EE is
supported for production with the README disclaimer; independent third-party
cryptographic audit and operational recovery drills remain outstanding
verification items, not silent guarantees.
