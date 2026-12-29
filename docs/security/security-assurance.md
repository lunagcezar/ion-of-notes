# Security and privacy assurance register

Use this record for the release candidate. Record the commit, runner,
result and any unresolved finding for each applicable check. Review
changes against the existing [security boundary](security-hardening.md),
[authorization policy](authorization.md), [upload policy](upload-security.md)
and [deployment guide](../operations/deployment.md).

## Release evidence

| Property | Automated evidence in this repository | Release review |
| --- | --- | --- |
| Authentication | [Security](../../tests/security.rs) and [account](../../tests/auth.rs) contracts cover bearer requirements, password handling, session revocation and login budgets. | Use the authenticated configuration in the deployed environment. |
| Resource isolation | [Authorization](../../tests/authorization.rs) covers workspace, page, block, comment, database, export and collaboration access. | Review scopes on changed endpoints and check the configured roles. |
| Session lifecycle | [Account](../../tests/auth.rs), [remote desktop](../../tests/remote.rs) and the [desktop matrix](../../tests/ui.rs) cover revocation, pending changes, replacement and cancellation. | Review any new entry point that changes accounts, clients or workspaces. |
| Credential handling | [Account tests](../../tests/auth.rs) verify hashed server tokens. [Remote tests](../../tests/remote.rs) exercise saved-session cleanup, Unix permissions, the protected Windows DACL and debug redaction. | Release runners execute the platform-specific permission test on Linux and the ACL assertion on Windows. Verify credentials are injected using the deployment's secret mechanism. |
| Background operations | [Remote](../../tests/remote.rs) and [UI](../../tests/ui.rs) regressions cover superseded connections, directory success and retry, and workspace-scoped save state. | Apply the ownership rules below to new callbacks and routes. |
| Upload handling | [Attachment](../../tests/comments.rs) and [desktop image](../../tests/ui.rs) regressions cover upload limits, pending files, cleanup and image validation. | Review configured upload limits, the upload directory and retention. |
| Recovery and durability | [Application](../../tests/app.rs), [persistence](../../tests/persistence.rs) and [SQLite](../../tests/sqlite_store.rs) tests cover blocked storage, restart, durability barriers and publication order. | Restore a candidate backup with the same storage backend and record the recovery result. |
| Deployment | [Deployment contracts](../../tests/deployment.rs) and [real-listener smoke tests](../../tests/smoke.rs) verify shipped wiring and expected endpoints. | Run the applicable [Docker and external smoke tests](../../scripts/README.md) against the release configuration. |
| Dependencies | CI resolves the checked-in [lockfile](../../Cargo.lock). [Renovate configuration](../../renovate.json) tracks updates. | Review current advisories and pending updates for the release's target platforms and Cargo features. Record tool and advisory feed dates. |
| Logging and outbound data | [Remote](../../tests/remote.rs), [security](../../tests/security.rs), [email](../../tests/auth.rs) and [webhook tests](../../tests/webhooks.rs) cover selected redaction, log bounds, delivery and destination policies. | Review application, reverse proxy and provider logs without copying retained credentials or workspace content into the release report. |

## Candidate release gate

The [release workflow](../../.github/workflows/release.yml) waits for the Linux
and Windows assurance jobs before either platform can publish its assets.
Linux runs headless authentication, authorization, storage, deployment and
remote-session contracts, including the Unix session-permission test. Windows
runs the desktop session, remote-session ACL, save recovery and accessibility
checks and then starts the release server twice against an isolated SQLite
database. The second process uses a fresh owner session to read the page
created by the first. The deployment drift test checks each runner's selected
test targets independently.

The workflow runs the automated evidence. Operator checks in the register
still depend on the actual deployment and should be recorded separately.

## Ownership of background operations

Apply a completion only while its workspace or account, endpoint and
initiating request still match. Use an existing session identifier or a
receiver owned by that session. When changing scope, invalidate or drop
the receiver before accepting completions. Cancel the work when its
transport supports cancellation. An already issued server operation can
still complete remotely, so the destination and authorization checks
apply at submission as well.

| Surface | Current owner and check | Evidence or gap |
| --- | --- | --- |
| Search and directory | The active remote worker owns results. Search also tracks the active request, and changing sessions resets the local projection. | [Remote regressions](../../tests/remote.rs) exercise directory loading and retry. Review filtering of stale search completions when changing request types. |
| Account and notifications | Desktop account and notification state is reset on workspace installation. The server resolves the signed-in account for account and notification operations. | [Account tests](../../tests/auth.rs) cover per-account delivery and revocation. Add delayed-response tests when adding new background account actions. |
| Collaboration and saves | The client owns its worker, subscriptions, undo and save state. Connection changes wait for acknowledgment before installing the next client. | [Remote](../../tests/remote.rs) and [UI](../../tests/ui.rs) tests hold writes during departure. Keep bootstrap events separate from departure testing. |
| Images | Cover jobs carry the session identifier. Applying a result also requires the expected page and image target. | [Cover implementation](../../src/ui/cover/actions.rs) and [UI tests](../../tests/ui.rs). New import and picker workers need equivalent ownership. |
| AI | Generation responses belong to a request receiver that is replaced on a new prompt, configuration change or workspace change. Model discovery is device configuration. | [AI controller](../../src/ui/apply/ai.rs). Review what prompts and endpoints may be logged and verify delayed-response isolation for new providers. |
| Imports | The import job carries the initiating workspace session and is dropped on session replacement. | [Import controller](../../src/ui/imports.rs). A delayed result must be discarded after switching. |
| Server connections | Each attempt owns a result slot. A newer attempt replaces it and the save coordinator keeps the old client until departure is acknowledged. | [Connection controller](../../src/ui/apply/server.rs) and [remote tests](../../tests/remote.rs). |

## Storage and recovery modes

| Mode | Destination and recovery |
| --- | --- |
| Persistent local workspace | Desktop profile files hold the workspace, collaboration data and catalog. A local durability acknowledgment requires the writer to report completion. |
| Temporary recovery workspace | The workspace lives in memory. An explicit export writes a new recovery file. Unexported edits require confirmation before discard. |
| Interrupted workspace operation | The visible draft remains exportable from the stopped-worker recovery view. Reopening re-reads and verifies the profile, falling back to temporary recovery mode when storage is unavailable. |
| Authenticated remote workspace | The connected server owns the durable workspace. Acknowledged remote requests and a local recovery copy have different storage lifetimes. |
| Remote connection interrupted | The desktop can retain the active view and pending edits while connectivity is unavailable. Departure waits for an acknowledgment or offers the recovery path. Explicit disconnect installs the local profile after the remote save. |

See the [desktop recovery requirements](../requirements.md#desktop-workspace-recovery)
for current behavior. An assurance record describes the checked controls
and remaining evidence for a particular release candidate.
