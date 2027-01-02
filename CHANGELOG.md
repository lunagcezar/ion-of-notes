# Changelog

All notable changes to this project will be documented in this file.
The format follows "Keep a Changelog" and the SDD cycle described in
`AGENTS.md`: spec → plan → tests (red) → code (green) → changelog → docs.

## [Unreleased]

- Spec 0858. Record the R33 disposition, ADR-031/study-guide updates, final artifact evidence and post-commit gate results; fix clippy/E2EE lookup and frame-fixture final-gate regressions.

- Spec 0857. Extend PostgreSQL and Docker two-node rehearsal with maintenance, worker lease and prolonged outage recovery scenarios.

- Spec 0856. Add E2EE frame, accumulated confirmation and large subtree release benchmarks.

- Spec 0855. Share the deterministic 36-step sequence across memory, SQLite, HTTP and PostgreSQL adapters.

- Spec 0854. Add automated physical Android pending-edit, background-resume, offline-retry and conflict-merge protocol evidence.

- Spec 0853. Publish evidence runs atomically with preserved run history.

- Spec 0852. Validate evidence status, protocol and required checks before binding/certifying components.

- Spec 0851. Remove raw physical evidence from tree and sanitize evidence log/metadata publication to restore gate.

- Spec 0850. Remove private credential/blob reads from stable E2EE render frames via event-driven lookup state.

- Spec 0849. Add typed conflict comparison values shared by UI/AccessKit and explicit save-as-copy capability.

- Spec 0848. Normalize superseding remote conflicts so page/block deletion replaces prior field conflicts.

- Spec 0847. Add device-local encrypted draft key so MLS recipients without workspace key recover conflict drafts.

- Spec 0846. Add idempotent pending E2EE conflict-copy recovery after restart.

- Spec 0845. Add encrypted pending-copy recovery record preserving original E2EE conflict draft until copy persistence confirms.

- Spec 0844. Add durable conformance between page mutation responses, GET, replay, restart and backup/restore.

- Spec 0843. Consolidate shared page mutation validation/normalization pipeline across page commands.

- Spec 0842. Normalize page edit revisions before responses/receipts across PATCH/create/duplicate/import.

- Spec 0841. Add persistent deleted-page revision tombstones preventing ABA token reuse after recreation.

- Spec 0840. Reject structural parent/trash changes through conventional PATCH with shared page-candidate validation.

- Spec 0839. Reject create/move under trashed or invalid parents without mutating workspace.

- Spec 0838. Consolidate R32 ledger, ADR-031/publication criteria, study guide, final artifact evidence and full gates.

- Spec 0837. Add automated physical Android lifecycle protocol and final physical/operational recovery rehearsal.

- Spec 0836. Add validated remote-confirmation phase benchmark and independent SQLite writer contention harness.

- Spec 0835. Add deterministic command-sequence invariant tests across memory, SQLite and PostgreSQL.

- Spec 0834. Add artifact-hash-bound evidence bundles and explicit validated-component package verification reports.

- Spec 0833. Add Redis shared quota configuration/scenario and real client automatic failover regression.

- Spec 0832. Preserve per-start node logs, record run logs/binary hashes and fail smoke on panics.

- Spec 0831. Fix PostgreSQL/Tokio runtime-drop panic with deferred connection disposal and weak webhook worker ownership.

- Spec 0830. Add shared editing/recovery cycle controller and wire conventional/E2EE editors to it.

- Spec 0829. Persist and restore encrypted E2EE conflict drafts durably as private ciphertext with cleanup on resolution.

- Spec 0828. Add AccessKit/Accessibility and keyboard control for conventional conflict comparison and resolution.

- Spec 0827. Add conventional workspace conflict comparison/resolution panel with confirmation and translations.

- Spec 0826. Implement field/block/order/deletion-oriented conflict resolution with postcondition checks and safe save-as-copy identities.

- Spec 0825. Preserve unresolved confirmation conflicts across repeated confirmations with explicit resolution only.

- Spec 0824. Verify backup semantic integrity before publication and factor shared bundle entity checks.

- Spec 0823. Add shared workspace structural integrity validation across replacement, import, snapshot and restore paths.

- Spec 0822. Restore required ancestors with a restored descendant and preserve sibling trash state for coherent backups.

- Spec 0821. Centralize server-owned monotonic page edit revisions across workspace replacement and reject stale PATCH tokens.

- Spec 0820. Validate reconstructed confirmation digest/content and advance the remote confirmation cursor only after verified installation.

- Spec 0819. Record per-mutation confirmation scopes so incremental confirmations include all structural descendants, markers and moved pages.

- Spec 0818. Consolidate R31 traceability, update ADR-031 and study guide, fix final-gate replacement/edit-revision regressions and record the complete final gate matrix.
- Spec 0817. Publish traceable Android artifact manifest/archive bound to source commit and physically tested APK hash.

- Spec 0816. Build the R31 Android package and validate clean install/launch/first frame/logcat on physical SM-X230; record Windows-native gap.

- Spec 0815. Verify R31 on disposable PostgreSQL/Redis/Docker and real Linux+Android multi-node rehearsal over Redis with desktop-shutdown failover evidence.

- Spec 0814. Add read-only semantic integrity checks before publishing restored workspace bundles.

- Spec 0813. Add concurrent SQLite incremental write contention benchmark with final-state/digest verification.

- Spec 0812. Add release benchmark for idempotent remote save path with incremental confirmation and track remote confirmation cursor.

- Spec 0811. Add ADR-033 for operational capacity without legacy commercial plans and neutralize capacity error copy.

- Spec 0810. Add shared ConflictPolicy/ConflictResolution governing conventional and E2EE conflict handling.

- Spec 0809. Add incremental remote save confirmation with reset fallback and wire the remote worker to avoid full workspace downloads (R31 performance).

- Spec 0808. Add deterministic property tests for reconciliation and persistence invariants.

- Spec 0807. Add heterogeneous intermediate-operation failure matrix chains across reorder, CRDT, trash/restore and replacement.

- Spec 0806. Add shared structural mutation conformance across SQLite and PostgreSQL adapters.

- Spec 0805. Add shared `WorkspaceMutationPlan` consumed by revision bumping and clustered write scopes.

- Spec 0804. Allow V2 title/favourite/text/removal edits above the Free block cap while retaining creation limits (R31-10).

- Spec 0803. Classify local comment rejections and discard fresh local failures so missing attachments cannot exhaust the registry (R31-09).

- Spec 0802. Reserve recovery metadata space in comment submissions, preserving confirmed upload progress within budget (R31-08).

- Spec 0801. Separate attempt-in-flight from durable outcome-unknown in comment submissions, preserving protection across unqueued retries (R31-07).

- Spec 0800. Supersede descendant lifecycle intents from confirmed subtree operations so later child trash executes fresh (R31-06).

- Spec 0799. Suspend autosave on unresolved workspace conflicts and add explicit keep-local/keep-remote resolution (R31-05).

- Spec 0798. Fix reconciliation order merge for pages, blocks and collections with structural order conflicts (R31-04).

- Spec 0797. Persist structural page mutations with complete snapshots so reorder, subtree state and parent markers survive reopen (R31-03).

- Spec 0796. Advance page edit revisions centrally for all write paths and reject stale PATCHes after CRDT/lifecycle/replacement changes (R31-02).

- Spec 0795. Serialize pending structural snapshots and block queued dependent writes after a rejected snapshot (R31-01).

- Spec 0794. Add R30 review disposition ledger, ADR-031 amendment, study-guide section and honest residual verification record.

- Spec 0793. Verify R30 cross-node PostgreSQL/Redis and real Restic smoke regressions; propagate PATCH edit tokens in the external matrix fixture.

- Spec 0792. Record full release E2EE/AccessKit/MLS and 10k incremental mutation results plus corrected revision/traffic/receipt measurements.

- Spec 0791. Add release incremental mutation benchmark for 10,000-page durable workspaces.

- Spec 0790. Fix benchmark fixtures and methodology: real receipt bytes/store, Axum traffic, controller conflicts and AccessKit cardinality.

- Spec 0789. Add parametrized operation/failure-state matrix across page/comment/upload mutations and restart/ack fault states.

- Spec 0788. Expand shared transactional adapter conformance to scoped page/block writes, collaboration state and preserved mutation outcomes.

- Spec 0787. Split persistence coordination into admission, worker and recovery modules with an architecture guard.

- Spec 0786. Move editor incremental/full-replace saves, remote worker writes and workspace reset to v2 endpoints, reducing legacy write paths.

- Spec 0785. Add a shared three-way confirmation/conflict controller and route desktop local/remote confirmations through it.

- Spec 0784. Preserve typed permanent/retryable comment-operation errors through the remote worker and cancel retained submissions on permanent failures (R30-10).

- Spec 0783. Recompose ChildPage relationship markers idempotently when restoring trashed subpages (R30-09).

- Spec 0782. Add comment submission lifecycle protection for unknown outcomes and account byte growth on every progress update within budget (R30-07, R30-08).

- Spec 0781. Add logical slots for trash/restore/delete/move/reorder so trash -> restore -> trash executes fresh intent after lost acknowledgements (R30-06).

- Spec 0780. Coordinate page duplication with pending saves so immediate Ctrl+D copies freshly typed source content after confirmation (R30-05).

- Spec 0779. Add optimistic page edit tokens to PATCH updates and retry only workspace confirmation reads after failed post-PATCH fetches (R30-04).

- Spec 0778. Recover failed desktop snapshots on the same instance before full persistence or retry, preventing rejected state from being written without its outcome (R30-03).

- Spec 0777. Add three-way confirmation reconciliation for independent same-page fields, block ids, properties and workspace collections with explicit conflict reporting (R30-02).

- Spec 0776. Validate complete page-order permutations before moving pages so rejected reorders cannot drop pages or contaminate later writes and restarts (R30-01).

- Spec 0775. Record R29 dispositions, four durable consistency guarantees and ion-storage re-evaluation through spec 0775 (R29 traceability).

- Spec 0774. Exercise real Restic backup/restore and PostgreSQL/Redis container validation where available and record unrun external/platform checks honestly.

- Spec 0773. Add opt-in release-mode E2EE, AccessKit and MLS benchmark harness with executable size matrices.

- Spec 0772. Add opt-in revision, snapshot receipt and remote-edit traffic benchmark matrix with recorded local measurements.

- Spec 0771. Add consecutive-failure and restart matrix tests covering concurrent peer edits and combined confirmation reconciliation.

- Spec 0770. Split persistence coordinator pending outcomes and transactional snapshot helpers into focused internal submodules.

- Spec 0769. Add shared transactional snapshot/outcome conformance contract for SQLite and opt-in PostgreSQL adapters.

- Spec 0768. Add explicit v2 trash/restore page commands and keep ordinary editor structural paths incremental.

- Spec 0767. Add incremental v2 duplicate/reorder page commands and route desktop duplicate through the incremental command.

- Spec 0766. Bound the desktop comment submission registry with digest identities, session scope, expiry, in-flight protection, cancellation and counters.

- Spec 0765. Centralize desktop confirmation propagation for local comments/pages and remote structural saves while preserving pending edits.

- Spec 0764. Keep pending mutation intents open across failed projection refreshes and remove historical comment creation fallback.

- Spec 0763. Preserve immutable attachment content identity so recovered uploads keep original bytes and changed files create new uploads.

- Spec 0762. Commit desktop snapshot effects and durable operation outcomes atomically through the transactional snapshot path.

- Spec 0761. Bind workspace revisions to content digest, reject stale content replacements and reconcile peer confirmations with local drafts.

- Spec 0760. Record R28 dispositions for specs 0754-0759, correct stale references and document revision-guarded replacements, snapshot operation identity and replay projection refresh (R28 traceability).

- Spec 0759. Make desktop local and remote worker comment flows own intent-keyed `CommentSubmission` state across retries and client replacement instead of calling upload/add helpers directly (R28-06).

- Spec 0758. Give upload create/complete stages stable operation ids and retain send fingerprint plus attachment digest so reconstructed clients replay creation and reconcile accepted bytes after local file changes (R28-05/07).

- Spec 0757. Detect replayed keyed mutation receipts and refresh current comment projections instead of overwriting newer state with historical DTOs (R28-04).

- Spec 0756. Require current source revisions for V1/V2 workspace replacements, validate snapshot submission revision coherence and use operation ids for replay/conflict handling, and propagate remote CRDT/page save revisions (R28-02/03).

- Spec 0755. Propagate the authoritative local workspace revision after successful incremental desktop edits so following structural snapshots use the committed content base instead of stale revision zero (R28-01).

- Spec 0754. Make visual matrix media filename assertions date-independent and recover locale lock poisoning so one scenario cannot cascade into unrelated failures (R28-08).

- Spec 0753. Record R27 dispositions for specs 0751-0752, align internal spec references and final verification/deferred scope (R27 traceability).

- Spec 0752. Preserve composite comment intents, protect referenced uploads from eviction, persist upload-stage progress across client reconstruction, reconcile intermediate intents and make upload completion/comment retry idempotent (R27-04/05/06/07/08).

- Spec 0751. Block all ordinary persistence writes during recovery, require current source revisions for desktop snapshots and keep recovery timeout bounded without diagnostic store reads (R27-01/02/03).

- Spec 0750. Record R26 dispositions for specs 0748-0749 and final verification/deferred scope (R26 traceability).

- Spec 0749. Replace path-based pending invalidation with operation slots/key matching, retain referenced uploads across interleaved submissions, resume staged upload send/complete retries and keep attachment-cache indices bounded and consistent (R26-03/04/05/06/07).

- Spec 0748. Add ordered persistence worker barriers, unknown-outcome recovery and monotonic confirmation so late commits cannot be lost or leave recovery blocked (R26-01/02).

- Spec 0747. Record the R25 disposition ledger for specs 0741-0746 and verification/deferred scope (R25 traceability).

- Spec 0746. Make E2EE conflict comparison linear and cache its shared graphical/accessibility projection with explicit invalidation on edits, reloads, page switches and lock (R25-06).

- Spec 0745. Serialize concurrent POSIX/fallback package publishers and recovery through one inter-process lock with owner metadata in fallback journals (R25-05).

- Spec 0744. Add recoverable composite comment submissions with explicit operation identity and confirmed-upload reuse across retries (R25-03).

- Spec 0743. Supersede stale pending resource intents after intervening successful mutations so a later identical request is executed as a new intent (R25-04).

- Spec 0742. Isolate upload cleanup from keyed request outcomes and commit expired-upload pruning together with new upload creation (R25-02).

- Spec 0741. Reconcile lost asynchronous commit acknowledgements using matching durable outcomes/revisions, publish deferred effects and unblock replay without restart (R25-01).

- Spec 0740. Record the R24 disposition ledger for specs 0731-0739 and fix stale internal spec references and packaging fallback documentation (R24 traceability).

- Spec 0739. Store pending client mutation identities in a bounded digest-keyed table with explicit entry/byte/TTL budgets, fail-closed capacity and observable statistics (R24-09).

- Spec 0738. Expose local and remote conflict titles, block contents and differences through a shared comparison projection used by graphical and AccessKit surfaces (R24-08).

- Spec 0737. Make fallback package publication recovery idempotent across package/archive backup and install interruptions with synchronized journals and safe rollback (R24-07).

- Spec 0736. Include raw binary payload bytes and session context in pending mutation identities, using complete binary requests for video/file uploads (R24-06).

- Spec 0735. Complete pending client intents after successful resource reconciliation so later identical submissions create distinct operations (R24-05).

- Spec 0734. Persist and expose committed resource identity for mutation outcomes, recover comments by id on 410 and remove ambiguous heuristic matching for legacy outcomes (R24-04).

- Spec 0733. Acknowledge typed client mutations only after successful response decoding so incomplete 2xx responses keep the pending identity and retry without duplication (R24-03).

- Spec 0732. Defer realtime, CRDT, snapshot, comment and webhook effects until durable acknowledgement and discard them for rejected asynchronous keyed mutations (R24-02).

- Spec 0731. Fail closed asynchronous persistence recovery until a coherent durable workspace/collaboration reload and worker acknowledgement prevent rolled-back mutations from being persisted later (R24-01).

- Spec 0730. Gate accessible conflict Save draft as new page on an explicit private-copy capability requiring the workspace content key (R23-07).

- Spec 0729. Stage fallback package publication in generations with a durable recovery journal so abrupt termination is completed or rolled back on next startup (R23-06).

- Spec 0728. Add typed committed-without-response client outcomes, stable pending mutation identities, durable typed mutation responses and comment reconciliation on legacy 410 outcomes (R23-05).

- Spec 0727. Add a hierarchical anchor-preserving fallback for bounded Myers text diffs beyond the edit-distance budget (R23-04).

- Spec 0726. Unify plain-text block editing capabilities to preserve formatted and multi-span rich text in encrypted and general accessibility (R23-03).

- Spec 0725. Centralize encrypted conflict actions and require confirmation before accessible reload discards a draft (R23-02).

- Spec 0724. Require durable acknowledgement for asynchronous keyed mutations before publishing receipts, with state recovery and failure-latch cleanup (R23-01).

- Spec 0723. Measure MLS catalog refresh through the public sharing session with cold, warm and mixed pruned-history scenarios (R22-08).

- Spec 0722. Preserve verified package and archive paths during the first Linux generation migration and resume interrupted conversion (R22-07).

- Spec 0721. Keep the idempotency response cache within its byte budget for oversized writes and budget reductions (R22-06).

- Spec 0720. Apply the HTTP mutation retention window to both durable outcomes and response receipts while retaining pending cluster publications (R22-05).

- Spec 0719. Retain in-memory mutation identities after response eviction to prevent duplicate writes (R22-04).

- Spec 0718. Replay the original page after durable receipt loss and return a structured committed-outcome error when a replay body is unavailable (R22-03).

- Spec 0717. Assign window dragging to unused title strip space so desktop controls respond on the first click.

- Spec 0716. Explain SQLite profile failures and offer a separate durable local profile that preserves the existing database and uploads.

- Spec 0715. Apply one encrypted editor save policy to desktop, accessibility and workspace lifecycle actions (R22-09).

- Spec 0714. Limit the memory used by multi-range CRDT text reconciliation on large replacements (R22-02).

- Spec 0713. Keep both versions of an encrypted page intact when a workspace lock encounters an unresolved conflict (R22-01).

- Spec 0712. Stabilize cluster CRDT state-vector test assertions against nondeterministic Yrs map encoding order (R21 verification follow-up).

- Spec 0711. Add a real-listener SQLite restart/replay operational recovery smoke test with idempotency metrics and single-page durability assertions (roadmap 0711).

- Spec 0710. Record the R21 storage architecture decision, deferring `ion-storage` extraction with explicit transactional/retention/conformance criteria (roadmap 0710).

- Spec 0709. Expose encrypted entry conflict/stale/recovery state in the accessibility status and consolidate draft-preserving conflict/recovery UX (roadmap 0709).

- Spec 0708. Add an opt-in MLS mixed-failure refresh benchmark and record 50-group debug timing/RSS measurements (roadmap 0708).

- Spec 0707. Add the combined MLS lost-acknowledgement, peer-edit, conflict, refresh and SQLite restart rehearsal (roadmap 0707).

- Spec 0706. Add a shared cross-adapter idempotency conformance suite for memory, SQLite and opt-in PostgreSQL (roadmap 0706).

- Spec 0705. Record `tested_artifact_path`, validate tested hash format, and reject manifests whose declared tested artifact hash differs from the packaged artifact (R21-07).

- Spec 0704. Publish package/archive pairs through immutable generations and one atomic current pointer, with a backup/rollback fallback and shared publisher used by all six packagers (R21-06).

- Spec 0703. Model encrypted catalog entry states, replace repeated incremental MLS page issues by page id, mark stale/recovery entries non-editable with a localized banner, and preserve drafts (R21-09).

- Spec 0702. Bound idempotency responses by entries/bytes/TTL, enforce and prune durable receipt retention with SQLite/PostgreSQL support, expose cache metrics, and document/configure the retry window (R21-08).

- Spec 0701. Apply minimal multi-range character diffs during REST-to-CRDT snapshot reseeds, preserving offline middle edits across changes at both ends and Unicode boundaries (R21-05).

- Spec 0700. Unify idempotency identity across in-memory and durable adapters, rejecting the same operation id with a different payload as 409 while retaining fingerprint-checked replay (R21-04).

- Spec 0699. Re-fetch MLS shared pages after pending-save recovery and reload cursor-bound encrypted catalogs when recovery happened after the snapshot/delta cursor (R21-03).

- Spec 0698. Compare MLS pending-save receipt revisions with the current server revision, reject drafts that would overwrite a peer-confirmed revision with `MlsSaveConflict`, and route it to the encrypted editor conflict UI (R21-02).

- Spec 0697. Persist mutation effects and idempotency outcomes atomically across SQLite/PostgreSQL transactions, replay durable outcomes after restart, and cache response bodies only after durable storage succeeds (R21-01).

- Spec 0696. Preserve concurrent offline text ordering during REST snapshot CRDT reseeds by applying a minimal character diff, add a deterministic ordering regression test, stabilize the remote CRDT and encrypted-refresh test harnesses, and rebuild/revalidate the Android package and physical TalkBack evidence from the clean final source.

- Spec 0695. Rebuild and verify the Android distribution package, extract the APK from the published archive, and repeat TalkBack validation on the physical SM-X230 so tested and distributed artifacts have identical hashes (R20-06).

- Spec 0694. Add combined restart/replay rehearsals for keyed block, comment and video-upload mutations alongside failover, offline merge and MLS recovery regressions (R20-01/03/09/10).

- Spec 0693. Add an opt-in MLS refresh checkpoint scaling benchmark and record one-baseline versus legacy per-page timings for 10/50 groups (R20-11).

- Spec 0692. Move retryable mutation identity/outcome contracts into `ion-server`, guard coordinator versus presentation boundaries in architecture tests, and record the post-R20 `ion-storage` re-evaluation (R20-13).

- Spec 0691. Reconcile release policy documentation: separate product support (spec 0670 decision with disclaimer) from technical verification (outstanding independent audit/drills), retire stale `/app` and Android-pending wording, and add historical supersession notes (R20-14).

- Spec 0690. Replace per-page MLS refresh checkpoints with one baseline checkpoint plus replay of successful pages on failure, preserving isolation without quadratic checkpoint cost (R20-11).

- Spec 0689. Apply incremental MLS page deltas without rebuilding the full encrypted catalog, merging changed shared pages, issues, members and devices (R20-10).

- Spec 0688. Project the E2EE editor state into the TalkBack accessibility tree with encrypted page selection, title/block values, read-only/conflict/recovery states, status and draft edit actions (R20-12).

- Spec 0687. Add desktop recovery actions for delayed MLS devices: publish a recovery request from the stale device and recover a stale group device from a full-access device, updating the opened page and clearing its issue (R20-09).

- Spec 0686. Send the required `ion-of-notes-version` header in the official Bash server smoke and verify the release smoke passes (R20-08).

- Spec 0685. Make packaging transactional across Linux/Android/Windows, preserve Android `--skip-build` APKs on reuse/failure, and add a shared manifest/checksum/archive verifier with source, toolchain, feature and tested-artifact identity (R20-06/07).

- Spec 0684. Centralize page editability with `Page::editable()`, reject TalkBack edits on locked/trashed/archived pages, and expose read-only/disabled accessibility nodes (R20-05).

- Spec 0683. Add an atomic encrypted catalog snapshot endpoint that pairs accessible pages/shared pages/directory state with its exact cursor, and use it for full editor loads so concurrent peer writes are never skipped (R20-04).

- Spec 0682. Reconcile MLS pending saves by content fingerprint, preserve newer drafts after a lost acknowledgement, and reconcile persisted pending saves during refresh after credential reopen (R20-02/03).

- Spec 0681. Prevent duplicate mutations during endpoint failover: attach client `Idempotency-Key` headers to v2 mutations, replay stored responses across nodes/restarts, and restrict failover retries to reads or keyed mutations (R20-01).

- Spec 0680. Close the Android TalkBack accessibility blocker with an AccessKit Android delegate (`accesskit_android` embedded dex), a semantic accessibility tree for page/sidebar/blocks/status/main buttons/settings/overlays, action dispatch to app commands and block editing, a keyboard-reopen ordering fix, physical SM-X230 TalkBack evidence and source/evidence guards.

- Spec 0679. Complete physical Android validation on SM-X230 (IME preedit/commit/rotation, keyboard insets and focused-block scroll, remembered session, background/force-stop durability, offline retry and merge, history restore, Markdown/CSV export, complete backup/restore), fix failed CRDT update retry/merge resync and Windows Docker packaging PATH/cleanup/archive, and document TalkBack and independent-audit release blockers.

- Spec 0678. Consolidate README/study-guide references for scripts, packaging, failover, Android safe area/emoji and Linux + Android multi-node evidence; run final gate.

- Spec 0677. Add and run the Linux + Android multi-node rehearsal (PostgreSQL/Redis, adb reverse/forward, cross-node models/media, node offline/restart recovery) and document offline operation.

- Spec 0676. Enable bundled egui monochrome emoji fonts so Android renders emoji picker/page icons/reactions without Windows system fonts.

- Spec 0675. Validate the Android client on a physical Galaxy Tab A11+ via ADB, add `smoke-android-physical` scripts/evidence and fix status/navigation safe-area overlap with `IonActivity` window insets.

- Spec 0674. Add multi-endpoint client failover (login/restore/runtime REST/media/WebSocket), remembered last-good endpoint and clearer server-settings failover status.

- Spec 0673. Add bilingual Linux, Android and Windows packaging scripts for the Ion of Notes client and server binaries, manifests, checksums and Docker/cross toolchains.

- Spec 0672. Reorganize scripts into `scripts/powershell` and `scripts/bash`, add missing counterpart scripts and shared Python rehearsal engines, and update all paths and docs.

- Spec 0671. Refresh README, architecture, API contract and technical study guide with E2EE, crate-boundary and native-admin-portal lessons.

- Spec 0670. Declare E2EE supported for production with an explicit README production disclaimer and outstanding independent-audit note.

- Spec 0669. Consolidate native-first client distribution policy, administrative portal boundaries and R19 documentation/release evidence.

- Spec 0668. Remove PWA manifest, service worker, browser push API/persistence and `webpush` dependency.

- Spec 0667. Remove the browser document editor, page blocks/search and media upload UI; redirect `/app` to the administrative portal.

- Spec 0666. Serve the minimal administrative portal at `/` and `/admin` with account, invite, operational status, read-only device metadata and no document/key operations.

- Spec 0665. Move account, verification, password-reset, invite, download and admin links onto dedicated portal routes.

- Spec 0664. Record ADR-032: native-first clients own editing/E2EE, while the browser becomes a minimal administrative portal.

- Spec 0663. Consolidate E2EE feature-status, editor/sharing and recovery evidence documentation and guard against contradictory claims.

- Spec 0662. Add an opt-in E2EE benchmark for large encrypted catalogs, device directories and bounded MLS history.

- Spec 0661. Bound MLS transition history, index consumed KeyPackages and add atomic stale-device recovery with explicit renewal.

- Spec 0660. Add incremental encrypted catalog sync with a bounded delta cursor so unchanged scheduled editor polls avoid full page listing and decryption.

- Spec 0659. Extract declarative server route policy, capabilities and OpenAPI generation into the `ion-server` crate behind root facades.

- Spec 0658. Consolidate persistence port traits and cluster snapshot DTOs in `store/ports.rs` and record the `ion-storage` evaluation (ADR-031).

- Spec 0657. Extract the typed core client and request-based resource modules into the `ion-client` crate behind the root client facade.

- Spec 0656. Extract device identity/HPKE/MLS/crypto helpers into the `ion-e2ee` workspace crate and keep `ion-model` pure domain data.

- Spec 0655. Extract shared API request/response/envelope/error contracts into the independent `ion-contract` workspace crate.

- Spec 0654. Remove the retired legacy encrypted vault, encrypted attachment and encrypted sync-log flows and persistent catalog fields.

- Spec 0653. Consolidate private and MLS encrypted page snapshot writes through one revisioned server store path.

- Spec 0652. Define the E2EE recovery and device-loss matrix, including last-administrator and all-device loss limits.

- Spec 0651. Record the definitive E2EE architecture and retire legacy vault, sharing, attachment and sync formats (ADR-030).

- Spec 0650. Show MLS revocation impact before confirming device revocation, keep emergency revocation available and send signed DELETE payloads over HTTP.

- Spec 0649. Require a saved, conflict-free encrypted revision before changing page access and show the revision being shared.

- Spec 0648. Resolve encrypted editor conflicts by comparing local/remote versions, saving the draft as a new encrypted page or reloading remote after confirmation.

- Spec 0647. Replay confirmed MLS saves idempotently with bounded receipts and reconcile a lost desktop save acknowledgement using the same signed request.

- Spec 0646. Isolate per-page MLS refresh failures, roll back only the failed page and keep valid catalog pages and durable device progress.

- Spec 0645. Re-admit removed MLS devices with lifecycle-aware Welcome replacement and persistent checkpoint ordering.

- Spec 0644. Preserve active encrypted editor drafts across in-flight remote refreshes and record genuine remote conflicts.

- Spec 0643. Verify additional MLS-only devices without a legacy key envelope and restrict legacy recovery to workspace owners.

- Spec 0642. Confirm device revocation from Encryption settings and rotate page keys with an OpenMLS self-update when the roster is unchanged.

- Spec 0641. Grant and revoke encrypted page access from the desktop. Recipients can join and edit with device-local MLS state, and access changes recover after a lost acknowledgement.

- Spec 0640. Deliver signed MLS page mutations with atomic grants, ciphertext and membership commits. Block same-epoch writes until revoked leaves are removed.

- Spec 0639. Persist OpenMLS state in device-bound checkpoints and verify KeyPackages against enrolled device keys.

- Spec 0638. Create and edit encrypted page titles and text blocks on desktop with automatic ciphertext saves and revision conflict handling.
- Spec 0637. Adopt four-digit spec filenames, group documentation by topic and consolidate the R18 evidence in the review ledger.

- Spec 636. Record the E2EE release boundary and require independent deployment evidence.
- Spec 635. Exercise deployment images, SFTP transport and PostgreSQL restore with disposable resources.
- Spec 634. Exercise desktop encrypted writes through SQLite, backup CLI and clean profile recovery.
- Spec 629. Deliver an opaque device envelope with a signed final verification.
- Spec 628. Pair a new desktop through a signed public request before code confirmation.
- Spec 633. Separate enrollment and verification handlers from workspace routing.
- Spec 632. Run remote encryption operations off the frame thread and bind results to the active session.
- Spec 631. Refresh visible device state and count only trusted devices for this member.
- Spec 630. Disable conventional sharing in encrypted desktop workspaces until group changes are integrated.
- Spec 627. Publish verified media before database restore with a resumable marker.
- Spec 626. Initialize disposable Restic repositories and prepare container lock volumes.
- Spec 625. Reconcile local verification codes when challenges are replaced or retired.
- Spec 624. Migrate only eligible legacy first-device records on snapshot load.
- Spec 623. Resume interrupted desktop setup from private credentials.
- Spec 622. Detach revoked device identity during explicit recovery.
- Spec 621. Release the Restic job lock before sleeping between backup cycles.
- Spec 620. Group temporary Restic paths by stable host and tag for retention.
- Spec 619. Build the server runtime by default and pin container targets.
- Spec 618. Keep encrypted collaboration records separate across local catalog transitions.
- Spec 617. Reject conventional editor writes in encrypted workspaces.
- Spec 616. Add code-confirmed trusted-device verification with HPKE-sealed comparison codes, signed acknowledgements/confirmations, trust states and desktop verification UI.
- Spec 615. Keep trusted E2EE desktop devices unlocked across restarts and shutdowns through sealed per-device content-key envelopes, making device unlock primary and the recovery key a secondary fallback.
- Spec 614. Wire the desktop UI to E2EE workspace creation, lock/unlock with recovery key, trusted-device display and visual sharing status/management.
- Spec 613. Make Restic backup/retention tags, optional hourly and keep-within windows, dry-run maintenance and restore-drill tag selection configurable with validation.
- Spec 612. Add verified PostgreSQL multi-node backup/restore bundle scripts with optional shared-content archive, SHA-256 manifest, secret-safe connection handling and PITR/consistency documentation.
- Spec 611. Add E2EE encrypted backup/restore/key-recovery verification, bundle plaintext leak scans, tamper matrix and the documented release gate requiring independent cryptographic review.
- Spec 610. Add E2EE client-side decrypt/local search, export, private encrypted history versions, AI processing policy and metadata-only webhook redaction.
- Spec 609. Add signed encrypted CRDT sync logs with cursor resume, active-device/sequence validation, hash-chain verification, local trusted-head persistence and rollback/equivocation detection.
- Spec 608. Add per-page OpenMLS groups with device credentials, KeyPackage/Welcome joins, commit processing, epoch-rotating revocation/application messages, and page-share ACL enforcement for E2EE pages/attachments.
- Spec 607. Add client-encrypted chunked attachment packages with encrypted metadata, tamper/reorder checks, opaque chunk routes/revisions and private local ciphertext cache.
- Spec 606. Add explicit E2EE workspace mode, HKDF-derived per-page AES-256-GCM content encryption, encrypted page CRUD with revision conflicts, plaintext-route gating and a private local ciphertext cache.
- Spec 605. Add OpenMLS/Ed25519 device identities, HPKE X25519 key envelopes, credential-store key persistence, approval/revocation signed device APIs, and opaque recovery-key bundles/routes.
- Spec 604. Document the E2EE threat model and select OpenMLS (RFC 9420) + HPKE (RFC 9180) in ADR-029, including reduced-trust web warning and page-permission/recovery/rollback boundaries.
- Spec 603. Add `--verify-restic-backup` restore drills that select Restic snapshots, restore/verify complete workspace bundles in temporary directories, clean up on success/failure and emit private JSON status plus Prometheus metrics for alerting.
- Spec 602. Add admin-only Restic integrity-check/retention job with separate credentials, configurable keep-last/daily/weekly/monthly/yearly policy, SFTP SSH-command support and immutability/key-custody documentation.
- Spec 601. Add an external Restic/SFTP backup job with staged verified bundles, job locking, secret-file validation, a dedicated non-root backup image/profile and deployment/smoke documentation.
- Spec 600. Coordinate online workspace backups with upload storage using a shared/exclusive cross-process lock, fsync uploaded bytes and directories before database commit, and wire a writable lock volume into the production Compose backup profile.
- Spec 599. Streamline the technical study guide: remove duplicate study-plan/reading-method/article sections and neutral job/interview framing while keeping the levels, 18 study questions and answers, experiments, benchmark case study, dogfooding template and consolidated 12-week plan.
- Spec 598. Remove the unused legacy desktop JSON profile migration and `.pre-sqlite.bak` backups; fresh SQLite profiles seed directly and leave unrelated JSON files untouched.
- Spec 597. Expand the technical study guide with learning levels, 18 answered interview questions, lab experiments, public-evidence articles, the benchmark case study, dogfooding incident records, career/AI guidance, a 12-week plan and current SQLite/domain-crate/E2EE architecture.
- Spec 596. Add client-side Argon2id/AES-256-GCM E2EE workspace/page envelopes, the opaque `/api/v2/e2ee/vault` server endpoint with structural validation, SDK methods and tamper/AAD/limit/API tests.
- Spec 595. Extract the pure domain model into the `crates/ion-model` Cargo workspace crate behind a stable `src/model.rs` facade, with compiler-enforced dependency boundaries, Dockerfile copy, updated docs links and architecture tests.
- Spec 594. Make SQLite the default desktop profile with schema v6 catalog tables, byte-preserving `.pre-sqlite.bak` migration backups, rollback cleanup, legacy JSON compatibility and reopen/recovery tests.
- Spec 593. Record ADR-028 deferring desktop SQLite default migration, Cargo workspace split and end-to-end encryption with explicit revisit and compatibility criteria.
- Spec 592. Record ADR-027: extensions are delivered through the versioned API, scoped tokens, webhooks, OpenAPI and SDKs; any future plugin runtime must be capability-scoped and versioned.
- Spec 591. Document the reproducible benchmark and cross-application comparison protocol, including environment, fixture, percentile, allocation and alternating-run evidence requirements.
- Spec 590. Add Gallery, Timeline and grouped Chart views with typed grouping and desktop renderers, keeping Form/Map/Dashboard explicitly unsupported; link the SDK overview from README.
- Spec 589. Add zero-dependency TypeScript and Python v2 SDKs, an importable n8n pages workflow with scoped bearer auth, and SDK contract drift tests.
- Spec 588. Add scoped integration tokens with hashed storage, role-intersected capabilities, create/list/revoke routes, expiry checks, token-management isolation and SQLite schema v5 persistence.
- Spec 587. Publish a generated OpenAPI 3.1 contract at `/api/v2/openapi.json` with policy-backed paths, methods, security, version header and DTO schemas plus conformance tests.
- Spec 586. Add the deferred physical Android tablet validation protocol and evidence checklist, linked from the readiness matrix and build guide.
- Spec 585. Connect the browser workspace to ticket-authenticated WebSocket change feeds and presence with reconnect, ping, dirty-edit deferral and conflict-safe block saves.
- Spec 584. Rebase offline edits across checkpoint resets with three-way text merging, title/property/block-structure preservation, additional metadata updates and explicit conflict records.
- Spec 583. Add rollup evaluation over relation targets with decimal aggregates, date/array modes, cycle detection, formula integration and desktop rollup configuration.
- Spec 582. Add a safe typed formula engine with decimal arithmetic, property/function evaluation, recursive references, cycle detection, automatic recomputation and desktop expression editing.
- Spec 581. Store number properties, formula/rollup results and numeric view filters as exact decimals with fractional JSON round-trip and desktop cell parsing.
- Spec 580. Add relation property creation, validated single/multi relation assignment, target resolution, backlinks and desktop relation cells.
- Spec 579. Render and create persisted typed database views (table, board, calendar, list) from the desktop, with schema-derived grouping and typed calendar groups.
- Spec 578. Replace the desktop fixed-column database with a typed schema editor and typed table cells, add pure property/option/row/cell operations, and persist typed database edits through workspace diffs.
- Spec 577. Resolve an owning page's inline database and active data source from the typed model, with legacy table-row migration, round-trip and idempotency coverage.
- Spec 576. Add the single-node dogfooding runbook with complete workspace backup/restore, Markdown export, disposable-workspace rules, the conlang workspace and the four-week triage cycle.
- Spec 575. Publish multi-architecture server images to GHCR with provenance and SBOM attestations on release tags, honor `ION_OF_NOTES_IMAGE` in both Compose stacks, and document the prebuilt-image quick start and local fallback.
- Spec 574. Reconcile the README multi-node limitation with the spec 461 fix and bring the documentation status range and spec catalog through spec 573.
- Spec 572. Redirect browser visits at the server root to the workspace at `/app`.
- Spec 571. Add native Windows and Linux server tray controls for opening local administration, restarting the listener, and shutting down.
- Spec 570. Add a desktop tray, login launch preferences, global shortcuts, and floating workspace search and assistant windows.
- Spec 569. Share Enter behavior across desktop composers and enforce workspace approval preferences when saving assistant answers as pages.
- Spec 568. Restore desktop tabs on startup and support last visited, top sidebar page, Library, and assistant destinations.
- Spec 567. Use XDG and AppData profile paths, preserve explicit overrides, and keep existing Linux profiles accessible.

- Spec 566. Rebase offline local block text edits onto checkpoint reset snapshots and dispatch them with the new generation across desktop reset and stale-update recovery paths.

- Spec 565. Add page-marker delta projection support to the deterministic cluster harness and cover marker-opt-out coherent fallback explicitly.

- Spec 564. Reuse stored block JSON for unchanged blocks in PostgreSQL scoped page/block writes and SQLite page/block/full writes; only genuinely new or changed blocks serialize once.

- Spec 563. Add compact CRDT checkpoints with generation tracking, explicit stale-client reset broadcasts, generation-aware sync/update transport and stale-update rejection across local, HTTP, WebSocket and cluster paths.

- Spec 562. Match reparsed blocks by stored content against the full-snapshot baseline so unchanged block JSON is reused instead of serialized again.

- Spec 561. Add SQLite page-marker projection deltas so the shipped SQLite adapter loads only changed/removed pages instead of always falling back to a coherent snapshot reload.

- Spec 560. Rerun larger opt-in clustered/amplification/CRDT generation benchmarks, record the results, close the performance-residual ledger, docs, study guide and completeness checks, and clear stale PID-reused temporary directories in shared test helpers.

- Spec 559. Add incremental page-delta projection loading for PostgreSQL alternating nodes, reuse unchanged block JSON by baseline payload identity during full-scope COPY staging, and update CRDT generation documents in place without copying history.

- Spec 558. Record the passing schema 6→16 Docker rolling rehearsal (`850af42`) and reconcile residual closure, current findings, study-guide chapter 21, schema v16 and 49 PostgreSQL scenarios.

- Spec 557. Add bounded resumable `ClusterMaintenance` slices for PostgreSQL deferred-cleanup recovery and publication pruning, attach them to PostgreSQL server composition and run them on a periodic background router task without holding the server mutex.

- Spec 556. Persist deferred token-specific workspace cleanup entries in schema v16 so recovery survives process restart, rotate the durable queue to the 64-entry bound and add restart regression coverage.

- Spec 555. Move webhook, digest and browser-push worker lease claim/renew/release outside the shared server mutex via cloned ClusterWiring helpers; add gated-coordinator regression and update the worker_lock benchmark.

- Spec 554. Add the seventeenth-review ledger/current-open-findings rows, consolidated ledger row 17, study-guide chapter 20, docs completeness test, and current schema v15 / 47-scenario reconciliation across docs and AGENTS.

- Spec 553. Extend the distributed-systems-correctness and deep-code-review skills and references with renewal operation identity, bounded/deferred compensation, paged/budgeted maintenance, split deadline diagnostics, retained gate logs and committed-range whitespace checks.

- Spec 552. Document schema v15 worker renewal operation identity, bounded cleanup outcomes/metrics, deferred workspace-cleanup recovery, maintenance discovery budgets and honest v15 verification boundaries across data model, architecture, requirements, multi-node, deployment and glossary docs.

- Spec 551. Add the opt-in PostgreSQL `worker_lock` benchmark measuring shared server-lock hold and waiter blocking during worker claim/renew/release, including row-lock contention, and record the diagnostic results in the performance roadmap.

- Spec 550. Split the 6,345-line PostgreSQL integration suite into focused modules under `tests/multi_node_postgres/` while preserving all 47 opt-in scenarios and the test target name.

- Spec 549. Retain complete failed test-gate logs under `target/gate-logs/`, surface them on failure, and enforce committed-range whitespace checks from the merge base in local gates, CI and docs tests.

- Spec 548. Separate and tighten post-commit deadline rejection, cleanup correctness and contention tests around explicit delay and cleanup budgets.

- Spec 547. Make publication maintenance cursor-resumable with deadline-bounded discovery, bound startup maintenance under contention, and add fairness/progress tests for fresh, pending and backlogged workspaces.

- Spec 546. Add independent publication-maintenance budgets for deleted rows, scanned workspaces, committed batches and elapsed deadline, with deadline-bounded batch transactions and regression coverage.

- Spec 545. Replace full workspace-id materialization in publication maintenance with deterministic keyset-paginated eligible-workspace discovery and resumable progress.

- Spec 544. Add real PostgreSQL post-commit contention matrix verifying bounded cleanup under row lock, deferred metrics and expired ownership takeover through TTL fallback.

- Spec 543. Add observable bounded deferred recovery for uncertain workspace ownership cleanup, with token-specific queueing, recovery counter/pending metrics, lease release handling and row-lock uncertainty regression.

- Spec 542. Introduce a shared bounded ownership-cleanup contract with classified outcomes, observable cleanup metrics and bounded connection/lock/statement budgets for worker and workspace compensation, with a row-lock contention regression.

- Spec 541. Add in-memory and PostgreSQL regression matrices for overlapping renewals, equal expiration timestamps, delayed older releases and delayed cleanup after ownership reassignment.

- Spec 540. Verify full-identity conditional worker cleanup: a timed-out older renewal cannot revoke a newer successful renewal in the same generation.

- Spec 539. Add a monotonic worker renewal operation identity (`renewal_revision`) with schema v15 support, exact cleanup/release matching and delivery-lease retention, preventing older lease representations from affecting newer renewals.

- Spec 538. Record the sixteenth-review ledger/current open findings and reconcile documentation with the passing schema 6→14 Docker rolling rehearsal (2026-12-27, commit `df73755`, artifact `target/review16-77547382/summary.json`), with docs completeness tests.

- Spec 537. Add technical study guide chapter 19 covering sixteenth-review projection provenance, failed-operation isolation, mandatory recovery, bounded cleanup, post-commit deadlines and equivalent benchmark workloads.

- Spec 536. Extend distributed-correctness, performance-engineering and deep-code-review skills with sixteenth-review lessons on projection provenance, failed-operation isolation, deadline-bounded post-commit validation and equivalent benchmark workloads.

- Spec 535. Standardize clustered benchmark workloads at 20+ samples and use nearest-rank p95 with a regression test and sample-population enforcement.

- Spec 534. Assert clustered benchmark fixture cardinality, applied/final mutation content and exact projection-load counts for warm, cold, peer-invalidated, recovery and same-node write workloads.

- Spec 533. Separate clustered CRDT incremental-edit and full-state update workloads, reporting update payload bytes and asserting incremental updates are smaller.

- Spec 532. Separate clustered benchmark workloads for warm reads, cold reads, peer-invalidated reads and failed-write recovery with a counting/fault-injecting store wrapper.

- Spec 531. Bound post-commit workspace and worker ownership validation clock reads inside the caller deadline with transaction-local timeouts and cleanup on timeout/expiry, plus deterministic delayed-response regressions.

- Spec 530. Commit maintenance publication-identity prune batches in independent transactions with per-workspace and all-workspace admin budgets while protecting pending publications, with a row-lock independent-commit regression.

- Spec 529. Bound ordinary publication-identity cleanup to a small pending-aware batch per publish transaction, preventing unbounded tail latency from large expired identity backlogs.

- Spec 528. Add cross-path regression matrices covering rejected membership, sharing, account, comment, workspace and CRDT mutations through recovery read, unrelated write and fresh-node restart, plus real PostgreSQL cross-node convergence and restart state.

- Spec 527. Invalidate cached cluster projections on failed or uncertain persistence and require a fresh coherent reload before serving or reusing state; fail closed with 503 while authoritative recovery is unavailable.

- Spec 526. Route sharing, invitation, webhook and outbox mutations through cloned collaboration candidates committed only after durable success, isolating rejected mutations from later unrelated writes and restarts.

- Spec 525. Advance the authoritative collaboration generation for every persistent collaboration mutation and reject same-version divergent collaboration writes in PostgreSQL fencing, with stale-node and idempotent-share regressions.

- Spec 524. Load cluster projection snapshots and authoritative revision markers from one repeatable-read transaction (and return revisions from fenced writes), preventing a stale projection from being cached with newer markers and overwriting acknowledged collaboration mutations.

- Spec 523. Document mixed-version compatibility windows and verification boundaries across ADR-026, deployment and multi-node guides; distinguish recorded schema 6→11 Docker rehearsal from schema 12-14 integration verification.

- Spec 522. Add technical study guide chapter on ownership timing after blocking writes, schema defaults/triggers, cursor discontinuities, projection reuse and end-to-end measurement.

- Spec 521. Extend distributed-correctness, performance and deep-review skills with fifteenth-review lessons and reusable reference checklists.

- Spec 520. Record fifteenth-review ledger and stable current-open-findings anchor, reconcile schema v14/specs 505-523 across docs, performance roadmap and module maps, and keep migration repair regression valid through v14.

- Spec 519. Add contention deadline matrix regression verifying timed-out workspace acquisitions preserve released and active ownership rows/tokens, alongside delayed ownership atomicity regressions.

- Spec 518. Add mixed-version interrupted-publication rehearsal across independent PostgreSQL connections, proving trigger identity preserves the pending sequence through event eviction and restart.

- Spec 517. Add exhaustive borrowed block JSON serialization equivalence test across block kinds, optional fields, rich text, images, colors, reactions and nested children.

- Spec 516. Extract shared PostgreSQL ownership-window validity helpers and apply them to workspace and worker lease active/returned lifetime checks.

- Spec 515. Propagate PostgreSQL subscription initialization sequence-lookup failures instead of silently starting at cursor zero, with table-unavailable recovery regression.

- Spec 514. Add opt-in long-lived CRDT workload benchmark covering repeated edits/replacements, returning clients, simultaneous editors, nested blocks/properties and deleted history with convergence assertions.

- Spec 513. Measure PostgreSQL COPY snapshot staging breakdown: block serialization/COPY dominates full replacement (~93% debug large); document keeping allocation improvements and future binary/cached serialization path without reverting.

- Spec 512. Add schema v14 retention-oriented publication identity index and batched proactive cleanup with 1,500-identity pending-protection/plan regression.

- Spec 511. Add lightweight authoritative revision/marker checks and reuse coherent cluster projections across requests, reads, events and successful writes, with snapshot-load accounting and revocation regressions; typical sequential/read/CRDT request latency and allocation drop ~6-14x.

- Spec 510. Add opt-in complete clustered request-path benchmark matrix covering sequential/alternating REST edits, reads and CRDT updates with baseline latency/allocation evidence.

- Spec 509. Require explicit reset for event cursors ahead of authoritative history in PostgreSQL/in-memory buses and subscriptions, and add ahead progress classification.

- Spec 508. Add schema v13 cluster_events trigger registering legacy publication identities so mixed-version event eviction preserves pending sequences, with migration fixture updates and regression.

- Spec 507. Add schema v12 publication identity timestamp default/repair with old-writer-shaped insert and retention/pending regressions.

- Spec 506. Calculate worker claim expiry inside INSERT/UPDATE, re-check ownership expiry at renewal execution time and validate post-commit lifetime, with delayed claim/takeover/renewal regressions.

- Spec 505. Calculate PostgreSQL workspace lease expiry inside the ownership write, validate post-commit authoritative lifetime and retry/cleanup expired results, with delayed INSERT/UPDATE and blocked-deadline regressions.

- Spec 504. Make authoritative CRDT generation replacement delta-only across title, block text, structure, properties and rows; fix the CRDT matrix fixture block count (100 pages x 50 blocks, not x 5,000) and record corrected encoding/hydration and generation reconstruction results.

- Spec 503. Stage PostgreSQL snapshot pages/blocks through COPY into transaction-local tables and diff/upsert/delete server-side without transferring existing JSON, add byte-compatible borrowed block JSON projection, batch block upserts, fix quadratic benchmark fixture construction, and add bulk snapshot regression coverage.

- Spec 502. Reconcile schema v11, copy-on-write structural persistence, schema 6→11 blocked-write rolling rehearsal, PostgreSQL benchmark/CRDT matrices (including the passing release `very_large` run) and R14 follow-up ledger evidence across docs, module maps and spec index.

- Spec 501. Extend the rolling migration rehearsal to replace a node while an old-schema write is actively blocked on a database row lock, verify rollback/preservation of confirmed state, expire the killed node's lease and guard the scenario in deployment tests.

- Spec 500. Add schema v11 cached collaboration snapshot hashes and incremental history validation, proactive publication-identity startup sweep, shared PostgreSQL interleaving fixtures, CRDT encoding/hydration benchmark, and modularize PostgreSQL store/cluster adapters into responsibility-focused modules.

- Spec 499. Add copy-on-write page-diff persistence for clustered structural edits: compute changed/removed pages against the last durable snapshot, avoid cloning untouched pages in subpage/trash helpers, delete removed page/block/CRDT rows, and benchmark structural page creation.

- Spec 498. Record the fourteenth-review ledger (R14-01..R14-12), reconcile guides/requirements/index/backlog/AGENTS with schema v10, scoped persistence, benchmarks, retention ADR and deterministic tests, and add automated R14 ledger/consistency checks.

- Spec 497. Extend distributed-systems-correctness and deep-code-review skills with migration-of-unfinished-work, post-blocking time, same-lease writer races, active-system initialization, deadline timing, controlled interleavings and identity retention lessons.

- Spec 496. Derive rolling-migration schema labels/artifact names from source, add legacy and post-migration mixed-version publication recovery scenarios to the Docker rehearsal, and guard against obsolete labels.

- Spec 495. Add opt-in PostgreSQL write/read amplification benchmark matrix (small/typical/large/very_large/collab_heavy) with WAL, database growth, heap blocks, scans, row counts, allocation and latency; record measured results.

- Spec 494. Bound publication identity retention with schema v10 timestamps, a 7-day configurable horizon, pending-publication protection in PostgreSQL, in-memory time/count bounds, ADR-026, and retention tests.

- Spec 493. Carry explicit page/block write scopes into PostgreSQL cluster persistence so ordinary page and block edits update only affected rows instead of scanning and serializing the complete workspace; add scope timestamp-preservation regression.

- Spec 492. Make PostgreSQL subscription reset tests deterministic via explicit known cursors, covering gapped reset/resume and current-cursor deliveries without timing assumptions.

- Spec 491. Make remote departure tests advance simulated time explicitly, add near/past-deadline and repeated close/disconnect coverage, and expose DeparturePendingReason diagnostics derived from existing readiness checks.

- Spec 490. Bound PostgreSQL lease acquisition row locks, statements, commits and cleanup with the caller's remaining deadline; pass remaining budget into pool connection factories and add row-lock/pool deadline regressions.

- Spec 489. Evaluate PostgreSQL worker claim and renewal expiry from fresh post-lock database time; reject blocked renewal after expiry and keep newer generations intact.

- Spec 488. Evaluate PostgreSQL workspace lease expiry with database time read after acquiring the lease-row lock; add row-lock contention regression.

- Spec 487. Lock authoritative PostgreSQL revision rows before validating expected revisions so concurrent writes sharing one lease token cannot both commit; add workspace and collaboration-only serialization regressions.

- Spec 486. Separate PostgreSQL initialization locking from a fresh repeatable-read startup snapshot so concurrent startup against active mutations returns one committed workspace/collaboration pair.

- Spec 485. Add schema v9 publication-identity backfill and runtime discovery so retained legacy or mixed-version PostgreSQL publications recover their original sequence without blocking clustered requests; document explicit republish-once policy for already-evicted pending events.

- Spec 484. Add the distributed-systems-correctness skill, deep-review durable-result rule, study-guide lessons and thirteenth-review ledger.

- Spec 483. Replace full PostgreSQL page/block rewrites with incremental changed-row persistence and timestamp-preservation coverage.

- Spec 482. Make external PostgreSQL/Redis integration gates fail when explicitly required without configuration and guard CI/smoke wiring.

- Spec 481. Store durable publication identities in schema v8 so retries remain deduplicated after event retention eviction.

- Spec 480. Replace subscription gap skipping with explicit typed reset notifications and preserve publication deduplication.

- Spec 479. Initialize missing cluster snapshots transactionally under a database advisory lock so concurrent starters converge on one workspace/collaboration pair.

- Spec 478. Enforce complete lease acquisition deadlines across pool checkout and bounded advisory-lock attempts, and use PostgreSQL clock time for lease/worker expiry.

- Spec 477. Retain released worker lease generations and reject delayed release/renewal from older ownership periods.

- Spec 476. Load workspace, pages, blocks and collaboration history through repeatable-read snapshots with a combined cluster snapshot read.

- Spec 475. Fence clustered writes with the active lease token and expected durable revisions inside the accepting PostgreSQL transaction, rejecting expired/overwritten writers and preserving all acknowledged edits.

- Spec 474. Add backward-compatible PostgreSQL schema v7 content-size metadata/trigger and the independent cross-version v6→v7 rolling migration rehearsal with old-image fail-closed guard.

- Spec 473. Add the independent two-node container rehearsal covering startup validation, cross-node auth/pages/CRDT/media, backup/restore, outage recovery and rolling replacement, and record complete runtime/operational readiness evidence.

- Spec 472. Implement production PostgreSQL shared revision/worker/event/content adapters and multi-node startup wiring, readiness probes, bounded pooled connection recovery and blocking-task store calls for async handlers.

- Spec 471. Override the external-image SQLite command in compose/smoke wiring and record passing PostgreSQL/Redis, Docker backup/restore and Android emulator smoke verification.

- Spec 470. Document the independent multi-node runtime/operational verification prerequisites, scenario matrix, evidence rules and pending readiness gates.

- Spec 469. Add the opt-in media range seeking/allocation matrix with byte-count assertions and recorded measurements.

- Spec 468. Consolidate background account operations in one controller with a narrow view projection, expose localized accessible pending status and label server-settings credential fields across locales.

- Spec 467. Preserve original review finding IDs with dedicated specification columns, automate ledger completeness checks and reassess the outstanding R8-10 benchmark-cache and R8-12 restore-interruption findings.

- Spec 466. Classify distributed reseed fallback outcomes, expose recovery counters and latency metrics, record the CRDT generation benchmark matrix and guard repeated authoritative replacements.

- Spec 465. Introduce authorized immutable media descriptors and bounded content-store range reads so video range requests do not hold the server lock or materialize the complete object.

- Spec 464. Complete account operations from immutable submitted values, clear sensitive drafts, disable busy credential controls and wait for pending account operations before closing.

- Spec 463. Persist membership/account reconciliation records with roster changes and reconcile account removal, orphan reassignment and old-session cleanup idempotently across failures and restarts.

- Spec 462. Return a typed webhook retry outcome, report 503 when retry persistence fails or its commit acknowledgment is unconfirmed, and reconcile in-memory deliveries with durable state.

- Spec 461. Persist authoritative collaborative document generations in the atomic cluster document store, record ADR-025 and prevent missing-origin REST/CRDT replay from duplicating or persisting content.

- Spec 460. Performance and release assurance.

- Spec 459. Product, clean-room, UI and game workflows.

- Spec 458. Portable Rust project foundations.

- Spec 457. Deliver supplied reviews and feature sets as batches with one verified local commit per fix or feature.

- Spec 456. Reconcile setup, storage and collaboration guides, restore original review IDs and record twelfth-review findings. Documentation only.

- Spec 436. Authenticate the initial remote workspace request and verify Android login and reconnection across a server restart.
- Spec 437. Reseed CRDT documents with a fresh generation client id and replacement operations so REST resets converge clients with older state vectors.
- Spec 438. Route roster/profile/push/digest collaboration writes through the cluster document transaction and remove collaboration persistence from the auth account-deletion port.
- Spec 439. Revalidate clustered WebSocket CRDT authorization after shared reload and event catch-up under the workspace lease.
- Spec 440. Preflight binary uploads before reading the body, reuse the charged rate budget and validate video containers from borrowed bytes.
- Spec 441. Make local-desktop SQLite/JSON backend selection explicit and fail closed on missing `--database` or conflicting declarations.
- Spec 442. Localize Account and Notifications settings copy, status messages and confirmation modal across English, pt-BR and Esperanto.
- Spec 443. Record the eighth- and ninth-review ledgers and derive spec-link/status consistency checks through the latest implemented specification.
- Spec 444. Use UTF-8 byte offsets for Yrs text inserts/deletes during CRDT reseeding and desktop edits, with accented and emoji convergence tests.
- Spec 445. Carry exact CRDT generation replacements in cluster Change events and separate lazy-seed from generation client ids so catch-up operations replay in order.
- Spec 446. Require UpdateContent for WebSocket CRDT updates and ReadContent for CRDT sync so Guest Edit shares cannot bypass HTTP capability checks.
- Spec 447. Run digest, browser-push cleanup and webhook outbox mutations under the cluster workspace guard with worker leases, and commit member removal before auth cleanup.
- Spec 448. Localize Settings switch accessibility labels and translate Account/Notifications source descriptions only once at setting_row.
- Spec 449. Record the tenth-review R10 ledger and reconcile current spec status through 449 with derived docs checks.
- Spec 450. Preserve peer CRDT history with local generation reseeding when a remote REST change carries no replacement update.
- Spec 451. Make cluster reset reseeds deterministic and history-scoped so identical nodes converge and divergent histories use distinct generation client ids.
- Spec 452. Refresh existing WebSocket connection capabilities after role changes so demoted Members lose CRDT update rights immediately.
- Spec 453. Remove the nested workspace lease on clustered webhook retry requests so manual retries persist updated delivery attempts.
- Spec 454. Reconcile orphan auth accounts on re-invitation or registration after membership-removal auth cleanup failure and clear old sessions.
- Spec 455. Record the eleventh-review R11 ledger and reconcile current status through 455 with derived docs checks.
- Spec 435. Keep swipes available for document scrolling without starting mouse-style cross-block selection.
- Spec 434. Use OpenGL ES for Android rendering and verify that a locally edited page survives an emulator restart.
- Spec 433. Capture the populated native video dialog in each supported locale.
- Spec 432: Rebuild embedded translations when a supported catalog changes without a Rust source edit.

- Spec 431: Preserve typed cluster failures and recover malformed events by reloading authoritative state before consuming later events.

- Spec 430: Extract cluster publication, bounded event consumption and reset recovery from the server facade and consolidate their application integration.

- Spec 429: Reconcile uncertain clustered v2 document writes by idempotency key and deduplicate accepted WebSocket CRDT updates by member, page and update bytes.

- Spec 428: Store cluster document publications in the originating SQLite or PostgreSQL transaction so another node can deliver them after interruption.

- Spec 427: Accept clustered document changes at the atomic snapshot commit and repair a lagging coordination revision from the durable workspace.

- Spec 426: Report bounded cluster event catch-up progress and defer projection-dependent requests while events remain outstanding.

- Spec 425: Coordinate concurrent SQLite writer crash tests in shared write rounds, capture child process failures and verify database integrity after interruption.

- Spec 424: Preserve interrupted cluster resets until authoritative reload and realtime resynchronization complete, then resume from the saved sequence.

- Spec 423: Advance the cluster consumer cursor after applying each envelope so a failed effect is retried in order.

- Spec 422: Preserve every unpublished cluster event in order across repeated publication failures and acknowledge only successfully published events.

- Spec 421: Write and validate a synced `COMMITTED` completion marker for complete workspace bundles, apply private permissions/Windows owner DACLs, and document the integrity-only authenticity boundary.

- Spec 420: Regenerate the AGENTS module inventory, reconcile work-status and ADR index ranges, align Android capability docs with code and enforce file-derived documentation checks.

- Spec 419: Classify benchmark environment mismatches with explicit approvals, compare per-scenario bytes budgets, record a real baseline commit/environment and cache a matching runner-image baseline in CI.

- Spec 418: Run remote password change/reset and invited registration on background jobs with typed results and session ownership, remove generic transport leaks from UI workers, and add semantic boundary guards.

- Spec 417: Distinguish native credential writes from availability-driven or explicitly disabled fallback, report fallback paths honestly during migration, and sweep crash-left credential temporary files.

- Spec 416: Scope image assets to their owning page in projections and media reads, with owner-only fallback for legacy unowned assets.

- Spec 415: Replace the timing-sensitive close-flush UI regression with deterministic injected store and catalog acknowledgments.

- Spec 414: Resolve the startup database/Redis adapters from validated deployment configuration and compiled features, rejecting conflicting or unavailable selections before serving.

- Spec 413: Fail closed clustered state reload and event sync, apply remote CRDT updates, route WebSocket CRDT through the shared lease and resync connected clients on event-log reset.

- Spec 412: Unify desktop collaboration session UUID format and remove the local video playback panic.

- Spec 411: Route binary media uploads outside JSON body limits with shared route-specific 50 MiB video and 5 MB media/attachment limits.

- Spec 410: Make the production backup profile a complete database+media workspace bundle and validate shipped Compose configuration in the recovery rehearsal.

- Spec 409: Keep container uploads under `/data` and fail startup/readiness when upload storage is unavailable.

- Android runtime verification: Fix wgpu adapter-limited device configuration/debug flags, add Android smoke retries, and verify launch plus first-frame capture on the Samsung Galaxy Tab A11+ AVD.
- Native desktop screenshot verification executed (`cargo run -- --screenshot shots/native-2026-12-20.png`), and the release benchmark artifact was produced (`target/bench/release.json`).

- Spec 408: Document multi-node operations, shared-media recovery and honest runtime/operational readiness gates.

- Spec 407: Add a two-node HTTP/WebSocket reconnect and interruption harness and sync clustered state on snapshot read paths.

- Spec 406: Reload shared sessions/access on clustered requests and propagate auth/access invalidation events across nodes.

- Spec 405: Add expiring generation-fenced worker leases and fence stale webhook worker results.

- Spec 404: Distribute ordered change, CRDT, awareness, presence and invalidation events across nodes with bounded resume.

- Spec 403: Add workspace-scoped shared content storage and route uploads, reads, quotas and cleanup through it.

- Spec 402: Add authoritative workspace revision leases and serialize shared-state writes across nodes.

- Spec 401: Add explicit deployment modes, prerequisite validation and fail-closed multi-node startup with the cluster wiring foundation.

- Spec 400: Record the Android level-by-level release readiness matrix and guard honest pending runtime/device gates.

- Spec 399: Verify Android tablet densities, visibility, named accessibility actions and keyboard input through the shared frame harness.

- Spec 398: Add the shared Desktop/Android platform capability matrix and capability-guarded native adapters.

- Spec 397: Add Android lifecycle flush policy and profile reopen/corruption recovery regressions.

- Spec 396: Add the automated Android emulator smoke script with logcat, first-frame screenshot and JSON evidence capture, plus shared platform data-directory boundaries.

- Spec 395: Reconcile the specification index and architecture tree, define the shared readiness vocabulary and enforce documentation consistency in the docs suite.

- Spec 394: Retain operation, phase, category and source in backup/restore and media staging errors while preserving I/O error kinds.

- Spec 393: Route detached remote UI work through composition-root helpers and guard the typed client and renderer boundaries with architecture and bearer regressions.

- Spec 392: Record correlated request, lock-wait and lock-hold percentiles per operation family across sustained, persistence, media, authentication and webhook scenarios.

- Spec 391: Separate benchmark coverage, compatibility and latency results, with missing scenarios and incompatible or inconclusive artifacts no longer passing.

- Spec 390: Add media session-replacement, staging cleanup and localized video message regressions.

- Spec 389: Render borrowed video rows in shared floating-dialog components and localize video operations, file sizes and error feedback.

- Spec 388: Isolate desktop playback files in the local profile, discard failed handoffs and sweep eligible staged media after 24 hours.

- Spec 387: Return the stored video upload record and reconcile the desktop projection using the server's creator, timestamps and status.

- Spec 386: Download desktop video through the typed client and a bounded binary transport shared by the local and HTTP adapters.

- Spec 385: Run desktop video reads, transfers and staging in background workers. Preserve the initiating page and session and coordinate pending video work with window close.

- Spec 384: Keep checked remembered-session reads read-only, report incomplete credential migration, publish private files atomically, and surface partial logout cleanup failures.

- Spec 383: Rehearse complete Docker workspace recovery with independent volumes, uploaded media and post-restore edits. Run the rehearsal in scheduled CI and before releases.

- Spec 382: Verify SQLite application data and hierarchy before recovery, reject database-only restore of external uploads, and publish through an owned staging directory.

- Spec 381: Add offline SQLite workspace bundles with verified upload bodies and recovery to a fresh data directory.

- Spec 380: Coordinate SQLite startup across processes, bound contention while switching to WAL, and report the failed initialization phase.

- Spec 359: Add filtered pagination contract regressions (filtered `has_more`, cursor query binding/mismatch and malformed cursor errors) and document the filtered-result semantics.

- Spec 358: Add workspace-scoped custom templates (snapshot a page, list/search, apply with fresh block ids, delete) with persistent settings storage and v2 API routes.

- Spec 357: Remove dead "soon" compose/shortcut entries and unsupported Library AI/Agents tabs; keep New page and Templates (opening the real starter template library) plus archive/trash views.

- Spec 356: Add the authorized v2 page move endpoint with destination write checks and cycle rejection, and connect remote page-action moves through the client; document the operation in the API contract.

- Spec 355: Complete local workspace deletion confirmation gating (trimmed exact-name match) and document the deliberate last-workspace safeguard and remote refusal.

- Spec 354: Validate and normalize invitation messages in the shared invite flow and verify they are delivered in the invitation email body without control-character injection.

- Spec 353: Record ADR-020 for the DOM/shared-contract `/app` strategy and add architecture guards against desktop imports, external origins, inline scripts, HTML string injection or WASM in the browser UI.

- Spec 352: Record ADR-021 (native browser video streaming, no server transcoding) and add the authenticated range-capable `GET /api/v2/media/blob/{id}` stream endpoint for validated MP4/WebM blobs.

- Spec 351: Add video media validation/naming (MP4/WebM, 50 MB) with blob-reference storage through the existing upload directory and quota, keeping video bytes out of workspace snapshots.

- Spec 350: Add `/app` page-image upload controls that call the shared media endpoint, persist the page icon asset reference, preview/reload it safely and keep the strict CSP/DOM-only script style.

- Spec 349: Share the media validation/normalization/naming pipeline between desktop and server builds and add the authenticated `POST /api/v2/media` upload endpoint with quota and page-write checks.

- Spec 348: Add email verification and self-service password reset with single-use hashed tokens, non-enumerating requests, cooldown/rate bounds, session revocation and persistent verified state.

- Spec 347: Route email delivery through a transport port with explicit Resend or authenticated SMTP submission configuration, canonical message rendering and failure classification.

- Spec 346: Standardize media as WebP 90% (lossless 1-bit PNG and sanitized SVG exceptions), with workspace-page-date asset names and future-video-ready naming/validation seam.

- Spec 345: Refine the sidebar preset settings layout with a narrower preview, persistent icon/title/copy header, full-row preset buttons with overlaid controls, compact options menu and New page shortcuts that keep Settings open.

- Spec 344: Add descriptions inside shared select option buttons and use the detailed option for sidebar preset classification.

- Spec 343: Add a shared vertically centered checkbox control and use it in dictionaries, people groups, server settings and onboarding.

- Spec 342: Raise the image upload/fetch limit to 5 MB per image and accept wider pixel dimensions, scaling them to the target asset size.

- Spec 341: Return all action buttons to the shared partially rounded radius while keeping pill ends on tab controls.

- Spec 340: Raise the save quiet period to 5 seconds and cover immediate forced saves when closing before the debounce expires.

- Spec 339: Draw spelling underlines inside the text row so misspelled words remain visible instead of clipped at the text boundary.

- Spec 338: Add missing English, Brazilian Portuguese and Esperanto translations for sidebar menu terms and route sidebar menu labels through the locale catalog.

- Spec 337: Hide sidebar sections already present in the active tab from the Add section menu and prevent duplicate section additions.

- Spec 336: Put the new preset name and Optional/Default dropdown side by side in the shared button-group row and align the icon picker height.

- Spec 335: Adopt the shared dropdown/menu style in People role controls and add reusable dropdown sections with muted captions and separators.

- Spec 334: Gate Save changes/Cancel on dirty sidebar preset drafts and add shared button-group layout for consistent gaps and button heights.

- Spec 333: Add a named horizontal gap between the sidebar tab list and preview columns without changing inner row spacing.

- Spec 332: Standardize primary action buttons on one shared pill style and radius across settings and dialog helpers.

- Spec 331: Sort bundled and custom spellcheck dictionary lists alphabetically by display name in preferences and dictionary settings.

- Spec 330: Restore spellcheck by enabling the bundled dictionary for the interface language on first use or legacy migration and resolving packaged `vendor/dictionaries` beside the executable.

- Spec 329: Raise the typing debounce to 1 s with a 5 s maximum hold, keeping forced transition flushes and fresh retry windows so typing causes fewer writes without unbounded in-memory edits.

- Spec 328: Add the `$project-sdd-workflow` skill covering the end-to-end Spec-Driven Development loop and planning-to-implementation handoff.

- Spec 327: Return the AccessKit Unix adapter to crates.io, remove the nexaccess Git override and vendor notices, and track the three informational zbus 5 advisories upstream.

- Spec 326: Return Yrs to the crates.io dependency, remove the vendored patch, and document the temporary `RUSTSEC-2026-0215` exception tracked upstream.

- Spec 325: Move the build to Rust 1.100.1, rename the desktop application shell to `IonOfNotesApp`, and remove local image-folder references from current documentation.

- Spec 324: Clear the ten remaining RustSec warnings through dependency replacements and enforce strict Cargo Audit warnings in GitLab. Normalize AVIF imports with a bounded decoder and preserve Yjs compatibility with the patched Yrs.

- Spec 323: Skip the GitLab Cargo cache in documentation checks and upgrade the PDF and XML import dependencies to patched versions.

- Spec 322: Add the deep-code-review skill and its standard review report format.

- Spec 321: Show the sign-in popup flow after logout and while choosing a self-hosted server.

- Spec 320: Highlight empty blocks covered by a drag selection and delete them with Backspace.

- Spec 319: Search image actions, open image discussions, and move or delete image blocks.

- Spec 318: Preview image drop boundaries and reserve the insertion slot while decoding.

- Spec 317: Return to sign-in after workspace logout and revoke remote sessions in the background.

- Spec 316: Preview workspace links locally and show only the address for external links.

- Spec 315: Add searchable block actions, block colors, and a full-row highlight while the menu is open.

- Spec 314: Move editor feedback to notifications and retain retry actions for save failures.

- Spec 313: Accept native image drops that arrive without a pointer position.

- Spec 312: Add image captions, comments, crop, download and an expanded viewer with zoom and pan.

- Spec 311: Drop images into document blocks and resize them from either edge.

- Spec 310: Offer local storage, an anonymous session or self-hosted sign-in on first launch.

- Spec 309: Add an optional Compose configuration for PostgreSQL persistence and Redis rate limits.

- Spec 308: Open block actions from the drag handle or Ctrl+/ in a focused block.

- Spec 307: Document the native Linux desktop build and dictionary installation. Verified startup and PNG rendering on Arch Linux under WSL2.

- Spec 306: Bundle 54 versioned Hunspell dictionaries with original licenses and independently selectable languages.

- Spec 305: License project-owned code under GNU AGPL version 3 and include the license in packaged releases.

- Spec 304: Reuse the workspace emoji and upload picker when creating or renaming a workspace.

- Spec 303: Keep parent page actions open while hovering and entering a nested destination menu.

- Spec 302: Put sidebar controls before document tabs in keyboard traversal and give page actions visible focus and keyboard tooltips.

- Spec 301: Show the displayed workspace name and icon in the sidebar switcher and its menu.

- Spec 296: Apply verified SQLite history deltas after a successful commit and fully reconcile when another connection writes.

- Spec 287: Benchmark WebSocket edit delivery, resume and memory with up to 25 subscribers and two editors.

- Spec 300: Audit the native desktop matrix and localize People role labels, with a regression across all desktop locales.

- Spec 299: Document desktop component contracts for layout, interaction, accessibility and localization.

- Spec 298: Give desktop transitions one readiness interface for local durability, remote edits and catalog publication.

- Spec 297: Compare JSON and SQLite save latency with the same retained-history fixture and verify both stores after reopening.

- Spec 295: Benchmark small SQLite saves at four retained history sizes and verify the state after reopening.

- Spec 294: Preserve legacy SQLite history on conflicting migration and verify rollback and reopen for joint workspace and history commits.

- Spec 293: Enforce immutable collaboration history in JSON and PostgreSQL and share the history contract tests across the three durable adapters.

- Spec 292: Load SQLite collaboration metadata and page history from one read transaction during concurrent writes.

- Spec 291: Reject conflicting or duplicate SQLite history revisions atomically and preserve unchanged rows on identical retries.

- Spec 290: Consolidate review findings, commits and residual risks into one ledger and reorganize the performance roadmap by objective, method and current/historical results.

- Spec 281: Separate transition state, coordination, presentation and recovery into the desktop transition module.

- Spec 286: Store SQLite page history versions in an incremental table with legacy JSON migration, pruning and explicit encoding errors.

- Spec 285: Benchmark cold and warm whole-document history persistence through the real JSON and SQLite save paths, separate from append.

- Spec 289: Expand the desktop visual matrix with overlay resize, Escape focus restoration, save-failure accessibility and deep-tree scale regressions.

- Spec 288: Run platform-specific session privacy tests in the release matrix, protect the Windows session DACL from inheritance and verify each runner's targets.

- Spec 284: Localize dynamic import and recovery messages across all locales and render recovery screens with shared controls.

- Spec 283: Apply acknowledged imports atomically and rebuild the local workspace projection from the server when local application fails.

- Spec 282: Return explicit snapshot encoding errors from page history instead of caching and persisting an empty string.

- Spec 280: Model desktop client and catalog ownership explicitly across available, operation and recovery states without placeholder handles.

- Spec 279: Preserve the visible draft for export and verified profile reopen when a workspace operation worker stops unexpectedly.

- Spec 278: Show delayed workspace operations with elapsed time, recovery export and deferred close while storage ownership stays with the worker.

- Spec 277: Publish and retry the desktop workspace catalog through an ordered background writer with coalesced revisions and awaited departure.

- Spec 276: Run catalog selection and workspace changes off the UI thread and retain the departing document after a failed rollback.

- Spec 275: Run desktop imports and catalog publication off the UI thread and acknowledge them before closing.

- Spec 274: Require cross-session assurance before publishing release assets and verify restart with a fresh server session.

- Spec 273: Record release evidence and expected ownership of credentials, recovery and background operations.

- Spec 272: Cover sidebar, editor, page actions and settings across desktop locales and scale factors.

- Spec 271: Add a debug-only gallery for shared desktop components, interaction states and optional captures.

- Spec 270: Benchmark concurrent collaborative edits and reads against an Axum loopback server and SQLite.

- Spec 269: Record structured page history and defer JSON encoding while preserving its wire format.

- Spec 268: Share block payloads across page snapshots and reduce first-write allocations on large pages.

- Spec 267: Record release-profile editing, history serialization and retained memory measurements.

- Spec 266: Exercise structural saves with a paused store and verify close recovery after a deterministic deadline.

- Spec 265: Coordinate close and connection changes through a single departure state and schedule autosave independently of undo.

- Spec 264: Queue local editor snapshots and confirm durability before publishing them to the catalog.

- Spec 263: Reset save errors and completion feedback when installing a new desktop workspace session.

- Spec 262: Retain failed catalog snapshots and retry publication independently of document edits.

- Spec 261: Wait for pending edits and local durability before changing the desktop connection.

- Spec 260: Identify memory-only sessions and offer retry, recovery export and explicit discard during close.

- Spec 259: Verify delayed remote saves through the desktop close handshake and exercise failed local close, recovery and subsequent exit.

- Spec 258: Measure snapshot cloning, first mutation, later edits and allocation costs for large documents and retained history.

- Spec 257: Add a desktop layout matrix across themes, locales and scales, plus opt-in capture from the native executable.

- Spec 256: Expose shared tab names and selected states, keep Enter available to focused controls, and label and focus clearable fields.

- Spec 255: Enforce title read-only behavior on locked pages and expand the shared widget and catalog architecture checks.

- Spec 254: Share loading, failed and empty member directory states across desktop surfaces, with a common retry action.

- Spec 253: Move local catalog publication and workspace transition coordination into the desktop session layer.

- Spec 252: Supersede pending server connections safely and scope document imports and covers to the editor session that initiated them.

- Spec 251: Fetch remote members and page permissions in the background while keeping the last successful directory available.

- Spec 250: Keep unadmitted editor edits pending when the local persistence queue fills and defer workspace reloads until pending edits are submitted.

- Spec 249: Show pending and acknowledged local saves, and retry a failed background write with an ordered full snapshot.

- Spec 248: Keep the viewport open while outstanding edits are sent and local durability or remote save completion is confirmed.

- Spec 247: Checkpoint the departing local workspace before installing another workspace, and verify recovery after a process interruption between writes.

- Spec 246: Share unchanged page data, block lookup data and historical JSON bodies across queued persistence snapshots, with the same serialized format and durability checks.

- Spec 245: Reconcile the review and architecture records and publish measured preview, snapshot and contention baselines.

- Spec 244: Render localized desktop server status messages in the active language, with checked translation keys and named values.

- Spec 243: Add architecture regression checks and report failures during best-effort session cleanup.

- Spec 242: Centralize server persistence coordination and order collaboration-only saves through the same background writer.

- Spec 241: Bound desktop page previews and skip catalog rewrites after ordinary page patches.

- Spec 240: Report desktop save failures and retain acknowledged page writes when retrying a partially successful batch.

### Desktop accessibility regression - spec-239

- Give Library disclosures accessible names and expansion states.
- Exercise assistive-technology activation at two viewport widths.

### Navigation and page tree components - spec-238

- Reuse document icons, clipped title labels, and accessible row names across the Library and sidebar.

### Settings and form components - spec-237

- Share settings-row layout and form fields across settings, with accessible labels and masked credential editing.

### Shared desktop surfaces - spec-236

- Centralize modal form sizing, frame styles, and outside-click dismissal for ordinary floating surfaces.

### Shared button and menu controls - spec-235

- Share icon and menu interaction feedback, including keyboard focus, and support labeled icon controls.

### Design token compliance - spec-234

- Centralize reviewed menu and form sizes, spacing, and error colors.

### Settings and account ownership - spec-233

- Give account actions their own controller for pending requests, results, and refresh scheduling.
- Keep preferences and settings navigation independent of account operations.

### Sidebar responsibilities - spec-232

- Keep sidebar composition separate from shortcut handling, customization, drag targets, tabs, footer controls, and page rows.

### Borrowed rendering projections - spec-231

- Render the icon picker from the workspace asset slice.
- Borrow the AI model catalog and response from the assistant settings without duplicating them in the shared frame.

### Feature-owned commands - spec-230

- Give Search, AI, and server connection typed command families with exhaustive handlers.
- Flush pending edits before explicit connection changes.

### Search request lifecycle - spec-229

- Cache successful searches by query and workspace version and retry recoverable failures.
- Restrict keyboard and rendered search results to the current query.

### Desktop session controller - spec-228

- Centralize local profile startup, remote connection preparation, and remembered-session storage.
- Preserve the profile when the desktop falls back to an in-memory workspace.

### Authentication form and session storage - spec-227

- Keep credential fields in the server form and discard their widget undo history.
- Report remembered-session read, save, and removal errors separately from connection status.

### Desktop session isolation - spec-226

- Reset workspace and account state through the same desktop transition.
- Clear search filters, editor history, cached resources and pending collaboration state before activating a new session.

### Transactional workspace transitions - spec-225

- Keep the editor and catalog on the current workspace when a local transition fails.
- Restore the previous server snapshot after a catalog failure and report any failed restoration.

### Desktop workspace restart recovery - spec-224

- Reopen the latest durable revision of the selected workspace when its catalog snapshot is stale.
- Preserve unreadable data and keep catalog selection separate from the identity in the workspace file.

### Durability acknowledgments - spec-223

- Report the confirmed workspace revision, storage failures, and flush timeouts.
- Keep failed writes visible until a full snapshot succeeds, and propagate flush errors to callers.

### Ordered asynchronous persistence - spec-222

- Preserve write order under backpressure and drain accepted edits on shutdown.
- Route full snapshot writes through the same worker when background persistence is enabled.

### AI test readiness and response progress - spec-221

- Require a discovered model before sending a test question and show an empty-catalog message in Settings.
- Display preparation, model loading, and answer generation during tests. Allow cold models time to start with bounded transport deadlines.

### Shared local AI transport - spec-220

- Share OpenAI-compatible HTTP discovery and chat across Ollama, LM Studio, and llama.cpp. Preserve the preferred Ollama CLI and the native fallback for missing routes.
- Prefill LM Studio on port 1235 and Llama App on port 9931. Report Llama executables found on PATH in the connection status.
- Discover the initial Ollama model in the background and document where provider-native features add value.

### Peek, child drafts, and settings - spec-219

- Keep each document editor on one layer during Center peek and transitions from Side peek.
- Create child pages only after confirmation. Dismissing the draft leaves no page or Trash entry.
- Add catalog-level preset classification selectors and fix Home to Default. Place New tab and Add dictionary in shared blue action pills.
- Add AI provider and model selection for Ollama, LM Studio, and llama.cpp. Use a switch for the Ollama CLI preference.

### Sidebar interaction and autoscroll - spec-218

- Put the sidebar preset catalog beside the reusable layout editor and remove the legacy navigation switches from Settings.
- Open tab actions from the selected tab and edit its name and Material icon in a separate popup.
- Exclude trash from sidebar listings and share page actions between the row ellipsis and secondary click. Open new child pages in the centered editor.
- Enable middle-button autoscroll across desktop overflow areas and stop scrolling on a click, Escape, or focus loss.

### Sidebar presets and desktop navigation - spec-217

- Show animated sidebar tabs with Material icons and Alt+1 through Alt+9. Customize, rename, and remove personal tabs or add a copy of a published preset.
- Publish default or optional tab presets from Settings > Workspace > Sidebar using the same shortcut and section editor. Default presets seed new personal layouts.
- Align the window chrome, navigate with auxiliary mouse buttons, and fill the favorite star in amber.
- Dismiss the block picker on outside clicks, close breadcrumb menus after a short pointer-exit delay, and anchor sidebar add menus to their rows.

### Desktop control consistency and motion - spec-216

- Give shared menus more inset space, reveal submenus on hover, and align dropdown chevrons through the shared button.
- Fit the anchored icon picker to its active tab, keep clear controls on nonempty picker queries, and migrate form fields and selection menus.
- Align the workspace identity header, space the Import tabs and peek controls, and give version history separate scroll state for its list and preview.
- Animate the sidebar and side peek while keeping their contents at natural width.
- Expand the Portuguese and Esperanto desktop catalogs and match localized settings search terms.

### Desktop editor and shared surfaces - spec-215

- Align avatars and two-line identities, reuse inset inputs and action sizing, and distribute emoji and icon cells across their available width.
- Customize the order and destination of sidebar shortcuts, choose how pages open, link Settings panels, and limit visible section entries.
- Provide a sticky, clickable heading rail and keep database views within the document column.
- Group page actions into anchored submenus and save typography and width on each page.
- Remove fully selected text blocks during cross-block deletion while preserving partial endpoints.

### Workspace People and shared tabs - spec-214

- Show roster counts on People tabs, filter by name or email, and place Add members at the trailing edge.
- Invite multiple addresses with an optional note, choose their role, and use Resend or copy a registration token for manual delivery.
- Manage member roles and promote or remove guests with server-enforced permissions.
- Use shared pill tabs across People and Library, with consistent gaps and quieter secondary text.

### Desktop control sizing and hover navigation - spec-213

- Reveal padded page actions on header hover and align editor gutter buttons to the first rendered line.
- Open breadcrumb menus on hover and navigate when a page breadcrumb is clicked.
- Reuse shared buttons in database views and People settings. Give the workspace emoji chooser a padded frame and a full-width inset search field.

### Desktop navigation alignment - spec-212

- Center the page controls against the visible header divider.
- Bound breadcrumb menus, truncate long titles and open child menus on row hover.
- Keep Library rows inside the table pane and align page icons across the lower cover edge.

### Desktop page covers — spec-211

- Add full-width covers from a procedural gradient gallery, custom gradients, file and clipboard images, or HTTPS links.
- Change and download covers, and preview vertical repositioning before saving or canceling.

### Desktop navigation and Library — spec-210

- Center padded header controls and add breadcrumb menus with nested subpages and an initial five-page limit.
- Show expandable page trees, document icons and linked parent sources in Library.
- Share padded tab controls with optional icons across Library, settings and asset pickers.

### Workspace image icon — spec-209

- Choose an emoji or upload an image directly from the workspace icon. The uploaded asset is shared by General, the workspace menu and the page header.

### Page update email — spec-208

- Resend delivers an optional weekly summary of changes to pages a member created or follows. Workspace owners can disable these summaries without removing member preferences.

### Workspace imports — spec-207

- Import files through the file picker or by dropping them into Settings. Exported folders and ZIPs retain page nesting.
- Markdown, text, CSV, HTML, PDF with selectable text, Word and EPUB are converted on the desktop. The server appends the converted batch and the Import screen reports completed batches.

### Workspace settings — spec-206

- General adds a workspace icon picker, searchable landing page, digest policy, registration domains, content export, directory preferences and a copyable workspace ID.
- Sidebar settings control existing navigation shortcuts. People lists guests, members and workspace groups.
- Local workspace removal requires its exact name and keeps at least one workspace on the device.

### Profile photo and email setup — spec-205

- Activate the profile avatar to choose a photo. Its context menu removes an existing photo.
- Notifications explains the server sign-in and Resend configuration requirements and shows the delivery test when the provider is configured.

### Test notification email — spec-204

- Verify email delivery from desktop and browser settings using the signed-in
  account address and the existing Resend worker.
- Added an optional Compose override that mounts the Resend key as a secret.

### Selection toolbar submenu placement — spec-203

- Anchor submenus immediately above or below the toolbar using their
  measured content height. Scroll the panel when vertical space is limited.

### Selection toolbar and page header — specs 201–202

- Prefer the right side of the document for selection toolbars. Use the
  space below the selection when the right gutter is too narrow. Keep
  expanded toolbar menus aligned with the toolbar on narrow layouts.
- Align the breadcrumbs and page actions to the same optical centerline.
  Increase spacing between actions and give the Share icon and label a
  shared click and hover target.

### Character selection across blocks — spec-200

- Keep both caret positions when dragging through multiple blocks. Copy,
  cut, delete and formatting respect the selected character ranges.
- Highlight the laid-out text in whole-block selections without drawing
  an outline around each block.

### Desktop editing and window layout — specs 193–199

- Show spelling marks across the document and manage local dictionaries
  under Features.
- Drag through contiguous blocks and keep the block toolbar within the
  document viewport.
- Size breadcrumbs to their labels, draw Material chevrons, pin the window
  controls to the upper-right corner and widen the native resize targets.

### Dictionary import dialog — spec-192

- Added a language name, language code and independent Hunspell file
  selectors for new dictionaries. Validate the affix and word-list pair
  before saving it, and preserve existing dictionary selections.

### Weekly workspace digest — spec-191

- Added an independent email opt-in on desktop and web. The server sends a
  weekly count of readable pages updated by others and can retry through
  Resend after a restart.

### Browser push — spec-190

- Added optional VAPID-backed mention and reply alerts for the browser
  client. A service worker can show alerts while the workspace is closed.

### Mobile browser preferences — spec-189

- Added responsive page navigation and per-device browser preferences for
  compact editor spacing, navigation and writing direction.

### Database calendar — spec-188

- Added a month calendar for inline database due dates and a device preference
  for starting weeks on Sunday or Monday.

### Localization — spec-187

- Added full, short, numeric and relative date formats and explicit IANA
  time zones alongside automatic device time.

### Multilingual spellcheck — spec-186

- Added local Spellbook dictionaries with a multi-select Preferences menu.
  Import UTF-8 Hunspell `.aff` files with their matching `.dic` files.
- The desktop marks unrecognized words in editable prose and offers
  replacements. A word accepted by any selected dictionary is accepted.

### Personal settings — specs 184–185

- Centered controls against their complete setting descriptions, including
  wrapped lines, and added spacing between the profile avatar and form.

- Account settings show the active identity, preferred name, user ID and
  signed-in sessions. Members can revoke other sessions and confirm permanent
  account deletion with their email address. The server preserves its owner.
- Account profiles support a photo cropped from a local image, with an
  initial shown until a photo is chosen.
- Preferences use dropdown menus for theme, language, formatting, time zone
  and the default page. Device choices are persisted separately from shared
  workspace data. Desktop controls include comment entry behavior and tab
  visibility while editing. Startup and new tabs can use separate destinations,
  and local history can be cleared by disabling last-page recovery.
- Notification settings control desktop attention and in-app comment banners,
  with a test action for the banner. Authenticated servers can deliver
  opt-in mention and reply emails through an optional Resend integration.

### Comments - spec-183 anchor rebasing, block undo and async local persistence

- Added `TextEdit` plus comment-anchor rebasing: insertions/deletions before,
  inside and at the edges of a range move the highlight with its text.
- The client rebases anchors on local edits, undo/redo and remote CRDT
  projection; the server rebases on page, block and CRDT updates.
- A focused block edit now records a one-block undo patch instead of cloning
  the page; title/structural commands keep page/workspace snapshots.
- The local desktop transport writes through a bounded background store
  worker; queue overflow falls back to the synchronous path, and shutdown/tests
  can flush queued writes.
- Added `ion_of_notes_async_persistence_failures_total` to `/metrics`.

### Comments - spec-182 persistence, frame cost and shared surfaces

- Added `CommentStateInput` and `PATCH /api/v2/comments/{id}/state` for
  resolve, read, mute, reaction and edit; the actor is resolved by the server.
- Comment creates, updates, deletes and attachment uploads now run on the
  remote worker with optimistic rows, rollback and a pending attachment state.
- `PageDiff::comments_changed` makes the workspace diff observe the v2 comment
  collection without racing the comment API.
- Comment identity no longer uses `"Local user"` as a display name or reaction
  owner; the authenticated member id is used.
- Attachment-only comments are accepted by both page and inline composers.
- One cached `PageCommentProjection` now feeds threads, counters, marks and
  page rows; grouping and reply ordering use indexes instead of repeated
  linear scans.
- Comment highlights use an interval sweep with a no-marks fast path; excerpts
  no longer copy the whole block twice.
- Nested blocks receive their real tree order in comment projection.
- Sidebar rows and emoji/icon picker filters are cached by revision/query.
- Local mode skips CRDT work when there is no remote target, and command
  application moves text commands instead of cloning them.
- Added shared `surface_frame`, `panel_header`, `avatar`, `picker_cell`,
  `primary_button` and `secondary_button`; removed the duplicate sidebar
  `section_label` and the reaction-chip wrapper.
- Added semantic `COMMENT_*` and `DISCUSSION_*` layout tokens.

### Security - spec-115 resource-scoped authorization

- Added `server::authorization`: every nested resource (block, comment,
  database, data source, view) resolves its owning page and applies the same
  share checks as a direct page route; workspace-level resources are
  owner-only.
- `GET /api/v2/workspace` and v1 `/api/workspace` now return a principal-aware
  projection; pages, search and sync are filtered per connection.
- CRDT REST and WebSocket sync/update and the real-time backlog/messages are
  page-scoped.
- Webhook administration, export and file-upload listing are owner-only;
  webhook list responses no longer serialize `verification_token`.
- Extended the v1 adapter to the same filters and owner checks.

### Security - spec-116 operational hardening

- Trust `X-Forwarded-For` / `X-Real-IP` only from loopback or
  `ION_OF_NOTES_TRUSTED_PROXIES`; use the socket peer otherwise.
- Refuse an unauthenticated non-loopback bind unless
  `ION_OF_NOTES_ALLOW_INSECURE_SERVER=1`; the development owner password is
  debug-only.
- Bound and purge the rate-limit maps, charge the login workspace budget once,
  and use a local contingency when the shared limiter store fails.
- Pin validated webhook DNS addresses with a custom ureq resolver (DNS
  rebinding) and honor an explicit URL port.
- Preserve a corrupt JSON workspace instead of overwriting it; replace files
  through a sibling backup; rewrite an existing Unix session file with `0600`.
- Generic 500 bodies with internal `tracing`; constant dummy Argon2id hash.
- Cap the sync log and webhook delivery history; log webhook persistence
  failures; skip unchanged SQLite position rewrites.
- Fix the O(N²) search index and multibyte excerpt offset; stop marking the
  search cache dirty while rendering; cheap block fingerprints, `HashSet`
  selection, and no per-frame clone for a merely focused field.
- Added `ConnectionKind` instead of string-prefix identity.

### Performance - spec-117 webhook outbox isolation

- Webhook events are queued in the persisted outbox for every event type; no
  network I/O runs on the write path.
- `flush_webhooks` only creates delivery records; the worker prepares jobs,
  sends outside the workspace mutex, and applies results in a second locked
  step.
- `/retry` schedules retries for the next worker tick instead of sending under
  the lock.
- The sender is shared behind an `Arc` and its private-target switch is atomic.

### Performance - spec-118 query-window pagination

- View queries filter and sort row indices and materialize only the requested
  window; board/calendar groups reuse the same index set.
- Data-source queries clone only the requested slice.
- Added `PageWindow`/`page_window`; `paginate` is now a thin wrapper.

### Performance - spec-119 block height index

- Added a per-page Fenwick height index with an ordered-list count tree.
- A normal frame finds the visible window in O(log n) and renders only that
  window plus overscan; selection/drag/focus keep the full-block path.
- Measured block heights update one tree entry; the old per-block hash map is
  gone.

### Security - spec-120 HTTP auth seam and parser hardening

- Added `server::authentication` (`AuthError`, bearer and local/session
  resolution); v1, v2 and the snapshot path share it.
- The loopback parser bounds the head/header count, accepts origin-form paths
  only, rejects ambiguous or truncated `Content-Length`, and returns `400` for
  malformed requests instead of `/health`.

### Changed - spec-121 single serving path

- `serve_on` now hands its listener to the Axum router, so loopback and
  `--serve` share one HTTP implementation.
- `parse_http_request`, `format_http_response` and `serve_once` remain as a
  low-level parser and test helper.

### Fixed - spec-122 offline awareness queue

- The remote client keeps the latest awareness in a one-entry slot when the
  WebSocket is disconnected or its command channel is full.
- Reconnects flush the pending cursor; a stale clear cannot delete a newer one.

### Fixed - spec-123 galley-based remote caret

- Remote carets and selections use the block's laid-out `Galley`, so wrapped
  rows get correct vertical positions and multi-line selections paint one
  rectangle per row.
- Removed the per-character cursor width cache.

### Added - spec-124 workspace and sync observability

- `/metrics` now exposes pages, blocks, members, workspace version, sync
  sequence and request-log size; the webhook worker traces its job count.

### Added - spec-125 workspace invariant fuzz

- A deterministic 400-step mixed-mutation test checks page uniqueness, page
  lookup, child filtering, block ownership, breadcrumbs, search and block
  counts after every step.

### Added - spec-126 lock-contention harness

- `tests/load.rs` (opt-in with `ION_OF_NOTES_LOAD=1`) runs eight threads of
  mixed reads/writes against a 1,000-page workspace and prints p50/p95/max.

### Security - spec-127 Windows session-file DACL

- Added a Windows-only `windows-sys` adapter that creates the remote-session
  file, applies an owner-only DACL, and only then writes the token.
- Recorded the dependency decision in ADR-015.

### Added - spec-128 PowerShell-free docs gate

- `tests/docs.rs` checks relative links, table pipe counts and Mermaid fences
  in every Markdown file during the normal cargo test passes.
- `scripts/bash/quality.sh` runs fmt, clippy, core tests, desktop tests and the full
  default pass without PowerShell.

### Fixed - spec-129 SQLite concurrent instances

- Set `busy_timeout` before the first write pragma and retry the idempotent
  schema batch while another instance holds the startup lock.
- The rate-limit read-modify-write uses an `IMMEDIATE` transaction so the busy
  handler waits for the write lock.
- Added a four-connection rate-limit test asserting exactly 100 allowed and 100
  denied checks for a limit of 100.

### Added - spec-130 tagged release artifacts

- A `v*` tag workflow builds and packages the Linux headless server and the
  Windows desktop/server binaries, then publishes them with `gh release`.

### Added - spec-131 inline comment block anchors

- `CommentDto`/`CommentInput` accept an optional
  `anchor { block_id, start, end }`.
- The server validates block existence, page ownership, parent consistency and
  the character range on create and update.

### Changed - spec-132 asynchronous remote CRUD

- Page create/delete, invite batches, permission updates and version restores
  now run on the background remote worker in remote mode.
- The UI applies results on the egui thread, keeps tab/history behavior and
  falls back to the synchronous path if the worker queue is unavailable.

### Performance - spec-133 per-block SQLite persistence

- Added `workspace_blocks(id, page_id, parent_id, position, json)` and a
  matching index; page rows no longer duplicate block JSON.
- Single-block PATCH/DELETE writes one block row via
  `SnapshotStore::persist_block`; page and children writes replace the page's
  rows.
- Opening an older database migrates page JSON blocks into rows.
- Loading rebuilds nested trees with cycle protection.

### Added - spec-134 CRDT structure/properties/rows

- The page Yrs document now carries `structure`, `properties` and `rows` maps.
- Structure entries drive block parent/order/deletion; properties and row
  registers project into the workspace with per-key last-writer-wins.
- Text projection runs after the structural rebuild; REST writes reseed the
  document on the next sync.

### Added - spec-135 desktop CRDT operations

- The desktop `CrdtSession` seeds and projects the object maps and tracks
  locally created blocks.
- `plan_page_changes` builds one Yrs update for block structure/properties/row
  cells; remote commits try it before a REST save and fall back for title/page
  metadata/schema changes.
- A split block remains visible when its first text update is projected.

### Added - spec-136 inline comment threads

- The page panel groups anchored v2 comments by discussion and renders the
  quoted block range, author, timestamp and comment body.
- A block picker + composer creates a v2 comment anchored to the whole block;
  inline comments can be deleted through the v2 client.
- Strings are localized in en, pt-BR and eo.

### Added - spec-137 PostgreSQL and Redis

- Optional `postgres` feature: `PostgresStore` implements workspace,
  collaboration, snapshot and auth ports with the SQLite schema posture.
- Optional `redis` feature: `RedisRateLimitStore` keeps shared fixed-window
  budgets in Redis with an atomic Lua INCR/EXPIRE.
- `ION_OF_NOTES_POSTGRES_URL` and `ION_OF_NOTES_REDIS_URL` select them at
  startup; default builds remain JSON/SQLite-only. Recorded in ADR-016.
- `scripts/powershell/smoke-external.ps1` starts disposable PostgreSQL/Redis containers,
  runs both opt-in integration tests and removes the containers.

### Fixed - spec-138 resource moves and upload ownership

- View and database moves now require write access to the destination page
  before the parent changes.
- File uploads record the creator and optional page, enforce creator/page access
  on `send`/`complete`, validate the declared length and persist the body.

### Fixed - spec-139 collaboration durability and resync

- A corrupt collaboration document is an error, not a new seed; `with_paths`
  fails closed.
- The webhook outbox never sends non-durable records and never prunes a pending
  delivery; refused events stay queued.
- `SyncBatch` and the WebSocket `ready` message report `reset_required`, lagged
  receivers get `resync`, and delete events follow the share rules.
- The change log is a `VecDeque`.

### Fixed - spec-140 awareness, SSRF and WebSocket budget

- Awareness identity comes from the session, its page/block/index are validated
  and broadcast entries are filtered individually.
- SSRF classification normalizes IPv4-mapped IPv6 and blocks CGNAT, TEST-NET,
  benchmarking, 6to4 and IPv6 documentation ranges.
- WebSockets enforce 120 messages per 10 seconds per connection.

### Performance - spec-141 typing and overlay latency

- CRDT text edits send only the transaction update and avoid two `Vec<char>`
  allocations per keystroke.
- Local typing no longer applies and persists through the server on each key;
  remote saturation uses a bounded pending queue.
- Structural CRDT sync runs only on structural commands; typing bursts share one
  undo snapshot.
- The icon picker no longer renders the sidebar/page behind it.
- Snapshot cache relies on `workspace.version`; projections clone only
  authorized resources.

### Security - spec-149 release checksums

- A final workflow job downloads both platform archives and publishes `SHA256SUMS`; `sha256sum -c` verifies a download.

### Security - spec-148 single-use WebSocket tickets

- `POST /api/v2/realtime/ticket` exchanges a session for a 30 s, single-use ticket; the socket accepts a Bearer header or `?ticket=`.
- `?token=` on the WebSocket URL is rejected, and tests use the header.

### Added - spec-152 account lifecycle

- `POST /api/v2/auth/register` claims an invited email, creates the Argon2id account and returns a session.
- `POST /api/v2/auth/password` changes the caller's password, revokes every session and returns a fresh token; `POST /api/v2/auth/reset` lets the owner reset a member.
- Desktop Settings → Server and the browser UI expose registration, change and reset.

### Performance - spec-156 emoji picker warm-up

- The font rasterization stack (`epaint`, `vello_cpu`, `vello_common`, `skrifa`, `read-fonts`, `font-types`) is optimized in dev/test; first-open debug time dropped from ~21.7 s to ~3.1 s for 120 frames.
- The emoji catalog is warmed in 48-glyph batches while open and 64 at idle, resumable across opens; the picker renders over the normal sidebar/page again.

### Added - spec-157 block selection toolbar

- `Ctrl+A` is two-stage in the editor: the first press selects the focused block's text, the second selects every block on the page and releases text focus.
- Selected rows get the blue fill/outline, and a floating toolbar offers whole-block or selected-text `B`/`I`/`U`/strikethrough/code, copy, comment, duplicate/delete and the block-type menu.
- The type menu turns the selection into Text, Heading 1-4, Bulleted/Numbered/To-do/Toggle list, Code, Quote, Callout or Divider; unsupported reference entries are deliberately absent instead of rendering as dead rows.
- Annotated spans render through a `TextEdit::layouter`, so formatting is visible while the editor stays plain-text editable; stale spans fall back to plain text.
- `ION_OF_NOTES_SHOW=selection` and `selection-text` preview the block and text toolbar states.

### Fixed - spec-181 inline comment focus and picker container parity

- Block comment counters now sit outside the text column, with icon and number separated.
- Emoji, Icons and Upload tabs share the same filter position, grid height and dialog height; upload uses the shared filter field.
- Block reaction chips use the same ink-centered, counted, accent-aware widget as comments.
- The mention menu stays open while its search field is focused.
- The comment composer no longer shows a cancel button.
- Hovering a highlighted range marks it; clicking it opens only that range's thread. Comment-window hover no longer highlights text.

### Fixed - spec-180 picker components, implicit add-block and reaction polish

- The page-icon tabs are separate components: shared emoji picker, Material icon grid and upload tab.
- Comment and block reaction pickers both reuse the full emoji picker with filter, categories and footer.
- The "Click to add a block" row is gone; clicking the empty space after the content appends a block.
- Reaction emojis are ink-centered like page icons, with an 8 px gap before the count.
- RFC-3339 comment timestamps are shown in the machine's local timezone.
- The composer send control stays inside the separator edge.

### Fixed - spec-179 reaction chips, shared picker and comment layout polish

- Reactions aggregate by emoji into one chip with a 20 px emoji and count; the current user's reaction uses the accent fill.
- The reaction picker reuses the complete page-icon picker component: filter with clear, categorized grid and category footer.
- Comment avatars align with the author/action row; reaction chips and action buttons are vertically centered; the body is indented under the author.
- Composers use a single-line centered input and icon-only attach/mention/send controls with tooltips.
- Attach opens the system file dialog and page comments store/render the selected attachment.
- The Discussion side peek uses 24/16 px padding, subpage lists align with the text column, and the header group has an 8 px gap before the icon/title.

### Fixed - spec-178 shared emoji filter, aligned chrome and mention menu

- The page-icon picker and comment reaction menu now share one `filter_field`/`emoji_grid` component.
- Block comment counters sit after the text column, aligned with the block.
- Comment row hover highlights its marked text; clicking marked text opens that block's thread.
- Avatars and comment inputs are vertically centered; the Discussion side peek has content padding and the correct background.
- Comment composers offer attach, mention and send icons; the mention popover searches members/pages and inserts person, page or date mentions.
- Comment row actions are Material icon buttons with larger targets; send is a filled accent circle.

### Fixed - spec-177 toolbar reliability and Notion comment polish

- Text-selection toolbar actions now render before the outside-click decision and use the current toolbar rect, so style/color/comment clicks are not lost.
- Selection and caret anchor publish on mouse release.
- Each user keeps at most one reaction per comment; choosing another emoji replaces it and the same emoji removes it.
- Comment reactions use the shared searchable emoji grid.
- Comment composers have no outer border: frameless input, one separator below, avatar aligned with the input and icon-only actions on the right.
- Composer actions use a bounded right-to-left row so the side peek keeps its fixed 420 px width.

### Fixed - spec-176 per-block comment lists, hover markers and send icon

- Hovering a comment highlights its yellow text marker across every touched block.
- Comment send is now a circular up-arrow icon in the page field, side peek, block popup and floating toolbar panel.
- The page-bottom comment listing and block picker were removed; comments open from each block's counter instead.
- A multi-block selection stays one comment/thread, with the quoted lines separated by line breaks.

### Fixed - spec-175 local v2 authentication for comments and blocks

- Local desktop v2 requests no longer fail with `v2 request requires a bearer token`; the client omits the header when it has no session.
- The v2 pipeline uses the same `authenticate_local_or_session` seam as v1: `NoAuthStore` resolves the in-process owner, while session stores still require a bearer token.
- Block comments and counters now work in local desktop mode without a server login.

### Fixed - spec-174 inline comment send from the toolbar

- The floating toolbar re-publishes its exact block/character target before adding a comment, so Send creates the comment even after a page click cleared the stored selection.
- The comment panel now closes and clears its input only on success; failures keep it open with the status visible.
- The block popup composer shows the same inline-comment status.
- A regression test confirms inline anchors and counters survive a CRDT sync.

### Fixed - spec-173 replies in the side peek and comment spacing

- Comments store an optional `reply_to`; each comment has a Reply action and the side peek keeps its reply composer visible.
- Replies render indented under their root comment in time order.
- The page, side peek and block popup share one bordered composer card with 32 px avatars and 14 px text.
- Add icon/Add cover/Add comment highlight the whole label on hover.
- The floating toolbar no longer treats its own click as a dismissal before its hit rect exists.
- Showing the sidebar again uses the fixed sidebar width and clamps the invite card, so no negative width can panic.

### Fixed - spec-172 comment markers, Notion details and sidebar crash

- Commented characters now get a yellow background/underline marker in every touched block.
- The block thread header shows `Comments (N)` and rows include a small avatar.
- Add cover/Add comment use image/chat icons.
- Sidebar content pages use the filled Material document; blank pages use the outline.
- Hiding the sidebar no longer renders a zero-width panel, fixing the negative-space crash.

### Fixed - spec-171 character-anchored comments and block counters

- Comment anchors now store one character range per touched block; a comment spanning blocks appears in each block's thread and counts once on each block.
- Each block shows its comment counter at the right; clicking opens a floating thread list with the shared actions, reactions and composer.
- Header Add icon/Add cover/Add comment labels are clickable, not only their icons.
- Add comment opens the inline page-comment field below the title; the discussion side peek remains a separate action.

### Added - spec-170 page header, comments and sidebar icons

- Empty pages show Add icon / Add cover / Add comment; the large letter icon is gone and covers use the generic image assets.
- Comments support reactions, resolve, read/unread, edit, copy link, mute replies and delete from a shared action menu for page and block comments.
- Page comments open a Discussion side peek with the same rows and an `@` menu for people, pages and today.
- Sidebar pages use a filled document glyph when they have content and a blank glyph when empty; custom page icons still win.

### Added - spec-169 custom emoji upload and paste

- Added a generic workspace `ImageAsset` used by custom emoji and page icons (ready for covers/profile photos) with JSON/SQLite/PostgreSQL persistence.
- Custom emoji dialog: name, native image picker, clipboard paste, Cancel/Save and status.
- Upload tab: file picker, path/https source and clipboard paste; all sources are normalized to PNG.
- Security controls: 2 MB/2048 px caps, magic-byte decoding, SVG script/entity/external-reference rejection, `usvg` rasterization, https-only links with no redirects, 5 s timeout and private/loopback rejection.
- Added `asset:<id>` page-icon rendering through cached egui textures.

### Added - spec-168 emoji categories and localization

- The Emoji tab now has Recent, People, Animals & Nature, Food & Drink, Activity, Travel & Places, Objects, Symbols, Flags and Custom sections with sticky labels and a Material category bar.
- The active category follows scrolling and category tabs jump to their section.
- Emoji descriptions use CLDR annotations in Portuguese with English fallback; category names follow the UI locale. Icons stay English.
- Picked emoji update a capped, deduplicated Recent list.
- The Custom tile opens the Upload tab; the image-decoding/paste pipeline remains a separate decision in the backlog.

### Added - spec-167 Library context menu

- Right-clicking a Library row offers favorites, edit icon, rename, open in new tab/side peek, copy link, move to a page, move to trash and a last-editor footer.
- Rename uses a small dialog and commits a trimmed non-empty title.
- `Workspace::move_page` repairs subpage markers and refuses cycles.

### Added - spec-166 Library peek modes

- Clicking a Library row opens the page in a side peek pane; double-click still opens the full page.
- "Switch peek mode" offers side, center, full page and new tab. Side is the default and is restored when the peek closes.
- The peek reuses the main page renderer and exposes copy-link and favorite actions.

### Added - spec-165 subpage lists and trash

- Pages show child pages as a subpage list after the body; consecutive child-page markers form one run and a normal block starts a new run.
- Subpage rows open the child page, expose a delete control and end with an "Add a page" footer.
- Deleting a page or subpage row moves the page and its descendants to the trash; the Library Trash tab lists them and `RestorePage` restores the subtree.
- The sidebar "New page" row is gone; page creation stays in Library and the page actions menu.

### Changed - spec-164 Material Symbols icon package

- Added `egui_material_icons` 0.9 (outline) behind the `desktop` feature and registered its font after the UI faces.
- Replaced every hand-drawn chrome icon with a Material Symbols glyph: sidebar, tabs, breadcrumbs, page actions, block handles, selection toolbar, dialogs, settings rail and switcher.
- The page-icon picker now uses a curated, keyword-searchable Material catalog and stores `icon:<name>`; old `shape:<name>` values are migrated on load, and no legacy icon artwork remains.
- The to-do checkbox, switcher chat bubble and type-menu check mark also use the package.

### Fixed - spec-163 inline styles, empty-block Backspace and emoji variants

- Inline bold/italic/underline/strikethrough/code now apply only to selected characters; the block-selection toolbar no longer offers whole-block styles and `ToggleSelectedBlocksFormat` was removed. Heading/list hierarchy still changes the whole block through the type menu.
- Backspace on an empty block deletes it and moves the caret to the end of the previous block; the first block focuses the next block at its start, and a single-block page is unchanged.
- The icon/emoji filter field fills its container and centers the hint and text vertically.
- The emoji grid now appends curated woman/man ZWJ variants and the five skin tones for people and hand glyphs, searchable by name.

### Fixed - spec-162 stable floating-toolbar anchor

- The toolbar no longer uses its own previous rectangle as its anchor; it follows the caret/selection rect stored as `block_text_anchor`.
- After a toolbar click the editor may lose focus, but the toolbar stays in place and accepts further clicks without reselecting the text.
- The `block_toolbar_anchor` temp state was removed.

### Fixed - spec-161 sidebar invite card gap

- The bottom-up sidebar group now adds the gap before the invite card, so it no longer touches the workspace switcher.
- The invite labels are non-selectable; dragging over the card no longer selects its text and the whole card stays one click target.

### Changed - spec-160 centralized UI layout values

- Added named tokens for picker dialogs/cells, glyph sizes/insets, avatars, template wells, dialog sizes, selection-toolbar panels, library columns and inline-database cells.
- Replaced the remaining cited literals (`FontId::proportional(20.0)`, `rect.shrink(7.0)`, `Vec2::splat(28.0)`, `Vec2::new(34.0, 30.0)`) and the surrounding layout numbers in those modules.
- Icon artwork path coordinates remain in `icons.rs` as documented.

### Fixed - spec-159 optical icon centering

- Text glyphs, symbols and emoji are centered by their tight ink bounds (`Galley::mesh_bounds`) instead of the font box; the magic 14% optical lift is gone.
- The shared helper now drives the large page icon, sidebar/breadcrumb/tab page icons, emoji cells, tab close, unread badge, avatars, template icons, numbered markers and the settings close control.
- The icon picker grid uses the same centered single-glyph path where applicable.
- The invite card is content-sized (frame + two-line block) and centers the person icon against both lines; the fixed invite height token is removed and the bottom reserve adjusted.

### Added - spec-158 rich inline toolbar, comments and reactions

- Formatting no longer disappears: CRDT projection only resets rich text when the plain text actually changes, so bold/italic/underline/strikethrough/code/color/link/equation survive while the text is unchanged.
- The toolbar now applies text color, `B`/`I`/`U`/strikethrough/code, clear formatting, links with a recent-page picker, equation marks and the three-dot menu. The documented `Ctrl+B/I/U`, `Ctrl+Shift+S/X/E/H/M`, `Ctrl+Alt+\\`, `Ctrl+E` and `Ctrl+K` shortcuts run the same actions.
- The comment composer opens beside the selection with a text field, `@member` mention list and a file path that is uploaded through the v2 API and attached to the comment.
- Reactions reuse the page-icon emoji catalog in a shared grid, render as chips below the block and can be toggled off.
- `Ctrl+A` twice followed by `Backspace`/`Delete` removes every selected block.
- Structural toolbar commands force an undo snapshot inside the typing debounce window, so `Ctrl+Z` restores deleted, duplicated and restyled selections.
- Selection previews: `selection-text-color`, `selection-text-link`, `selection-comment`, `selection-react`, `selection-more`.

### Security - spec-155 third-review hardening

- Registration requires a single-use invite token (hashed, 7-day expiry); the owner issues it per member.
- The production Compose stack trusts only Caddy's fixed address; remote clients require HTTPS/WSS outside loopback.
- Uploads have per-file/quota/pending limits, expired-file GC and byte-exact binary bodies.
- Poisoned mutexes are logged and counted; WebSocket upgrade limits, workspace-bound tickets, idle timeout and blocking-work offload are in place.
- The browser UI debounces/aborts search, updates saved block text, follows cursors and renders nested blocks.

### Documentation - spec-154 DeepWiki review

- Added `docs/research/wiki-findings.md` with the wiki page map, adopted findings, stale-claim reconciliation and open limitations.
- Enriched the architecture ports/adapters table, composition root, refactoring status, performance tracing spans and glossary.
- Corrected the normalized-SQLite, read-snapshot, WebSocket-ticket and account/browser claims.

### Added - spec-153 browser UI

- The Axum adapter serves `/app`, `/app.js` and `/app.css` with a strict CSP and no external origin.
- The page supports login/register, page list/create/open, block editing, search and password forms against `/api/v2`.

### Performance - spec-151 publish read snapshots on write

- HTTP servers publish an Arc-backed workspace/collaboration snapshot after writes, so readers take only an Arc; CRDT publication is throttled to 250 ms.
- In-process desktop servers do not publish; reads keep the clone-on-miss fallback for consistency.

### Performance - spec-150 v2 reads from an immutable snapshot

- `WorkspaceSnapshot` caches workspace + collaboration by version; v2 workspace/pages/search/page reads project and serialize after releasing the workspace lock.
- `CollabState::version` bumps on every recorded change so the cache is invalidated by writes.

### Security - spec-149 release checksums

- The sidebar flattens the expanded tree and paints only rows intersecting the clip rect, allocating the rest for the scroll range.

### Performance - spec-146 patch-based undo

- Typing frames record a page patch instead of cloning the workspace; undo/redo move the entry between stacks.
- Pointer, overlay and keyboard-command frames still take a full snapshot; the block index refreshes after either direction.

### Performance - spec-145 bounded session cache

- Resolved bearer sessions are cached for 30 s (1024 entries, FIFO) and removed on logout, so a request no longer hits the auth store every time.

### Performance - spec-144 block-to-page index

- `WorkspaceIndex` maps block ids to pages; `block`, `block_mut` and `page_id_for_block` use it with a verified fallback.
- The map refreshes on page changes, structural UI commands, server block appends and CRDT projection.

### Performance - spec-143 read view outside the workspace lock

- Authorization and projection rules are shared by ReadView and WorkspaceServer through one macro.
- The v1 snapshot reader clones the workspace and collaboration state, releases the mutex, then authorizes, projects and serializes.

### Fixed - spec-142 actor identity and session errors

- Writes, versions, comments and blocks are attributed to the authenticated
  member.
- Session-store failures answer 503 `service_unavailable` instead of 401.
- Hex encoding no longer allocates per byte.

### Performance - spec-101..spec-110

- Skip the per-frame workspace clone and diff on idle and popup-only frames
  (`frame_may_mutate`, optional undo snapshot, gated `commit_edits`).
- Normalize the emoji query once and scan lowercase catalog metadata; reuse the
  cached indices for random selection.
- Index remote cursors by block once per page instead of filtering per block,
  and share the awareness vector through an `Arc`.
- Build the search body text once per page and reuse it for the excerpt.
- Trace `ui.view_state`, `ui.apply_commands`, `ui.commit_edits`,
  `ui.render_sidebar` and `ui.render_content` with `tracing` spans.
- Share the expanded-page set through an `Arc` instead of cloning it per frame.
- Bound the remote awareness channel and drop newest updates when full.
- Run remote search, saves, replaces and CRDT calls on a bounded background
  worker; coalesce search and commits and fall back to a synchronous CRDT call
  when the queue is full.
- Cache per-page search documents and re-index only dirty pages.
- Cache measured block heights and skip unchanged offscreen blocks; cull
  offscreen table rows and group board columns once.
- Serve the expensive v1 workspace/page reads from an immutable snapshot outside
  the server mutex, invalidated after writes and WebSocket CRDT updates.
- Cache remote cursor text widths and estimate uncached block heights so the
  first frame skips far-below blocks.
- Store SQLite pages in a normalized `workspace_pages` table so one-page writes
  update one row plus metadata/collaboration state.

### Changed - spec-100 domain events

- Added `DomainEvent` and `WorkspaceServer::notify`; page, comment, view and
  file-upload use cases now emit one domain event instead of spelling out the
  webhook type, entity and payload at every site.

### Changed - spec-099 DTO/domain separation

- Moved the block and comment v2 DTOs and their conversions into `model/dto/`;
  `model.rs` keeps the historical public names stable.

### Changed - spec-098 sidebar commands

- Grouped the twelve sidebar variants into `SidebarCmd` behind
  `Command::Sidebar`; command-family dispatch and behavior are unchanged.

### Added - spec-097 performance harness

- Added `tests/perf.rs`, an opt-in (`ION_OF_NOTES_PERF=1`) harness that measures
  serialize, deserialize, search, page lookup and CRDT sync at 1k/10k/50k
  blocks and records the baseline in `docs/testing.md`.

### Changed - spec-096 narrow settings views

- The AI, Server, Preferences, General and People settings pages now receive
  only the `AiView`, `ServerView`, `SettingsView` and `SharingView` slices they
  read instead of the whole `ViewState`.

### Changed - spec-095 settings state and view

- Grouped the settings dialog and preference fields into `SettingsState` and
  `SettingsView`; references use `self.settings.*` and `view.settings.*`.

### Changed - spec-094 AI and server state

- Grouped the AI assistant and server-login fields into `AiState`/`ServerState`
  with `AiView`/`ServerView`; references use `self.ai.*`, `self.server.*`,
  `view.ai.*` and `view.server.*`.

### Changed - spec-093 collaboration state

- Grouped the CRDT, realtime and awareness fields into `CollaborationState`;
  references use `self.collaboration.*`.

### Changed - spec-092 sharing state and view

- Grouped the sharing/invite fields into `SharingState` and `SharingView`;
  references use `self.sharing.*` / `view.sharing.*`.

### Changed - spec-091 server service modules

- Moved auth and webhook logic from `server/handlers/` to `server/services/`.
  The methods remain inherent on `WorkspaceServer`; the module is the seam for
  a later owned-service extraction.

### Changed - spec-090 complete typed handlers

- Converted `crdt`, `lists` and `shared` to `HandlerResult` with `ok`/`fail`
  and the `body()` extractor. Every v2 resource adapter now uses typed errors.

### Changed - spec-089 typed handlers for remaining families

- Converted users/files, blocks, databases, views, webhooks and auth to
  `HandlerResult` with `fail`/`ok` helpers; the dispatcher attaches the request
  ID once. `crdt`, `lists` and `shared` remain on the legacy path.

### Changed - spec-088 search state and view

- Grouped the nine search fields into `SearchState` on `IonOfNotesApp` and
  `SearchView` in `ViewState`; references use `self.search.*` / `view.search.*`.
- The search cache and selected index stay in the runtime state; the view only
  carries immutable presentation data.

### Changed - spec-087 typed handler errors and comments

- Added `server/error.rs` with `HandlerError`, `HandlerResult<T>`, `body<T>()`
  and `handler_error`.
- Extracted comments into `server/usecases/comments.rs` (list/create/update/
  delete, attachment validation, parent/display-name resolution, webhooks).
- Added the typed `server/handlers/comments.rs` adapter; users and file uploads
  now live in `handlers/user_file.rs`.
- The remaining handlers still use the legacy `v2_error` path and are tracked
  in the refactoring roadmap. Suite: 312 tests.

### Changed - spec-082..086 refactoring round II

- Extracted the v2 version/auth/limits/capability/authorization stages into
  `server/routes/pipeline.rs`; the dispatcher is now a short `?` sequence.
- Split the transport seam into `RequestTransport` and `CollabTransport`, with
  `WorkspaceApi` as the composite; request-only clients no longer need collab
  methods.
- Split `client.rs` into resource modules (`pages`, `sharing`, `blocks`,
  `databases`, `views`, `comments`, `webhooks`, `collab`).
- Split `server/web.rs` into router/state, HTTP, operations and WebSocket
  modules; split `remote.rs` into session, HTTP, realtime and CRDT modules.
- Updated the refactoring roadmap with implemented and deferred work. Suite:
  312 tests.

### Changed - spec-078..081 general refactoring

- Added a central v2 route-policy table for capability, block-limit kind,
  owner-only and page-scoped checks; the pipeline and contract tests read it.
- Moved the shared CRDT block walk, text collection and projection into
  `src/crdt_text.rs`; added `walk_blocks` / `walk_blocks_mut` to the model.
- Decomposed `render_sidebar` into a shell plus customize, default and bottom
  functions.
- Documented the implemented refactors and the deferred server/client/UI work
  in `docs/engineering/refactoring-roadmap.md`.

### Changed - spec-073..077 review hardening

- Added the authentication boundary: `AuthStore::requires_auth`, v1 token
  enforcement, no production `owner-token`, token attachment for remote v1
  calls, per-client/per-account login limits, request-log cap, session
  connection cleanup, private session-file creation, request timeouts and a
  fail-closed owner password.
- Added atomic workspace/collaboration persistence through a `SnapshotStore`
  port, a single SQLite transaction and durable-state reload after failure.
- Hardened webhook egress with a private-host URL policy and a delivery-time
  DNS resolution guard.
- Added principal-aware authorization: role capabilities, direct/general page
  share resolution, owner-only management routes and v1/v2 page checks.
- Documented the response in `docs/security/security-hardening.md`,
  `docs/security/authorization.md`, `docs/security/persistence-integrity.md`,
  `docs/engineering/performance-roadmap.md` and `docs/review-response.md`; updated AGENTS,
  README and the docs index. Suite: 305 tests.

### Changed - spec-072 centralized UI metrics

- Added `src/ui/constants.rs`: a constants-only layout module with a base
  even spacing scale, semantic shell/sidebar/settings/content/block/menu
  tokens, radii, font sizes and hairline strokes.
- The main sidebar and settings rail now share `SIDEBAR_CONTENT_PADDING`,
  `ROW_HEIGHT`, `ROW_RADIUS`, `ICON_SIZE` and `SECTION_GAP`; the duplicate
  settings spacing constants were removed.
- Replaced structural literals in the shell, sidebar, settings, breadcrumb,
  content page, blocks, menus, shared widgets, switcher and settings pages.
- Layout values use even numbers; `FONT_SMALL = 13.0` and
  `STROKE_HAIRLINE = 1.0` are the documented non-even tokens.
- Added a policy test that keeps the constants module declaration-only and
  even, plus a test proving both sidebars use the shared content padding.

### Changed - spec-068..071 bug-bashing III

- Reverted the breadcrumb row to the content-pane padding and vertically
  centered the crumbs with the Share/favorite/ellipsis controls.
- Removed the server-side `"P"` icon default so Untitled/aaaa pages use their
  title letter; added a create-page assertion.
- Increased the emoji optical lift, shared one centered-glyph helper between
  page icons and picker cells, and removed per-cell tooltips from the
  virtualized picker.
- Settings and search/new-tab dialogs now shrink to the viewport; the settings
  rail scrolls with a full-height background; content spans to the right border
  with internal padding; the close control is in a foreground layer.
- Sidebar layout now has tabs (each owning sections/shortcuts), a tab strip,
  add/remove tab actions, always-visible settings/remove row actions, and
  persisted tab/section state.
- Workspace, four-point and app-menu popovers are anchored to their controls;
  the inbox starts at the sidebar edge and fills the height below the tab bar.
- Added sidebar-tab and legacy-P migration tests; suite: 286 tests.
- Follow-up corrections: the breadcrumb strip is compact again with vertically
  centered content, the four-point menu aligns with its button, the inbox fills
  the height below the tab bar, the settings search is fixed above the rail
  scroll, and the settings content spans to the right border with internal
  padding. The settings rail now spans its full container width with internal
  padding, its scrollbar sits on the border, and the scroll fade is disabled.

### Changed - sidebar customization and settings cleanup

- Removed the Settings → Sidebar page; customize-sidebar mode owns those
  controls while the layout stays in `WorkspaceSettings.sidebar_layout`.
- Settings rail and content scrollbars now appear only when their content
  overflows instead of being permanently visible.
- Custom sidebar shortcuts accept navigation targets (`nav:inbox`,
  `nav:library`, `nav:settings`) as well as pages, so Inbox/Home shortcuts can
  live in a custom section; the Add shortcut menu now adds them.
- Customize-sidebar drag and drop records row rects and reorders sections and
  shortcuts against the nearest target on release, including moves between
  sections and within one section.
- Page-level select-all highlights the full multi-line block rect.
- Removed the plus control that overlapped the Home row in customize mode.
- Moved section/shortcut reordering into `SidebarLayout` and added a model test;
  suite: 287 tests.

### Changed - spec-067 runtime smoke tests

- Added `tests/smoke.rs`: a real Axum listener on an ephemeral port checks
  `/health`, `/ready`, `/metrics` and an authenticated v2 workspace request
  with a request ID.
- Added `scripts/powershell/smoke-server.ps1`: builds/runs the headless server binary with
  a temporary SQLite database, checks the operational endpoints, creates and
  reads a page, and always stops the process.
- Added `scripts/powershell/smoke-docker.ps1`: opt-in Compose build/start, health/v2/page
  checks and persistence across `--force-recreate` using an isolated smoke
  volume.
- Added the AGENTS rule requiring a smoke test when a feature touches startup,
  a real listener, deployment or cross-process persistence.
- Documented the commands in README, `docs/testing.md`, `scripts/README.md` and
  AGENTS. Suite: 284 tests.

### Tests - 036-046 gap hardening

- Added a production webhook sender test proving a 302 is returned without
  following the redirect.
- Added a CRDT test for a block created by the new Enter split, so its text
  still syncs and projects.
- Added a desktop-catalog composition test for the new workspace feature.
- Suite: 283 tests.

### Tests - stability hardening

- Added pure block drop/split index tests (first, last, gap, empty page, self
  drop) and used the helpers in the command handler.
- Added a page creator default test and a hidden-sidebar-section test.
- Suite: 274 tests.

### Changed - spec-066 search and new-tab filters

- Added working filters to Ctrl+K and the new-tab window: Title only, Created
  by, In (page and descendants), Has comments via + Filter, and a show/hide
  filters control with a filter glyph and tooltip.
- Added an additive `Page.created_by` field (default `Workspace Owner`) and
  load the member directory when search/new-tab opens.
- Removed the Ask AI strip, button and status from the switcher; the AI
  shortcut now opens Settings → AI assistant until the AI UI is redesigned.
- Added a filter-predicate regression test; suite: 272 tests.

### Changed - spec-065 page icon letter fallback

- Pages without an icon now render the uppercase first letter of their title
  in the header, sidebar, tabs, breadcrumbs and search results; explicit
  emoji/symbol/shape icons still win.
- The workspace breadcrumb uses the workspace icon instead of the letter
  fallback.
- Added a `page_icon_letter` regression test; suite: 271 tests.

### Changed - spec-064 block editor drop targets and Enter split

- Block drops now use the nearest gap (before/after) instead of a block id, so
  the first line, last line, spaces between blocks and an empty page all accept
  a drop.
- Enter in a focused block creates a new empty block after it and focuses it;
  Shift+Enter keeps the newline behavior.
- Empty editable blocks show the localized "Press / to insert blocks"
  placeholder (en, pt-BR, eo).
- Added the `empty-block` preview state.

### Changed - spec-063 sidebar menus, breadcrumbs and gutter

- Anchored the workspace switcher and four-point menu to the bottom-left of the
  sidebar so they sit just above the account row.
- Aligned the breadcrumb row with the page content column instead of the
  content-pane edge.
- Centered the plus/six-dot gutter controls on the first text line, including
  heading sizes.
- Every app-menu section now shows its right chevron in idle and hovered
  states.

### Changed - spec-058 multi-workspace persistence

- Added a persisted `WorkspaceCatalog` (`workspaces.json`) with migration from
  the existing single `workspace.json`.
- The workspace switcher lists every workspace, marks the active one, and
  supports switch, create, rename and delete (the last workspace is protected).
- Create/rename uses a centered dialog with name and icon; switching resets
  tabs, history, search, CRDT, awareness and the pending edit queue.
- Catalog snapshots are saved after edits and switches; the desktop catalog is
  implemented end to end. Server `/api/workspaces` and remote multi-workspace
  switching are recorded as a follow-up.
- Added catalog model/store tests; suite: 270 tests.

### Changed - spec-062 customizable sidebar sections

- Added a persisted `SidebarLayout` with Favorites, Private and any number of
  custom sections (sidebar tabs) that own their shortcut sets.
- Customize mode rows now expose settings and exclude actions on hover, plus
  drag handles; sections can be reordered and shortcuts can move between
  sections.
- Rebuilt the Add shortcut menu with search, create actions, navigation rows
  and a page list, and the Add section menu with search and
  Pages/Chats/Meetings/Advanced choices.
- Row settings supports rename, hide/show and remove; hidden rows and sections
  stay in the layout and can be restored.
- The normal sidebar renders the customized sections and shortcuts.
- Added a sidebar-layout model test; suite: 267 tests.

### Changed - spec-059 app bar, app menu and sidebar animation

- Split the title bar into a sidebar-width container (app menu, toggle,
  notification badge, compose) and the outside region (back/forward, tabs,
  plus, window controls).
- Added the compose menu (new page/chat/meeting note/database) and an inbox
  badge based on the current page comments.
- Rebuilt the app menu as one surface with File/Edit/View/History/Window/Help
  sections and hover/click submenus, matching `reference/app-menu.png`.
- The sidebar now animates open and closed over 150 ms and the app-bar container
  follows the same value while keeping a compact width.
- Added an `app_bar_left_width` pure test and preview states; suite: 266 tests.

### Changed - spec-061 settings polish and formats

- Added explicit settings padding constants: the close control sits inside the
  top-right padding, the rail has symmetric top/bottom padding, and the content
  scroll area keeps a visible right margin before the dialog border.
- Added persisted `NumberFormat` and `TimeFormat` settings. The Preferences
  rows cycle Automatic/1.234,5/1,234.5 and 24-hour/12-hour, and a pure formatter
  applies them to Library dates, version history, offline pages, comments and
  numeric row counts.
- Read-only preferences remain plain values; no fake dropdown chevrons.
- Added number/time formatter tests; suite: 265 tests.

### Changed - spec-060 editor, picker and AI responsiveness

- Block drag now drops on pointer release anywhere in the editor and cancels
  when released outside a block; the ghost and insertion marker always clear.
- The page-icon picker virtualizes its emoji/icon grid and caches filtered
  indices per tab and query, so only visible rows are built each frame.
- Page icon glyphs are centered by their laid-out galley with a proportional
  optical lift; the default/book icon now draws the book shape at small sizes
  in the sidebar, tabs and breadcrumbs.
- Ollama detection now runs on a worker thread at startup and on Refresh, with
  a visible "Checking…" state; generation keeps the 20-second watchdog and the
  window stays responsive.
- Added a glyph-offset regression test; suite: 263 tests.

### Changed - spec-057 UI quality and interaction fidelity

- Fixed the sidebar's uneven right padding and the settings rail/content
  padding, aligned the settings search placeholder and moved the close control
  inside the dialog padding.
- Added the per-tab close "x", rebuilt the Share popover to the reference
  layout (invite row, avatars, bordered general access, footer actions) and
  centered the page icon glyph.
- Added a page-level selection model: Ctrl+A, Ctrl+C and cross-block drag
  highlighting; the six-dot handle now drags only, with a live block ghost and
  insertion line.
- Kept the typed `/` in the block, filtered the block-type menu by the text
  after it, anchored the menu below the caret and added Escape/Close menu.
- Replaced the icon picker catalogs with a searchable named emoji table and the
  bundled monochrome `ui/icons` shapes; removed the stray tab underline.
- Added in-place customize-sidebar mode with handle rows, Add shortcut/Add
  section menus and a Done control; the workspace switcher is now an anchored
  dropdown and help/four-point controls are outside its hover area.
- "Create new workspace" opens the purpose dialog instead of Settings; the
  Library view no longer favorites the last static page.
- Wired the sidebar visibility toggles and marked read-only settings rows as
  informational; the Ollama test now leaves "Waiting" with the real error or a
  20-second timeout.
- Added pure catalog-search tests and preview states for slash, selection,
  icon tabs, customize-sidebar, workspace-switcher and new-workspace. Suite:
  262 tests.

### Changed - spec-056 production Compose and TLS manifest

- Added `compose.prod.yml`: app + Caddy TLS, app reachable only on the internal
  network, Caddy publishing 80/443, certificate/config volumes and the same app
  hardening as the development stack.
- Added `deploy/Caddyfile` (public ACME TLS) and `deploy/Caddyfile.local`
  (`tls internal` for local HTTPS tests), plus `.env.prod.example`.
- Added an opt-in `backup` profile that performs a daily online SQLite
  `.backup` and prunes archives after `ION_OF_NOTES_BACKUP_RETENTION_DAYS`.
- Documented the production flow, local TLS test and nginx alternative.
- No Rust code or test-count change (261 tests).
- Updated README, architecture, deployment, requirements, glossary, spec index
  and changelog.

### Changed - spec-055 remote-mode UX

- Persisted the remote session (`base_url`, `email`, `token`) in
  `remote-session.json`; the password is never written.
- Login/connect and the initial workspace fetch now run on a background thread;
  the UI shows `Connecting...` and polls the result on later frames.
- `--server` restores a saved session on startup; `--server --token` also
  connects in the background. Disconnect and failed restores clear the file.
- Added session round-trip/clear tests; the suite is 261 tests.
- Updated README, architecture, deployment, testing, requirements, glossary,
  spec index and changelog.

### Changed - spec-054 webhook reliability

- Aggregated webhook events are persisted in `CollabState.webhook_queue`, so a
  restart does not lose them.
- The Axum adapter runs a background worker every
  `ION_OF_NOTES_WEBHOOK_INTERVAL_SECS` seconds (default 30) to flush the outbox
  and retry due deliveries without blocking the reactor.
- Added `WebhookDelivery::dead_lettered`, dead-letter listing and requeue
  endpoints; exhausted deliveries stop retrying automatically.
- `/metrics` now exposes webhook pending, dead-letter and delivery counts.
- Added restart, dead-letter, requeue and metrics tests; the suite is 261
  tests.
- Updated the API contract, architecture, deployment, testing, requirements,
  glossary, spec index and changelog.

### Changed - spec-053 supply-chain and tooling baseline

- Added `rust-toolchain.toml` pinning Rust 1.99.1 with `rustfmt` and `clippy`.
- Pinned GitHub Actions by commit SHA and Docker/GitLab base images by digest.
- Added `renovate.json` for grouped Cargo, GitHub Actions and Docker updates.
- Added a `security` job running `cargo audit` in GitHub Actions and GitLab CI.
- Added `.editorconfig` for indentation and line-ending consistency.
- Updated README, contributor guide, architecture, testing, requirements,
  glossary, spec index and changelog. No test-count change (258).

### Changed - spec-052 deployment hardening II

- Added `GET /ready` and `GET /metrics` to the Axum adapter. `/metrics` exposes
  `ion_of_notes_up`, `ion_of_notes_uptime_seconds` and
  `ion_of_notes_http_requests_total`; health/readiness probes do not inflate the
  API request counter.
- Added `ION_OF_NOTES_OWNER_PASSWORD_FILE` and `auth::read_password_file`; the
  environment variable remains the explicit fallback and takes precedence.
- Compose now mounts `secrets/owner_password.txt` as a Docker secret instead of
  putting the password in the environment. Added the example secret file,
  `/secrets/*` ignore rules and `.dockerignore` coverage.
- Added `docker-bake.hcl` for `linux/amd64` + `linux/arm64` builds.
- Added a GitHub Actions container job that builds the image, waits for
  `/ready`, checks `/health` and `/metrics`, and cleans up the container and
  volume.
- Tests: 258 total (232 core + 26 desktop); both clippy passes, fmt, docs and
  the preview screenshots pass.
- Updated README, deployment guide, architecture, testing, requirements,
  glossary, spec index and changelog.

### Changed - spec-049 UI and client modularization

- Split `ui/apply.rs` into command-family modules under `ui/apply/`
  (navigation, library, sharing, blocks, workspace, tabs, ai, settings,
  page actions, CRDT, server) behind the single `apply_commands` entry point.
- Added `CommandFamily` in `ui/commands.rs` as the routing table; the flush and
  lock classifications stay on `Command`.
- Split `ui/dialogs/settings_pages.rs` into one module per settings page and
  moved `section_heading`/`info_row` to `ui/widgets.rs`.
- Split `ui/render/content.rs` into `content/{page,blocks,cursors}.rs` while
  keeping `render_content` as the entry point.
- Extracted `RetryPolicy`/`RetryDecision` into `client/retry.rs` and re-exported
  them from `client.rs`; the public API is unchanged.
- No behavior, protocol, persistence, DTO or visual change. The suite stays at
  255 tests; both clippy passes, fmt, docs and the preview screenshots pass.
- Made the SQLite migration test deterministic by removing stale temporary
  artifacts before use (found by the full gate).
- Updated `AGENTS.md`, README, architecture, review findings, docs hub, spec
  index, ADR-004 and the changelog.

### Changed - spec-051 container hardening and deployment operations

- Compose now binds to `127.0.0.1` by default (`ION_OF_NOTES_BIND` overrides),
  runs with a read-only root, a `/tmp` tmpfs, `cap_drop: [ALL]`,
  `no-new-privileges`, `init`, a 15-second stop grace period, a PID limit and
  rotated `json-file` logs.
- Added `deploy/Caddyfile.example` for a TLS reverse proxy and
  `docs/operations/deployment.md` covering TLS, volume permissions, cold/hot backups,
  restore, secrets, upgrades, health/logs, troubleshooting, multi-arch builds
  and a security checklist.
- Updated `README.md`, `AGENTS.md`, `docs/index.md`, architecture, testing,
  requirements, glossary, spec index and the deployment guide.
- No Rust code or test-count change; the full gate remains 255 tests.

### Added - spec-050 server-only binary and Compose deployment

- Added `src/bin/ion-of-notes-server.rs`, built with
  `--no-default-features`; the image links no eframe/egui/wgpu.
- Extracted `app::serve(addr, database)`; the desktop `--serve` path and the
  server binary share one composition path.
- The Axum adapter now handles `SIGTERM` on Unix as well as Ctrl+C, so
  `docker stop` and `docker compose down` are graceful.
- Added a multi-stage `Dockerfile`, `.dockerignore`, `compose.yml`,
  `.env.example` and `.gitignore` entries for `data/` and `.env`.
- Compose requires `ION_OF_NOTES_OWNER_PASSWORD`, publishes
  `${ION_OF_NOTES_PORT:-8787}`, mounts the `ion-data` volume and inherits the
  `/health` healthcheck.
- Added `default-run = "ion-of-notes"` so `cargo run` keeps opening the desktop
  after the second binary was added.
- Smoke-tested the image: `/health` returns `200`, a created page survives a
  container restart on the same volume, and `docker stop` exits in about 0.5 s.
- The Rust suite stays at 255 tests; fmt, both clippy passes, core + desktop
  tests and `--screenshot` pass.
- Updated `AGENTS.md`, README, architecture, testing, requirements, glossary,
  spec index and the contributor guide.

### Added - GitLab CI pipeline and CI hardening

- Added `.gitlab-ci.yml`: a Linux Rust image installs the desktop build
  dependencies and PowerShell, runs `scripts/powershell/quality.ps1` (fmt, both clippy
  passes, core + desktop tests, Markdown checks), then builds the release
  binary. The Cargo registry is cached by `Cargo.lock`.
- The pipeline keeps Cargo's default job count and incremental compilation
  (spec-048); it does not set `-j` or `CARGO_INCREMENTAL`.
- A commented Windows-runner variant is included for self-managed runners.
- GitHub Actions now uses read-only permissions, cancels superseded runs,
  has a 60-minute timeout and builds the release with `--locked`.
- Updated `README.md` and `docs/contributor-guide.md` to describe both the
  GitHub and GitLab pipelines.

### Changed - spec-048 build performance and desktop feature seam

- Added the default-on `desktop` cargo feature. `eframe`, `egui`, `image`,
  `ui` and `screenshot` are absent under `--no-default-features`.
- The binary and `tests/ui.rs`, `tests/fidelity.rs`, `tests/ui_crdt.rs` and
  `tests/screenshot.rs` declare `required-features = ["desktop"]`, so core
  tests skip them.
- `scripts/powershell/check-tests.ps1` now runs two passes: 229 core tests without the
  desktop stack, then 26 desktop tests with it (255 total).
- `[profile.test] debug = 0` removes full debug info: test PDBs drop from
  220-270 MB to about 4-15 MB. `[profile.dev] debug = "line-tables-only"`
  keeps file/line backtraces while shrinking the app PDB.
- Incremental compilation and Cargo's default job count stay enabled; the gate
  does not set `-j` or `CARGO_INCREMENTAL`.
- No behavior, protocol, persistence or visual change. Clippy (both feature
  sets), fmt, the two test passes and `--screenshot` pass.
- Updated `AGENTS.md`, `README.md`, `docs/architecture.md`,
  `docs/testing.md`, `docs/requirements.md`, `docs/review-findings.md`,
  ADR-004, `scripts/README.md` and the spec index.

### Changed - spec-047 use-case seam and server sub-state

- Added `src/server/usecases/*`: page, workspace and sharing operations return
  typed results and one `UseCaseError`; they never build an envelope.
- v1 and v2 now adapt the same use cases. The v2 path rewrite into `handle_v1`
  and `map_v1_error` are gone; unknown v2 routes return a structured `404`.
- `route_capability` is public and covered by
  `every_documented_v2_route_declares_a_capability` in `tests/contract.rs`.
- `WorkspaceServer` groups persistence, runtime and webhook state into
  `Persistence`, `Runtime` and `WebhookRuntime`; realtime and CRDT stay as
  single fields.
- No behavior, protocol, persistence or visual change; the suite is 253 tests
  and clippy, fmt, docs and `--screenshot` pass.
- Updated `AGENTS.md`, `README.md`, `docs/architecture.md`,
  `docs/contributor-guide.md`, `docs/index.md`, `docs/testing.md`,
  `docs/review-findings.md` and ADR-004.

### Changed - spec-046 module boundaries

- `src/server.rs` is now a facade over `server/routes/*` (v1 and v2 dispatch,
  capability table), `server/handlers/*` (one module per resource family) and
  `server/response.rs`; the file drops from 3,458 to 545 lines.
- `src/model.rs` is now a facade over `model/{rich_text,block,property,
  database,view,file,comment,user,page,workspace}.rs`; the file drops from
  2,442 to 60 lines and the public `model::*` names are unchanged.
- `Command::forces_flush` and `Command::blocked_when_locked` are the single
  source for those classifications; `apply_commands` consumes them.
- No behavior, protocol, persistence or visual change. The suite stays at 252
  tests; clippy, fmt and `--screenshot` pass.
- Updated `AGENTS.md`, `docs/architecture.md`, `docs/contributor-guide.md`,
  `docs/api-contract.md`, `docs/glossary.md`, `docs/review-findings.md` and
  ADR-004.

### Added - spec-045 server login and settings UI

- Added Settings → Server with server URL, email, masked password, Connect,
  Disconnect and status.
- Added `remote::login` using `/api/v2/auth/login`.
- Connecting swaps `DesktopApi` to the remote transport and reloads workspace,
  tabs, history, pending edits, CRDT and realtime state.
- Disconnecting reloads the local workspace.
- `--server` without `--token` opens the Server page prefilled; `--token`
  without `--server` errors.
- The password is cleared after a successful connect.
- Tests: remote login success/failure; the suite is 252 tests.
- Added `docs/adr/adr-014-server-login-settings-ui.md`.

### Added — spec-044 remote WebSocket client transport

- Added `src/remote.rs`: `RemoteApi` with ureq REST and a background
  `tokio-tungstenite` socket that reconnects with `?since=`.
- Added REST CRDT routes `POST /api/v2/crdt/sync` and
  `POST /api/v2/crdt/update` with base64 Yrs payloads.
- Added `DesktopApi::{Local, Remote}`, `build_remote_desktop` and
  `IonOfNotesApp::with_client`.
- Added `--server` and `--token`; remote mode requires both.
- Remote changes and awareness use the same broadcast receiver as local mode.
- Tests: 2 in `tests/remote.rs` plus CLI parsing; the suite is 251 tests.
- Added `docs/adr/adr-013-remote-websocket-client.md`.

### Added — spec-043 client-side Yrs and awareness

- Added `src/ui/crdt.rs`: client `CrdtSession` with local text diff, remote
  apply, state vector and page projection.
- Added default CRDT/realtime/awareness methods to `WorkspaceApi`; the
  in-process `WorkspaceServer` overrides them and `Client` exposes typed
  wrappers.
- Added `Awareness` (cursor/selection) storage and broadcast to the realtime
  hub; WebSocket `awareness` messages.
- The editor sends `CrdtTextChanged`/`CrdtCursor`; the app drains realtime
  events, projects merged text and filters its own awareness.
- Added a remote caret/name/selection overlay in the block editor.
- Local CRDT edits mark committed block text so the REST debounce does not reset
  the server document.
- Tests: 4 in `tests/ui_crdt.rs` plus a hub-awareness test; the suite is 248
  tests. Added `docs/adr/adr-012-client-yrs-and-awareness.md`.

### Added — spec-042 Yrs CRDT text merge

- Added `src/server/crdt.rs`: one Yrs `Doc` per page with title and
  `block:<id>` text, state-vector sync, update merge, projection and reset.
- `WorkspaceServer::crdt_sync` / `apply_crdt_update` merge text, project it into
  the workspace snapshot, record a sync change and persist.
- WebSocket messages now include base64 `crdt_sync` and `crdt_update`; merged
  updates broadcast to subscribers.
- REST writes reset the page CRDT document so structure stays REST-owned.
- Added `tests/crdt.rs`: 3 tests for convergence, projection and WebSocket sync.
- Added `docs/adr/adr-011-yrs-crdt-merge.md`; the suite is 243 tests.

### Added — spec-041 TLS webhooks and shared rate limits

- Added `src/server/webhook_sender.rs`: `WebhookSender` port and
  `UreqWebhookSender` with rustls, a 5-second timeout, no redirects and
  non-2xx statuses as values.
- Removed the hand-written loopback TCP POST; the server now uses an injectable
  sender (tests use a recording sender).
- Added `RateLimitStore`/`RateLimitHit` to the store ports and a transactional
  SQLite `rate_limits` table.
- Added `RateLimitPolicy` and `SqliteRateLimiter`; `--database` now shares the
  workspace budget across server instances using the same SQLite file.
- Added `tests/shared_limits.rs` (2 tests) and an injected-sender webhook test;
  the suite is 240 tests.
- Added `docs/adr/adr-010-webhook-delivery-and-shared-limits.md`.

### Added — spec-040 real-time WebSocket change feed

- Added `src/server/realtime.rs`: `RealtimeHub`, `ServerMessage`,
  `ClientMessage` and `PresenceMember`.
- `WorkspaceServer::write` publishes every committed change after a successful
  persist; `WorkspaceServer::realtime()` exposes the hub.
- Added `GET /ws/workspace/{id}` with Bearer/query auth, workspace matching,
  `?since=` backlog replay, `ready`/`change`/`presence`/`pong` messages and
  ping/pong.
- Updated `RealtimeContract` with the socket URL, resume cursor, message names
  and staged CRDT note.
- Added `tests/realtime.rs`: 6 tests; the suite is 237 tests.
- Added `docs/adr/adr-009-realtime-transport.md`.
- Full Yrs/Automerge merge remains staged.

### Added — spec-039 sessions, Argon2id and SQLite storage

- Added `src/auth.rs`: accounts, Argon2id password hashes, opaque session
  tokens (SHA-256 at rest), `AuthStore` port plus null/in-memory adapters.
- Added `src/store/sqlite.rs`: `SqliteStore` implementing `WorkspaceStore`,
  `CollabStore` and `AuthStore`, with WAL mode and JSON-document storage.
- `--database <path>` selects SQLite for `--serve`; an empty database migrates
  the existing JSON workspace/collab documents once.
- Added `POST /api/v2/auth/login`, `POST /api/v2/auth/logout` and
  `GET /api/v2/auth/session`; sessions survive server restarts.
- The owner account is seeded from `ION_OF_NOTES_OWNER_PASSWORD` (with a
  documented development default).
- Added `docs/adr/adr-008-sessions-and-sqlite.md`.
- Tests: 5 in `tests/auth.rs`, 3 in `tests/sqlite_store.rs` and one CLI test;
  the suite is 231 tests. Docs updated.

### Added — spec-038 Axum web server and contract suite

- Added `src/server/web.rs`: an Axum/Tokio/Tower adapter for `--serve` behind
  the existing `WorkspaceApi` seam, with `spawn_blocking`, tracing, a 2 MB
  transport body cap and graceful Ctrl+C shutdown.
- `--serve` now uses Axum; the hand-written loopback listener remains for
  parser/formatter tests and as a fallback.
- Responses carry `X-Request-Id` and `Retry-After`; `Content-Type` is set by
  the adapter.
- Added `tests/web.rs`: 9 contract tests for health, v1 pages, v2
  version/auth, request IDs, `Retry-After`, 501 KB validation, query strings,
  pagination, webhooks and structured 404s.
- Added `docs/adr/adr-007-production-web-server.md`.
- B5 from spec-016 is complete; the suite is 221 tests. Docs updated.

### Changed — project rename to ion-of-notes

- Renamed the crate/package and binary from `not-notion` to `ion-of-notes`
  (Rust crate `ion_of_notes`).
- Renamed the preview/environment hooks to `ION_OF_NOTES_SHOW`,
  `ION_OF_NOTES_LOCALE` and `ION_OF_NOTES_OLLAMA_MODEL`.
- Renamed the v2 header to `Ion-Of-Notes-Version` and the webhook signature
  header to `X-Ion-Of-Notes-Signature`; API paths, payloads and behavior are
  unchanged.
- Updated the window title, locale `app_name`, data directory, URL scheme,
  webhook `integration_id`, tests, scripts and all documentation.

### Changed — spec-016 A9 settings row filtering

- Added a per-page `SettingsRow` table in `ui/settings_search.rs`; the table is
  the single source of truth for matching and rendering.
- Settings search now filters rows inside the open section, keeps a section in
  the rail when one of its rows matches, and shows a section-level no-match
  message.
- Tests: 2 in `tests/ui.rs` for row filtering, uniqueness and section matching;
  the suite is 212 tests. Docs updated.

### Added — spec-037-limits-and-operations

- Added `src/server/limits.rs`: `Plan`, `RequestBudget`, request-size
  validation and the Free multi-member 1000-block policy.
- Added `src/server/rate_limit.rs`: per-connection and shared workspace
  fixed-window budgets with `Retry-After` seconds and `rate_limit_reason`.
- `/api/v2` returns `429 rate_limited`, `529 service_overload`,
  `503 service_unavailable` (with retry guidance) and `409 conflict_error`
  (`If-Match`); the HTTP adapter emits `Retry-After`.
- Enforced 500 KB, 1000 block elements, 2000-character rich text/URL,
  1000-character equation, 100 array items and 200-character email/phone
  limits before any mutation.
- Added `RetryPolicy`/`RetryDecision` to the client: honours `Retry-After`,
  uses capped exponential backoff plus caller-supplied jitter and only retries
  the documented statuses.
- Tests: 14 in `tests/limits.rs` plus one retry-policy test; the suite is
  210 tests at the time (212 after spec-016 A9). Docs updated.

### Added — spec-036-webhooks-and-event-delivery

- Added `src/webhooks.rs`: subscriptions, status, all documented page,
  database, data-source, comment, file-upload and view event types, shared
  event payloads, HMAC-SHA256 signatures and aggregation.
- Subscriptions and delivery records persist in `collab.json`.
- Added v2 webhook endpoints: create/list/delete/verify and delivery
  list/retry; loopback HTTP requires an explicit development override.
- Wired page, comment, file-upload and view mutations to emit events.
- Added client methods for webhooks and deliveries.
- Added `hmac` and `sha2` dependencies.
- Tests: 9 in `tests/webhooks.rs`; the suite is 195 tests. Docs updated.

### Added — spec-035-comments-users-and-files

- Added rich comment DTOs (`CommentDto`, `CommentInput`,
  `CommentAttachment`, display names) with page/block parents, discussions and
  up to three validated attachments.
- Added `UserDto` person/bot objects and capability-filtered profile fields.
- Added `FileObject`, `FileUpload`, `FileUploadInput` and `UploadStatus` with
  the create/send/complete lifecycle.
- `Workspace` persists v2 comments and file uploads; the existing page-comment
  UI model is unchanged.
- Added v2 endpoints for comments, users and file uploads, plus client methods.
- Tests: 8 in `tests/comments.rs`; the suite is 186 tests. Docs updated.

### Added — spec-034-views-and-database-layouts

- Added `ViewType`, `Sort`, `SortDirection`, `Filter`, `ViewConfig`, `View`,
  `ViewInput`, `ViewQueryInput`, `ViewGroup` and `ViewQueryResult`.
- `Workspace` persists views; `ensure_views` creates one default table view
  per data source.
- Added v2 view endpoints for list/create, retrieve/update/delete and query.
- View queries filter and sort data-source rows, use cursor pagination and
  return grouped pages for board/calendar configurations.
- Added client methods for list/create/get/update/delete/query views.
- Tests: 10 in `tests/views.rs`; the suite is 178 tests. Docs updated.

### Added — spec-033-page-properties-and-data-sources

- Added property schemas (`Property`, `PropertyType`, `PropertyConfig`,
  select/status options) and typed page values (`PageProperty`,
  `PropertyValue`, dates, options, relations, formula/rollup results).
- `Page` now carries `data_source_id` and typed `properties`.
- Added `Database`, `DataSource`, `DataSourceRef`, `DatabaseInput`,
  `DataSourceInput` and `PagePropertiesInput`; `Workspace` persists databases
  and data sources.
- `Workspace::ensure_data_sources` migrates legacy `TableRow` pages into a
  default database/data source with row pages and typed title/status/assignee/
  due values.
- Added v2 endpoints for databases, data sources, data-source queries, page
  property writes and paginated property items.
- Added client methods for databases, data sources, queries and property
  items.
- Tests: 9 in `tests/properties.rs`; the suite is 168 tests. Docs updated.

### Tooling — reusable check scripts

- Added `scripts/powershell/check-links.ps1`, `check-mermaid.ps1`, `check-tables.ps1`,
  `check-docs.ps1`, `check-tests.ps1` and `quality.ps1`.
- `quality.ps1` runs `cargo fmt --check`, clippy, tests and the Markdown checks
  in one command, which makes command approval short and repeatable.
- Added `scripts/README.md`; updated `AGENTS.md`, `README.md`,
  `docs/testing.md` and `docs/contributor-guide.md`.

### Added — spec-032-rich-text-and-blocks

- Added rich text objects (`text`, `mention`, `equation`) with annotations,
  `plain_text` and `href`, plus `TextContent`, `TextLink`, `Mention` and
  `Equation`.
- `Block` now carries `object`, parent-block metadata, timestamps, users,
  `in_trash`, nested `children`, rich text, table metadata/cells, child-page
  title and an explicit unsupported type.
- Added `BlockKind::Heading4`, `Table`, `TableRow`, `Toggle`, `ChildPage`,
  `ColumnList`, `Column` and `Unsupported`; the UI/export fall back safely.
- Legacy `Block.text` is migrated to rich text on load; the egui editor keeps
  using `text`, and v2 rich-text writes sync it.
- Added `BlockDto`, `BlockInput`, `BlockChildrenRequest`, `ParentDto` and
  `UserRef`.
- Added `/api/v2/blocks/{id}`, `GET`/`PATCH /blocks/{id}/children`,
  `PATCH /blocks/{id}` and `DELETE /blocks/{id}`; children use cursor
  pagination.
- Added client block methods for retrieve, list, append, update and trash.
- Tests: 12 in `tests/blocks.rs`; the suite is 159 tests. Docs updated.

### Added — spec-031-pagination

- Added `ListResponse<T>` (`object:"list"`, `type`, `results`, `has_more`,
  `next_cursor`) and a pure `src/server/pagination.rs` cursor codec.
- `/api/v2` list routes for pages, search, members, shares, versions and sync
  now accept `page_size` (1–100, default 100) and `start_cursor`.
- Cursors are opaque hex payloads bound to an endpoint/query sort key; a
  malformed or wrong-list cursor returns `400 invalid_cursor`.
- Added `Client` `*_page_v2` methods and cursor-following helpers for pages,
  search, members, shares, sync and versions, with a termination guard.
- Tests: 11 in `tests/pagination.rs`; the suite is 147 tests. Docs updated.

### Added — spec-030-api-v2-foundation

- Added `/api/v2` with a required `Ion-Of-Notes-Version: 2026-11-08` header,
  Bearer-token authentication and capability checks for content read, update
  and insert.
- Added `ApiError` with `object`, `status`, `code`, `message`, `request_id` and
  optional `additional_data`; v2 errors use stable codes such as
  `missing_version`, `unsupported_version`, `invalid_json`,
  `validation_error`, `unauthorized` and `restricted_resource`.
- Added request IDs to `ApiResponse`, the `X-Request-Id` HTTP header and an
  in-memory request log.
- Added `Capability`, `Connection`, `RequestLogEntry`, `API_VERSION` and
  header parsing; the local demo owner token is `owner-token`.
- Added `Client::with_token` and typed `*_v2` methods that decode structured
  errors as `ClientError::Api`.
- v1 routes and envelopes are unchanged.
- Tests: 17 contract tests in `tests/contract.rs` plus 4 v2 client tests; the
  suite is 136 tests. Docs updated (`api-contract`, requirements, architecture,
  testing, glossary, review findings, index, AGENTS, README, spec index).

### Docs — public Notion API analysis and v2 roadmap (B4)

- Reviewed the public Notion developer documentation (intro, pagination,
  capabilities, webhooks, delivery, request/workspace limits, status codes,
  versioning, changes-by-version, block, rich text, page, page properties,
  property items, database, data source, property object, view, comments,
  attachments, display name, file object/upload, user, parent, emoji/icon,
  unfurl). No capture or private source was used.
- Added `docs/research/public-api-analysis.md`: conventions, errors, pagination,
  capabilities, blocks/rich text, pages/properties, data sources/views,
  comments/users/files, webhooks, limits, comparison, decisions and roadmap.
- Added `docs/adr/adr-006-public-api-alignment.md`: adopt compatible patterns
  behind our own `/api/v2`; keep v1 stable; do not clone Notion.
- Added specs 030–037: v2 foundation, pagination, rich text/blocks, page
  properties/data sources, views, comments/users/files, webhooks, limits.
- Updated `docs/research/api-observations.md` with the **Observed (public docs)**
  evidence level and the B4 summary; updated `docs/api-contract.md`,
  `docs/requirements.md`, `docs/data-model.md`, `docs/architecture.md`,
  `docs/glossary.md`, `docs/testing.md`, `docs/research/clean-room.md`,
  `docs/research/reverse-engineering-log.md`, `docs/index.md`, `docs/review-findings.md`,
  `AGENTS.md` and `spec/README.md`.
- No production code changed. Verification: 115 tests green, clippy and
  `cargo fmt --check` clean.

### Docs — spec-029-documentation-and-contributor-guide

- Added the documentation hub (`docs/index.md`) with reading order, a document
  catalog and source-of-truth rules.
- Added `docs/architecture.md` (system context, layers, module map, request and
  persistence flows, design principles) and `docs/contributor-guide.md`
  (SDD/TDD workflow, where code belongs, pitfalls, commit checklist), both with
  Mermaid diagrams.
- Added `docs/testing.md` (17 test crates, 115 tests, fakes, determinism,
  visual checks), `docs/glossary.md`, `docs/review-findings.md`,
  `docs/api-contract.md` (implemented loopback API vs decided `/api/v1`), and
  `docs/research/clean-room.md` (allowed sources, evidence levels, B1–B8, stop
  conditions).
- Added `spec/README.md` (spec index, lifecycle, open work) and this spec.
- Fixed documentation drift: NFR-10..15 moved to §2; FR-02/57/68/71 statuses
  corrected; ADR-001..005 updated with current implementation status; spec-002,
  008, 011, 014 and 016 annotated; unknowns, API observations and the reverse-
  engineering log updated.
- Corrected the visual evidence count: `reference/` now has **98** pictures
  (original 29 + later build) and `screenshots/` has **72** local pictures.
  `docs/visual-reference-inventory.md` now covers both sets.
- No production code or behavior changed. Verification: 115 tests green,
  clippy and `cargo fmt --check` clean.

### Added — spec-027-onboarding-and-templates

- Added `WorkspaceSettings.onboarding_completed` and `workspace_purpose`.
- Added a pure starter-template catalog (`work-project`, `personal-notes`,
  `school-course`, `meeting-notes`, `blank`) with block/table-row blueprints.
- Added the “What is this space for?” onboarding modal with For work /
  For personal life / For school and Skip for now; choosing a purpose applies
  the matching template and persists the choice.
- Added the Template library window, reachable from Library → More → Templates
  and Settings → General → Get started.
- Added `ION_OF_NOTES_SHOW=onboarding|templates` previews.
- Red: template catalog/page-builder and onboarding-purpose tests were written
  first.
- Docs: added `spec/spec-0027-onboarding-and-templates.md`; updated
  requirements, data model, README and `AGENTS.md`.

### Changed — spec-028-i18n-coverage

- Added `i18n::t(key)` for dynamic translation keys and expanded the `en`,
  `pt-BR` and `eo` key tables with matching key sets.
- Translated the sidebar, Share dialog, Library, page actions, comments and
  Settings labels/status messages; Library tab state stays keyed by stable
  English names while the display label is translated.
- Count-bearing status messages use `%{count}` placeholders.
- Added `tests/i18n.rs`: key completeness across locales, locale switching and
  unknown-locale fallback to English.
- Docs: added `spec/spec-0028-i18n-coverage.md`; updated requirements and
  `AGENTS.md`.

### Added — spec-026-page-actions-and-comments

- Page actions now include Copy page contents (markdown to clipboard), a
  rendered Table of contents, Page discussions, Inline comments toggle,
  Archive/restore and status feedback for placeholder actions.
- `Page` persists `show_toc`, `discussions`, `inline_comments`, `archived` and
  `comments`; `Comment` is a serde model type.
- Page discussions support listing, adding and deleting comments.
- Archived pages are hidden from the sidebar, Favorites, search, Recents,
  Shared and Private; the Library More menu has an Archive view.
- Added `ION_OF_NOTES_SHOW=discussions` for the TOC/comments preview.
- Red: page flags/comments round-trip, heading filtering, archived
  favorites/search and Library archive tests were written first.
- Docs: added `spec/spec-0026-page-actions-and-comments.md`; updated
  requirements, data model, README and `AGENTS.md`.

### Added — spec-025-settings-pages

- Added persisted `WorkspaceSettings` on `Workspace`: workspace id/icon,
  landing page, allowed domains, sidebar visibility toggles, other-apps,
  analytics, offline automatic downloads and People toggles.
- General page: editable workspace name, icon, landing page, allowed email
  domains, invite members and export buttons.
- Sidebar page: working visibility toggles, other-apps, exports and analytics.
- People page: member directory, directory/activity/hover toggles, a disabled
  danger-zone action and the workspace ID.
- Offline page: automatic downloads, searchable offline pages and last-edited
  times.
- Workspace-level settings changes are detected by `PageDiff.settings_changed`
  and use the full `PUT /api/workspace` fallback.
- Added `ION_OF_NOTES_SHOW=settings-general|settings-sidebar|settings-people|settings-offline`
  previews.
- Red: `WorkspaceSettings` round-trip and settings-diff tests were written
  first.
- Docs: added `spec/spec-0025-settings-pages.md`; updated requirements, data
  model, README and `AGENTS.md`.

### Changed — spec-024-library-views

- Library tabs are functional: Favorites filters favorite pages, Shared shows
  pages with a page-specific share, Private shows pages without one, and
  Recents shows the workspace order. The general `"*"` share does not mark
  every page as shared.
- Replaced the `More` tab with a menu offering AI Meeting Notes, Agents,
  Templates and Trash placeholder views.
- Library rows now show the owner from the member directory, the workspace
  name as Source, and the page's real `updated_at` as Last edited time.
- `OpenLibrary` refreshes shares/members; `ION_OF_NOTES_SHOW=library` populates
  the preview.
- Added pure `ui/library_filter.rs` and its tests.
- Docs: added `spec/spec-0024-library-views.md`; updated requirements, README
  and `AGENTS.md`.

### Added — spec-023-add-members-sharing-dialog

- The Share popover is functional: it loads the member directory and general
  access when opened, supports comma-separated emails, Guest/Member roles and
  an optional message, sends invites through `Client::invite_member`, refreshes
  the list and shows inline status/errors.
- General access cycles Full → Can edit → Can view → No access → Full and is
  persisted with `Client::set_share`; Copy link copies the page link.
- Added pure `ui/invite.rs` helpers (`parse_invite_emails`, `is_valid_email`,
  `member_name_from_email`) and `collab::general_access`.
- Added `ION_OF_NOTES_SHOW=share` population for screenshot previews.
- Red: new invite-helper tests in `tests/ui.rs` and the general-access test in
  `tests/collab.rs` were written first and observed failing.
- Docs: added `spec/spec-0023-add-members-sharing-dialog.md`; updated
  requirements, README and `AGENTS.md`.

### Changed — spec-022-workspace-index-and-version-retention

- Added a private `WorkspaceIndex` (`model/index.rs`) mapping page ids to
  positions and parents to child ids. `page`, `page_mut`, `children` and
  `breadcrumbs` now use it, with a safe linear fallback after direct `pages`
  mutations.
- The index is skipped by serde, rebuilt after deserialization and after
  `add_page`/`remove_page`, and ignored by `Workspace` equality; the JSON shape
  is unchanged.
- Added `MAX_VERSIONS_PER_PAGE` (50). `CollabState::record_version` prunes the
  oldest snapshots for the same page and leaves other pages untouched.
- Red: new index tests in `tests/model.rs` and the retention test in
  `tests/collab.rs` were written first and observed failing.
- Docs: added `spec/spec-0022-workspace-index-and-version-retention.md`; updated
  requirements, data model, README and `AGENTS.md`.

### Changed — spec-021-quality-and-concurrency-baseline

- Added `ClientError::Encode` and `client::encode_body`; every mutation now
  uses the checked encoder instead of `unwrap_or_default()`, so a serialization
  failure cannot send an empty request body.
- `WorkspaceStore` and `CollabStore` are now `Send + Sync`, allowing the server
  to be shared across connection threads.
- Added `server::serve_on`: requests are read on the connection thread, the
  server state is locked only for `handle`, and each connection gets its own
  worker. `serve_forever` delegates to it.
- Red: `tests/client.rs` encode-failure and `tests/server.rs` two-connection
  concurrency tests were written first and observed failing.
- `cargo fmt --check` is now clean; the formatting-only change is committed
  separately.
- Added `.github/workflows/ci.yml` for Windows: formatting, clippy, tests and a
  release build.
- Docs: added `spec/spec-0021-quality-and-concurrency-baseline.md`; updated
  requirements and `AGENTS.md`.

### Changed — spec-020-per-page-writes-and-debounce

- Single-page edits now persist with `PATCH /api/pages/{id}` instead of a
  whole-workspace `PUT`. The full snapshot remains the fallback for added,
  removed or reordered pages.
- Added `model::PageDiff` (changed/added/removed/reordered pages) and
  `ui::edit_queue` (`CommitPlan`, `PendingEdits`, `execute_plan`).
- The UI keeps the last successfully committed workspace and debounces writes
  for 250 ms. The debounce timer resets only when the diff actually changes, so
  a redraw cannot postpone the flush forever.
- Pending edits are force-flushed on page/tab switch, Library/Settings,
  reload, new/delete page, reset, version history, restore and window close;
  `on_exit` also flushes when the OS closes the window.
- Red: new `tests/model.rs` diff tests and `tests/ui.rs` planning/debounce/
  execute-plan tests were written first and observed failing.
- Docs: added `spec/spec-0020-per-page-writes-and-debounce.md`; updated
  requirements, README and `AGENTS.md`.

### Added — spec-019-collaboration-persistence

- Collaboration state is now durable. Added a `CollabStore` port with
  `JsonCollabStore` and `NoCollabStore` adapters, plus `collab_path`,
  `save_collab`, `load_collab` and `load_collab_or_seed` in `src/store.rs`.
- `workspace.json` and `collab.json` are separate documents, so a corrupt
  collaboration file cannot destroy pages. Missing/corrupt collaboration files
  fall back to the documented seed.
- `WorkspaceServer` now owns a collaboration store. `with_stores` injects both
  adapters and `with_paths` persists both documents; `new` and `with_path`
  keep their workspace-only behavior.
- `POST /api/members` and `PUT /api/shares` persist collaboration state and
  return `500` when the collaboration store fails.
- The composition root loads/seeds both documents and exposes
  `build_server_at_paths` / `build_desktop_at_paths`.
- Red: six tests in `tests/collab_store.rs` were written first and observed
  failing (missing `CollabStore`, `JsonCollabStore`, `NoCollabStore`,
  `save_collab`, `load_collab`, `load_collab_or_seed`, `with_paths`).
- Docs: added `spec/spec-0019-collaboration-persistence.md`; updated
  requirements, data model, README and `AGENTS.md`.

### Changed — spec-018-domain-and-infrastructure-modularization

- Pure refactor of the three remaining multi-responsibility non-UI files,
  split by responsibility (ADR-004), with no behavior or API change:
  - `model.rs` 532 → 356 lines: entities and tree behavior stay; the demo
    workspace moves to `model/seed.rs` (133) and ranked search to
    `model/search.rs` (66).
  - `collab.rs` 532 → 381 lines: DTOs and `CollabState` stay; the markdown/CSV
    export tree moves to `collab/export.rs` (149).
  - `server.rs` 518 → 364 lines: routes and `WorkspaceServer` stay; the
    loopback HTTP adapter moves to `server/http.rs` (114) and URL encoding to
    `server/url.rs` (44).
- `lib.rs` and the test imports keep working through the module facades.
- `AGENTS.md` and `README.md` document the new tree.
- `cargo build`, `cargo test --all-targets` (85 tests), clippy, rustfmt and the
  default screenshot are unchanged and green.
- Added `spec/spec-0018-domain-and-infrastructure-modularization.md`.

### Changed — spec-017-ui-modularization

- Pure refactor of the three multi-responsibility UI files, split by
  responsibility (ADR-004), with no behavior or visual change:
  - `ui/app.rs` 1508 → 389 lines: state shell + `new()` + `eframe::App`;
    command application moved to `ui/apply.rs`; command shapes to
    `ui/commands.rs`; view snapshot to `ui/view.rs`; key translation to
    `ui/input.rs`.
  - `ui/dialogs.rs` 2029 → 21-line facade: settings, settings pages, sharing,
    page actions/version history, menus, shortcut sheet and search/new-tab
    windows now live in cohesive `ui/dialogs/*` modules; shared popover/menu
    widgets moved to `ui/widgets.rs`.
  - `ui/render.rs` 1335 → 16-line facade: chrome, sidebar, content, Library and
    inline database now live in `ui/render/*`.
- `ui.rs` stays the facade; `AGENTS.md` and `README.md` document the new tree.
- `cargo build`, `cargo test --all-targets` (85 tests), clippy and the default
  screenshot are unchanged and green.
- Added `spec/spec-0017-ui-modularization.md`.

### Planned — spec-016-architecture-follow-up-and-observation

- Added `spec/spec-0016-architecture-follow-up-and-observation.md`: phased
  follow-up work for collaboration persistence, per-page writes and debounce,
  a workspace index, version retention, the `ui/app.rs` split, localization
  coverage, explicit client encode errors, a concurrent loopback listener,
  settings row filtering, and a `cargo fmt --check` baseline.
- Added `docs/adr/adr-005-clean-room-server-observation.md`: public documentation,
  own-account HAR captures, exports and a derived mock contract are the primary
  discovery sources; Wireshark/mitmproxy are only for traffic we control, with
  redaction and a clean-room log. This is a plan, not an implementation yet.
- **B1/B2 done under the strict scope:** the person chose **public behavior
  only** (no HAR/proxy/Wireshark). `docs/research/api-observations.md` now holds the
  first inventory, marked UI-observed / inferred / decided / unknown, and
  `docs/research/reverse-engineering-log.md` records the decision. B3 is intentionally
  blocked unless the scope changes.
- **Visual reference inventory:** reviewed the 72 pictures in `screenshots/`
  (a later UI build) and recorded their surfaces in
  `docs/visual-reference-inventory.md`: new-tab switcher, Add members, page
  actions, Library tabs, onboarding, Settings General/Sidebar/People/Language/
  Offline, template library, AI/agent surfaces and slash/icon pickers. The
  inventory is UI-observed evidence only; no Portuguese text, branding or
  assets were copied.

### Added / Changed — spec-015-hardening-and-performance

- **Settings search:** the Settings rail now actually filters by the query
  (title or description), jumps to the first matching section, and shows a
  clear "No settings match" message. The matching rule is a pure helper in
  `ui/settings_search.rs` (spec-014 item 4 completed).
- **Version history:** the page actions "Version history" entry is functional.
  `Client::page_versions` reads the existing
  `GET /api/pages/{id}/versions` route, a new window lists snapshots newest
  first, and "Restore this version" writes the chosen snapshot back through
  `Client::update_page`. New `Command`s keep the UI on the same client-bound
  path.
- **Search performance:** `ui/search_cache.rs` caches the last query and
  workspace version, so an unchanged frame no longer asks the server for search
  results. Results are stored in an `Arc` and cloned cheaply into `ViewState`.
- **Persistence reliability:** `store::save` writes to a sibling temporary file
  and then moves it into place, so an interrupted save cannot truncate
  `workspace.json`. `WorkspaceServer::write` now returns the storage error and
  mutation routes answer `500` instead of silently claiming success.
- **Performance build:** added a thin-LTO release profile.
- **Quality:** `cargo clippy --all-targets -- -D warnings` is clean; the
  pre-existing `map_or(false, …)`, collapsible-`if`, sort and `io::Error`
  lints were fixed.
- Red: new tests in `tests/ui.rs` (settings matcher, search cache),
  `tests/client.rs` (version order), `tests/store.rs` (atomic save) and
  `tests/store_port.rs` (failing store → 500) were written first.
- Docs: added `spec/spec-0015-hardening-and-performance.md`, updated
  `docs/requirements.md`, `docs/research/unknowns.md`, `README.md` and the module tree
  in `AGENTS.md`.

### Added — spec-014-bug-fixes-and-improvements

- **Editor:** Backspace in an empty text block deletes the block (keeping at least one). Block row layout is kept stable across hover to avoid focus loss while typing; text edits use persistent IDs. Locked pages make content read-only and block structural edits.
- **Drag & reorder:** The six-dot block handle uses click-and-drag with drop targeting; hover/drag state is tracked for reorder.
- **Modals:** Search/new-tab, settings, share, inbox, shortcuts, page actions, and icon picker close when clicking outside their window.
- **Icon picker:** Emoji tab now includes actual emoji glyphs (with Segoe UI Emoji fallback) alongside an Icons tab and Upload; icon choices render consistently.
- **Sidebar / chrome:** Added sidebar inner padding, interactive workspace/account row dropdown (workspace settings, invite members, add account, switch/create workspace), clickable grid menu (Library, Skills, Trash, Settings), functional "Customize sidebar" entry opening settings, and a compact app menu (File/Edit/View/History/Window/Help) replacing the pin-like quick-note button.
- **Library:** Tabs (Recents, Favorites, Shared, Private, More) are functional and filter the page list.
- **Settings:** Search settings field is interactive; added Workspace settings, Sidebar customization, Offline pages, and People sections. Language & time shows a working language selector (cycles supported locales) and time format row.
- **Internationalization:** Added `rust-i18n` with `en`, `pt-BR`, and `eo` locale files and an `i18n` module; locale can be changed from Preferences.
- **Page state:** `Page` gained `locked` and `available_offline` fields (serde defaults) reflected in UI toggles and persisted.
- **Version history (server):** Added `PageVersion` snapshots in `CollabState`, `/api/pages/{id}/versions`, and snapshot recording on page create/update and workspace replace.
- **Docs:** Added `spec/spec-0014-bug-fixes-and-improvements.md`.

### Added — spec-001-project-foundation

- Created `AGENTS.md` with the architecture (client + server), the Rust/eframe
  stack, the SDD workflow, the TDD discipline, the API contract, and commands.
- Created `docs/requirements.md` (functional FR-01..FR-33 and non-functional
  NFR-01..NFR-07) and `docs/data-model.md` (Workspace, Page, Block, TableRow,
  invariants).
- Created `spec/spec-001` .. `spec/spec-006` with Given/When/Then acceptance
  criteria and test scenarios written **before** implementation.
- Created the Cargo project in `app/` and confirmed `cargo build` succeeds.

### Added — spec-002-domain-model

- Red: ten tests in `src/model.rs` were written first and observed failing.
- Green: `Workspace`, `Page`, `Block`, `BlockKind`, `TableRow`, tree helpers,
  ranked case-insensitive search, breadcrumbs, JSON round-trip, version bump.

### Added — spec-003-workspace-server

- Red: twelve tests in `src/server.rs` were written first.
- Green: `WorkspaceApi` trait, `WorkspaceServer` with REST-shaped routes,
  JSON envelopes, persistence hooks, HTTP parsing/formatting, and the
  `--serve` loopback listener.

### Added — spec-004-client-layer

- Red: eight tests in `src/client.rs` were written first (including a stub
  API for error paths).
- Green: generic `Client<A: WorkspaceApi>` with typed methods and
  `ClientError` mapping for HTTP and decode failures.

### Added — spec-005-desktop-ui

- Red: palette and menu tests in `src/ui.rs` were written first.
- Green: eframe/egui window with sidebar, breadcrumb top bar, editable title,
  ten block renderers, slash-command menu, inline table and board views,
  quick search, settings/theme dialog, expandable page tree.
- All UI state changes go through `Client`.

### Added — spec-006-screenshot-mode

- Red: PNG and CLI tests were written first.
- Green: `--screenshot <file.png>` draws ~120 frames, captures the window via
  `egui::Context::request_screenshot`, writes a PNG, and exits.
- Verified by running `--screenshot app/shots/now.png` and inspecting the PNG.

### Changed — visual polish after the first screenshot review

- Reworked the inline table so column widths are fixed; full row names are now
  visible instead of being clipped, with striped rows and colored status chips.
- Status chips are clickable and cycle through `Not started` → `In progress` →
  `Done`, and the slash-command menu gained a `Delete block` action
  (FR-14).
- Verified the Tasks page and Board view by running `--screenshot` with the
  Tasks page set as the landing page; removed the temporary data file so the
  app re-seeds the normal demo workspace on the next start.
- Cleaned compiler warnings; `cargo build` and `cargo test` are clean and green.

### Added — spec-007-free-and-open-for-all

- The person clarified the app is non-profit, open, and free for all. Added the
  `edition` module: one free edition, MIT license, and a full feature list
  where **every** feature resolves to `Free` — including capabilities normally
  sold as paid add-ons. No paid tiers, upgrades, billing, or accounts.
- Red: four tests in `src/edition.rs` were written first and observed failing;
  green: the policy constants and `tier_for` were corrected.
- UI: a "Free & open for all" card in the sidebar (click opens Settings) and a
  "Plans & access" section in Settings listing every feature with its `Free`
  tier. Added `LICENSE` and `license = "MIT"` to `Cargo.toml`.
- With 29 dark-theme reference pictures now available, the window defaults to
  the dark theme (light is still a toggle); `docs/research/unknowns.md` U-01 resolved.

### Changed — spec-008-modular-architecture

- The person noticed tests and implementation shared a file. **All eight
  `#[cfg(test)] mod tests` blocks were removed from `src/`** and relocated to
  one integration-test crate per module in `tests/` (`model`, `store`, `server`,
  `client`, `cli`, `edition`, `screenshot`, `ui`, `integration`), following the
  Rust Book ch. 11 test organization.
- DRY: four duplicated temporary-file helpers and a duplicated
  `load_or_seed_creates_file` test were replaced by single definitions in
  `tests/common/mod.rs` and `tests/store.rs`; envelope decoding now uses a
  shared helper.
- SRP: the 1700-line `ui.rs` was split into `ui/palette.rs`, `ui/icons.rs`,
  `ui/app.rs`, `ui/render.rs`, and `ui/dialogs.rs`; `ui.rs` is now a 16-line
  module root with declarations and re-exports.
- DIP / OCP: added the `WorkspaceStore` persistence port with `JsonStore` and
  `NoStore` adapters. `WorkspaceServer` now depends on the trait and exposes
  `with_store`; `new` and `with_path` keep their original behavior.
- Red: the four new port tests failed to compile (missing `WorkspaceStore`);
  green: the port, adapters, and server change were implemented.
- Researched Rust Book ch. 11/12 and Rust API Guidelines; recorded the
  architectural patterns in `AGENTS.md` and the evaluation of the suggested
  library list in `docs/adr/adr-001-stack-evaluation.md` (agree: Rust, Serde;
  defer: Axum, PostgreSQL, SQLx, WebSocket, Yrs behind the trait seams;
  decline: Slint, Tauri, OAuth2 for this scope). No new dependencies.
- `cargo build` and `cargo test` are clean and green; a fresh `--screenshot`
  was compared with the 29 dark-theme reference pictures.

### Added — spec-009-visual-fidelity

- Re-opened all 29 reference pictures and rebuilt the window to match them:
  the window is now **1322×861** (the size of the pictures) instead of
  1280×800.
- Added a custom top tab strip (sidebar toggle, quick-note button with a
  notification dot, back/forward history, an active page tab, a new-tab
  button, and minimize / maximize / close controls).
- Reshaped the sidebar: a "Search or ask" box with a `Ctrl+K` hint, Library /
  Settings / Inbox rows, lowercase Favorites and Private sections, a
  "Customize sidebar" row, the free-edition card, and a local account row.
- Reshaped the breadcrumb bar (page icons, crumbs, Share with icon, link,
  star, more-actions) and removed the timestamp that the pictures do not
  show.
- Reshaped the page column: an original open-book icon drawn from shapes, a
  very large bold title, a callout with a small page icon, bold section
  headings, and block handles that appear only on hover. Neutral English demo
  content shaped like the pictured document page.
- Added the opened states the pictures show: a full-width **Library** table,
  a **Share** popover, an **Inbox** panel, and a wide two-column **Settings**
  window with a navigation rail. Back/forward page history and tab-title
  shortening were added too.
- Typography: Segoe UI is used when the operating-system fonts are present,
  with a bold "Strong" family for titles and headings; egui's built-in fonts
  remain the fallback.
- Added `ION_OF_NOTES_SHOW` (a harmless preview hook) so each opened state can
  be rendered with `--screenshot` and compared with the pictures. Normal runs
  and the rebuild check never set it.
- Red: six tests in `tests/fidelity.rs` were written first and observed
  failing (missing `chrome`, `strong_font`, `tab_title`, and the reshaped
  demo page). Green: `palette.rs`, `icons.rs`, `app.rs`, `render.rs`,
  `dialogs.rs`, `model.rs` and `main.rs` were implemented.
- Updated `docs/requirements.md` (FR-37..FR-42, NFR-03),
  `docs/research/unknowns.md`, `AGENTS.md` and `README.md`.

### Changed — spec-010-architecture-guidelines

- The person added an architecture review (Rust API Guidelines, Rust Book
  ch. 7, and a ChatGPT review of Modular Monolith / Clean Architecture /
  pragmatic DDD) and asked that improved project guidelines always live in
  `AGENTS.md`. Added them there: the two distinct decisions (code
  modularization vs business architecture), layer responsibilities and
  dependency direction, the `app`/bootstrap layer, Rust Book ch. 7 visibility
  rules (private by default, `pub(crate)`, `pub use` facade), file-creation
  heuristics, pragmatic DDD invariants and context errors, desktop
  presentation as an input adapter, the feature-based growth path, and a
  team-conventions table. Added both new references to External References.
- Applied the review with one contained refactor: new `src/app.rs` composition
  root (`build_server`/`build_desktop` and testable `*_at` variants) wires the
  JSON adapter to the server and client ports. `main.rs` (CLI wiring only) and
  `ui/app.rs` now delegate to it instead of duplicating the wiring (DRY / SRP).
- Moved `data_path()` out of `ui/palette.rs` (theming) into `store.rs` (the
  persistence adapter), since the data file location is an infrastructure
  decision; removed the stale `ui.rs` re-export and the unused import.
- Red: two tests in `tests/app.rs` were written first and observed failing
  (unresolved `ion_of_notes::app`); green: the composition root and its wiring
  were implemented. `cargo build` and `cargo test` are clean and green.
- Recorded the decision in `docs/adr/adr-002-architecture-guidelines.md` and this
  session in `spec/spec-0010-architecture-guidelines.md`.
- Pure refactor: no behavior, API, or visual change; a fresh `--screenshot`
  was compared with all 29 reference pictures.

### Changed — spec-011-collaborative-server (self-hosted client/server)

- The person de-emphasized "free & open for all": the app is **open source**
  (MIT) as a license fact, not a marketing feature, and the product is now a
  **self-hosted client/server with accounts**. Retired `spec-007` and removed
  the `edition` module, the sidebar "Free & open for all" card and the Settings
  "Plans & access" feature-tier list. The sidebar card is now "Invite members"
  and Settings has a neutral "Workspace & sync" section; the demo callout
  describes the self-hosted, syncing, collaborative server.
- **Decided the API** in `docs/adr/adr-003-self-hosted-collaborative-api.md`:
  REST/JSON (`/api/v1`, accounts/sessions, envelopes) plus a WebSocket CRDT
  real-time channel, a versioned sync log, sharing/permissions DTOs, and the
  Notion-style export tree. `docs/adr-001-*` is annotated as superseded by this
  decision; `docs/research/unknowns.md` U-03/U-07 resolved.
- Red: ten tests in `tests/collab.rs` were written first and observed failing;
  green: a new `src/collab.rs` domain module (members/roles, shares/access,
  sync `Change`/`SyncBatch`, `RealtimeContract`, `ExportFile`, `CollabState`),
  its re-exports, and `page_markdown` / `people_csv` / `export_tree`.
- `WorkspaceServer` now owns a `CollabState`; all mutations go through one
  `write(op, page_id)` path that appends a `Change` (DRY / SRP). New routes
  `/api/members`, `/api/shares`, `/api/sync`, `/api/export`, `/api/realtime`
  and typed `Client` methods expose the decided contract. ADR-003 scopes the
  production Axum/PostgreSQL/WebSocket/Yrs adapters as later work behind the
  existing seams — no new dependency added.
- Export reproduces the supplied structure: one markdown file per page,
  "folder" pages linking to their children (URL-encoded paths), and a `People`
  folder with `People.md`, `People_all.csv` and one membership file per person.
- Updated `AGENTS.md` (overview, module tree, API contract table, references),
  `README.md`, `LICENSE`, `docs/requirements.md` (FR-34..FR-36, FR-43,
  NFR-04, out-of-scope notes), `docs/data-model.md`, `docs/research/unknowns.md`.
  Emphasized DRY / Clean Code / SOLID / modularization.
- `cargo build` clean, `cargo test` green; a fresh `--screenshot` was compared
  with all 29 reference pictures.

### Added — spec-012-interaction-polish

- The person asked to drop mail/calendar, integrate the AI assistant with
  Ollama, remove the duplicated native window frame, fix the misplaced `×`,
  implement the app-menu + help-site keyboard shortcuts, and give the tab-strip
  `+` the behaviour shown in the two attachments. Scope, evidence and
  Given/When/Then criteria are in `spec/spec-0012-interaction-polish.md`.
- **Frameless window:** `main.rs` now builds the viewport with
  `.with_decorations(false)`; the Rust-drawn tab strip is the only frame and
  starts a window drag (`ViewportCommand::StartDrag`) when dragged.
- **Mail & Calendar** removed from the Settings rail; no mail/calendar feature
  is implemented (FR-45).
- **Ollama AI assistant:** new `src/ollama.rs` adapter detects either the
  `ollama` CLI in `PATH` or a service at a network `host:port` (`OLLAMA_HOST`,
  default `127.0.0.1:11434`). It builds `/api/generate` and `/api/tags`
  requests with the standard library only, parses plain and chunked HTTP
  replies, auto-selects an installed model, and runs on a background thread so
  the window stays responsive. Settings → AI assistant shows the connection
  status, endpoint, model and a test question; "Search or ask" can ask the
  model and display the answer. Verified end-to-end against the local Ollama
  service (a real answer was returned).
- **Keyboard shortcuts:** new pure `src/shortcuts.rs` table covers the app menu
  (File/Edit/View/History/Window/Help) and
  <https://www.notion.com/help/keyboard-shortcuts>. `ui/app.rs` translates
  exact key combinations into `Command`s and consumes the events so they do not
  leak into text editors. Added undo/redo, duplicate page, copy link/name,
  zoom, full screen, back/forward, reload, theme toggle and markdown prefixes
  (`# `, `## `, `* `, `[] `, …). `F1` opens an in-app shortcut sheet.
- **Add-tab `+`:** the tab strip now keeps a list of tabs. `+` / Ctrl+T opens
  the "Open in new tab…" switcher from the attachments (search field, filter
  row, New chat / New page, Today / Past week page groups, live preview pane,
  footer hints `Ctrl+↵ / Ctrl+L / Shift+Ctrl+K`). Rows open in a new tab;
  Ctrl+W closes a tab, Ctrl+Shift+T reopens it, Ctrl+Tab cycles tabs.
- **Preferences window:** the close `×` is now a fixed top-right control in a
  rounded well (matching `reference/picture-15..29`) instead of sitting on the
  heading row. The rail gained glyphs and is wider; Appearance / Input options
  / Language & time rows now mirror the reference layout.
- Red: `tests/shortcuts.rs` (6 tests) and `tests/ollama.rs` (7 tests) were
  written first; green: both modules implemented. `cargo build` clean,
  `cargo test` green, and a fresh `--screenshot` compared with all 29
  reference pictures. A stale demo `workspace.json` from an earlier session
  was reset so the default view re-seeds the clean 5-page workspace.

### Added — spec-013-interaction-polish-and-modularity

- **Architecture answer** (`docs/adr/adr-004-modularization-decision.md` and
  `AGENTS.md`): the `tcg-matchmaker` worker tree is feature-first
  modularization (vertical slices), not DDD. The decision stays the pragmatic
  Modular Monolith of ADR-002: split a file when it holds more than one
  coherent responsibility, never by line count or one-struct-per-file; adopt
  feature-based `src/modules/<feature>/` only when a second bounded context
  appears. Applied with two contained extractions instead of a layer scaffold:
  `ui/switcher.rs` (one shared search / new-tab window — DRY) and
  `ui/page_icon.rs` (page-icon feature). `ui.rs` remains the small facade.
- **Bug — keyboard hijack:** `ui/app.rs` now only trusts a key as a shortcut
  when the window has keyboard focus, the pointer is over the window, and the
  event's modifiers agree with the frame's held modifiers (pure, tested
  `shortcuts::shortcut_context_ok`). Key events arriving after the pointer
  leaves the window, or with a stale `Ctrl`/`Alt` left over from a focus
  change, no longer turn ordinary typing into global commands.
- **Bug — sidebar overflow:** the sidebar page list is now a bounded vertical
  `ScrollArea`; the search box and the account / invite / customize group stay
  fixed when the list grows.
- **Compact top bar:** 36 px tab strip, no person/settings control (Settings
  lives in the sidebar), tighter breadcrumb row.
- **Shared search / new-tab window:** both opened states now use one renderer
  with a hint field, Today / Past week groups, a preview (highlight) pane, a
  footer of keyboard hints, and working **show/hide highlight pane** and
  **show/hide filters** toggles. `ION_OF_NOTES_SHOW=search|newtab` previews them.
- **Page actions:** the "..." control opens a searchable page-actions menu
  (Copy link, Duplicate, Move to Trash, Show/hide sidebar, …) with Appearance
  & layout (Default / Serif / Mono, Small text, Full width), Available offline
  / Lock page toggles and a Last edited footer. `ION_OF_NOTES_SHOW=pageactions`
  previews it.
- **Show / hide sidebar:** the tab-strip panel control (tooltip + `Ctrl+\\`)
  and the breadcrumb ">" control toggles it.
- **Block handles:** the "+" inserts a block **below** (Alt-click inserts
  **above**) and opens the block menu for the new block; the six-dot grip is
  now click-and-drag, reorders blocks to the hovered position, and opens a
  categorized Notion-style block menu (Suggested / Basic blocks / Media /
  Database / Advanced blocks / Inline / Embeds).
- **Customizable page icon:** clicking the large book icon opens an
  Emoji / Icons / Upload picker with a filter field, shuffle and Remove. The
  chosen icon is stored on the `Page` and rendered by one helper in the
  header, sidebar, breadcrumbs, tab strip and switcher preview. Segoe UI
  Symbol and Times New Roman were registered as fallback faces for the glyphs
  and the Serif font style. `ION_OF_NOTES_SHOW=iconpicker` previews it.
- Red: two tests in `tests/shortcuts.rs` were written first and observed
  failing; green: the pure guard and the UI wiring were implemented.
  `cargo build` clean, `cargo test` green (80 tests), and a fresh
  `--screenshot` was compared with all 29 reference pictures. A stale demo
  `workspace.json` was reset so the clean 5-page workspace re-seeds.

### Notes

- Visual design now follows the 29 reference pictures (dark theme, tab strip,
  sidebar, centered page column, and the Library / Share / Inbox / Settings
  opened states); see `docs/research/unknowns.md`.
- No code, assets, or text were taken from the original program (clean room).
- 78 tests pass (all in `tests/`, plus one end-to-end scenario); the red step
  for each spec was observed before implementation. `cargo build` and
  `cargo test` are clean and green, and `--screenshot` was compared by eye
  with the 29 reference pictures after each build.
