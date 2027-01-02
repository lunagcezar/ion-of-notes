# Review response (2026-11-12)

This document maps the external review findings (Kimi, ChatGPT, Claude) to the
work done in this cycle and to the items deliberately deferred. It is the
single place to check whether a finding was fixed, mitigated or planned.

See [current open findings](#current-open-findings) for the current status. Earlier dated assessments below describe their original checkouts and remain historical evidence.

## Current open findings

The R33 findings are tracked in the [R33 disposition](#r33-disposition); R32 and earlier rounds remain in their dated dispositions below. R33 closed the reproduced mutation-admission/response normalization/response-tombstone findings, durable E2EE pending conflict copies and MLS local recovery, successive-conflict normalization, typed conflict projection/copy capability, per-frame private draft reads, evidence validation and atomic run history, public evidence sanitization/whitespace gate, current-build physical Android edit/recovery/conflict validation, deterministic adapter sequence matrix, E2EE frame/accumulated-confirmation/large-subtree benchmarks and maintenance/worker/prolonged-outage recovery rehearsal. Residual items remain Windows native installation, the independent third-party cryptographic audit, full external rolling-migration and recovery rehearsals beyond the executed Restic/Docker/external/multi-node/Linux+Android checks, repeat of the historical manual Android interaction rows on a future release candidate beyond the current automated lifecycle/edit recovery protocols, and environments outside the recorded host. The raw R32 evidence bundle removed from the current tree remains in prior local commit history; rewriting that history requires explicit authorization.
**E2EE production status (spec 0670, clarified by spec 0691):** E2EE is
supported for production use by project decision with the README production
disclaimer and no absolute security guarantee; independent third-party
cryptographic audit and external recovery drills remain outstanding
verification items, not a deployment gate under that decision. Legacy
attachment and sync-log flows were retired by spec 0654. See the
[R18 evidence and remaining release requirements](review-response.md#r18-verification-and-release-decision)
for historical specs 617–636. Desktop titles and text blocks can be edited
through the encrypted API ([spec 0638](../spec/spec-0638-encrypted-desktop-editor.md));
MLS sharing is implemented across specs 0639–0643. The R19 findings are tracked
in the [R19 disposition](#r19-disposition) below.


Stable entry point for agents and operators (spec 520). The seventeenth deep
code review (specs 539-554) fixed the reproduced renewal-compensation,
unbounded-cleanup, workspace-cleanup-uncertainty and maintenance-discovery
findings plus deadline-test and gate-evidence issues; the sixteenth-review
projection-provenance, rejected-mutation, retention-cleanup, benchmark and
post-commit validation fixes and earlier fifteenth-review ownership, migration,
cursor and request-path work remain valid. The remaining limitations below are
explicit rather than implied by "complete".

| Area / finding | Status | Verification level | Evidence | Residual / next step |
| --- | --- | --- | --- | --- |
| R15-01 workspace lease after delayed ownership write | Fixed | Contention verified | Specs 505, 516, 519; delayed INSERT/UPDATE table-lock and deadline tests | Caller deadline covers SQL waits; commit-time validation rechecks returned lifetime |
| R15-02 worker claim/renew after delayed write | Fixed | Contention verified | Specs 506, 516, 519, 531; delayed claim/takeover/renewal and post-commit deadline tests | Timeout variants (`claim_with_timeout`/`renew_with_timeout`) added by spec 531; external operation idempotency still depends on delivery records |
| R15-03 old-writer publication timestamps | Fixed | Integration verified | Spec 507 schema v12 default/repair; old-writer insert/retention regression | Requires schema v12+; older image cannot restart on newer schema |
| R15-04 late legacy publication identity after eviction | Fixed | Integration + process-shaped verified | Specs 508, 518 schema v13 trigger; independent-connection interrupted publication test | Event already evicted *before* migration keeps documented at-least-once republish policy |
| R15-05 event cursor ahead of authoritative history | Fixed | Integration verified | Spec 509 PostgreSQL/in-memory reset, subscription reset/delivery, Ahead progress | Durable stream-generation id remains future alternative for restored histories |
| R15-06 complete clustered request path | Fixed | Integration + benchmark verified | Specs 510-511, 559-561, 565 revision/marker cache plus PostgreSQL, SQLite and cluster-harness page-marker deltas load only changed/removed pages and changed collaboration; all in-repo adapters implement markers; peer-invalidated reads use deltas with zero full loads; alternating typical p50/p95 and allocation measured in benchmark reruns | External custom adapters that opt out of marker methods still use one coherent snapshot fallback (tested regression); accepted complete reload on recovery/reset |
| R15-07 COPY staging duration/allocation trade-off | Fixed (baseline reuse) | Benchmark + phase breakdown | Specs 503, 513, 559-562, 564; copy-on-write and reparsed equal blocks matching the persisted baseline stage `NULL` JSON and PostgreSQL reuses existing rows (including non-canonical stored bytes); scoped page/block writes and SQLite page/full writes reuse stored JSON for unchanged blocks; genuinely changed/new blocks serialize once; large amplification rerun recorded | Truly changed or new blocks require one serialization when first stored |
| R15-08 CRDT full generation reconstruction | Fixed | Benchmark + convergence verified | Specs 504, 514, 559-566, 584; generation documents update in place under the existing client id without full-history copy, compact checkpoints bound retained history, stale clients receive generation resets, non-overlapping offline text merges in three ways, local title/property/block structure changes rebase into an additional generation update, overlapping conflicts record both copies, stale update generations are rejected and cluster peers replicate reset states; convergence/unicode/cluster/UI tests pass | Offline data-source row-register edits against a retired generation still rely on the checkpoint snapshot; row-register conflict merge remains future work |
| R15-09 retention cleanup index | Fixed | Integration + plan verified | Spec 512 schema v14 composite index and batched pending-safe prune | Cleanup timing/deleted-row metrics remain observability work |
| R15-10 subscription initialization hidden failure | Fixed | Integration verified | Spec 515 sequence lookup failure propagation and recovery test | Explicit historical replay remains through `subscribe_from` |
| R15-11 operational verification precision | Fixed in docs | Documentation + operational rehearsal | Specs 520, 523, 538, 558; last recorded Docker rolling rehearsal schema 6→16 (2026-12-27, commit `850af42`, PG 16.16, Redis 7.4.12, `target/rolling-migration/summary.json`); earlier 6→14 at `df73755` remains historical | Physical Android device verification completed in specs 0675, 0679 and 0680 |
| R15-12 obsolete review-round guidance | Fixed | Documentation + docs test | Spec 520 stable anchor; AGENTS/review-findings/wiki/index updated | Historical review sections remain dated evidence |
| R16-01 stale projection overwrites acknowledged collaboration mutation | Fixed | Integration + race verified | Specs 524, 525, 559, 561; coherent snapshot+markers, write-returned revisions, authoritative collaboration generation, stale-node/membership regressions and PostgreSQL/SQLite page-delta projection loading | Custom marker-opt-out adapters retain complete coherent snapshot fallback |
| R16-02 rejected membership mutation survives and becomes durable later | Fixed | Integration verified | Specs 526, 527, 528; candidate-state persistence, projection invalidation with fail-closed recovery, failure→read→unrelated-write→restart matrix | Recovery is enforced per node on its next clustered request; physical Android pending |
| R16-03 unbounded publication and maintenance identity cleanup | Fixed | Integration + contention verified | Specs 529, 530; ordinary publish deletes at most 64 expired identities, maintenance commits independent batches with admin budgets and pending protection | Sweep remains caller/startup driven; no built-in database timer |
| R16-04 clustered benchmark workload gaps | Fixed | Benchmark verified | Specs 532-535, 559-560; separated warm/cold/peer-invalidated/recovery workloads, incremental vs full-state CRDT, fixture/final-content/load-count assertions, >=20 samples with nearest-rank p95; clustered_small, clustered_typical and clustered_large plus large amplification reruns recorded | Larger clustered/amplification matrices remain opt-in tools rather than default gates |
| R16-05 post-commit ownership validation beyond deadline | Fixed | Integration + deterministic delay verified | Spec 531; bounded post-commit clock transaction, final deadline checks and durable cleanup for workspace and worker ownership | DNS resolution inside the PostgreSQL client remains outside statement timeout on some platforms |
| R17-01 timed-out renewal cleanup clears newer renewal | Fixed | Integration + contention + rolling rehearsal verified | Specs 539-541, 544, 558; schema v15 `renewal_revision` operation identity, full job/owner/generation/revision cleanup predicate, digest renewed-lease retention, delayed revision-1 timeout preserving revision-2 and overlapping/equal-expiry/reassignment matrices; schema 6→16 Docker rehearsal at `850af42` | Old writers omit the column and use the default 0 |
| R17-02 worker cleanup unbounded on row lock | Fixed | Integration + row-lock contention + benchmark verified | Specs 542, 544, 555; shared bounded cleanup contract (50 ms pool / 10 ms lock / 25 ms statement), classified `CleanupOutcome`, `OwnershipCleanupMetrics`, primary error preserved; worker claim/renew/release moved outside the shared server mutex; `worker_lock` waiter block dropped to 0.00 ms during a 76.10 ms contended renewal | Workspace mutations triggered by workers still use the existing workspace lease/guard path under the server lock; bounded cleanup protects compensation |
| R17-03 failed workspace acquisition leaves durable ownership | Fixed | Integration + restart recovery verified | Specs 543-544, 556; in-process and durable schema v16 `cluster_deferred_ownership_cleanups` bounded queue (max 64, deduplicated), public retry, pending/recovered metrics, TTL safeguard, lock-held acquisition recovery and restart regression | Durable row loss or cap overflow still falls back to lease TTL |
| R17-04 maintenance discovery and budgets unbounded | Fixed | Integration + scheduler verified | Specs 545-547, 557; deterministic keyset eligible-workspace pages, resumable cursor/progress, independent row/workspace/batch/deadline budgets, timeout-bounded discovery, 1 s startup budget, periodic background `ClusterMaintenance` task outside the server lock and adapter/scheduler regressions | Lexicographic cursor conservatively retries a workspace whose row budget was not exhausted; runs per server interval (default 60 s) |
| R17-05 deadline tests tolerate large overruns | Fixed | Integration + deterministic delay verified | Spec 548; separate late-rejection/cleanup/contention assertions and computed delay-plus-cleanup bounds | Scheduling margin remains for debug CI hosts; SQL row-lock state remains the primary contention evidence |
| R17-06 unexplained gate failure and committed whitespace | Fixed | Gate + docs tests verified | Spec 549; per-pass `target/gate-logs/` retention, full output and log path on failure, committed-range `check-whitespace` in quality/CI, merge-base docs test and trailing-whitespace fix | `git diff --check` covers tracked changes, not untracked files |
| R17 residual closure (shared-mutex coordination, process-local deferred cleanup, caller-only maintenance, no v15+ rolling rehearsal) | Fixed | Integration + benchmark + Docker rehearsal verified | Specs 555-558; worker lease coordination outside the shared server mutex, durable deferred cleanup schema v16, periodic resumable background maintenance, and recorded schema 6→16 Docker rolling rehearsal on 2026-12-27 at `850af42` (`target/rolling-migration/summary.json`) | Physical Android device verification completed in specs 0675, 0679 and 0680 |
| R15/R16 live performance residuals and documented fallback paths (alternating-node reloads, full-scope COPY serialization, CRDT history compaction, larger benchmark reruns) | Fixed | Integration + benchmark verified | Specs 559-566; PostgreSQL, SQLite and harness page-marker deltas (peer-invalidated reads zero full loads), content-aware baseline block JSON reuse across full/scoped/SQLite writes, in-place CRDT updates with checkpoint generation/reset protocol, stale-update rejection, stale-client offline text rebasing and rerun clustered/amplification/generation matrices recorded | External marker-opt-out adapters fall back to coherent snapshots; genuinely new/changed blocks serialize once; offline non-text edits against retired generations resolve to the checkpoint; larger matrices stay opt-in |
| Physical Android device verification | Fixed / runtime verified | Physical SM-X230 tablet evidence | Specs 0675, 0679 and 0680; evidence under `target/android/physical/` | Independent third-party cryptographic audit remains external |



## Sixth comprehensive review (`78005ad`)

| Finding | Status | Response | Evidence |
| ------- | ------ | -------- | -------- |
| R6-01: SQLite backup omits externally stored media | Fixed | Bundle snapshots the database together with its completed upload bodies and validates both during restore; the production backup profile now emits complete bundles | [Spec 381](../spec/spec-0381-complete-workspace-backup.md), [Spec 410](../spec/spec-0410-production-backup-and-compose-rehearsal.md), `tests/release.rs`, `scripts/smoke_backup_restore.py` |
| R6-02: Concurrent SQLite initialization can return `SQLITE_BUSY` | Fixed | Bounded journal setup retry and one SQLite write transaction for schema and legacy migrations | [Spec 380](../spec/spec-0380-concurrent-sqlite-initialization.md), `tests/shared_limits.rs` |
| R6-03: SQLite restore lacks application validation | Fixed | Read-only verification checks compatible schema and application data. Recovery publishes verified content through exclusive staging | [Spec 382](../spec/spec-0382-application-aware-restore.md), `tests/release.rs` |
| R6-04: Desktop video I/O blocks the rendering thread | Fixed | Background video workers preserve page and session ownership, reject duplicate operations and participate in close coordination | [Spec 385](../spec/spec-0385-asynchronous-media-operations.md), `tests/remote.rs` |
| R6-05: Temporary video storage lacks isolation and retention | Fixed | Profile-private staging with separate session ownership, immediate discard before handoff and bounded 24-hour cleanup | [Spec 388](../spec/spec-0388-private-media-staging.md), `tests/media.rs` |
| R6-06: Desktop reconstructs server-owned video upload metadata | Fixed | The server returns the persisted upload record, and the desktop projects it without generating timestamps or ownership fields | [Spec 387](../spec/spec-0387-authoritative-video-upload-metadata.md), `tests/media.rs`, `tests/client.rs` |
| R6-07: Credential migration silently leaves the old token file | Fixed | Separate read-only resolution and migration, atomically replace private metadata, and surface incomplete migration or logout cleanup | [Spec 384](../spec/spec-0384-credential-migration-recovery.md), `tests/credentials.rs` |
| R6-08: Benchmark comparison can overlook missing scenarios | Fixed | Structured comparison separates coverage, compatibility and latency; missing scenarios fail, new scenarios need baseline classification and incompatible or inconclusive artifacts do not pass | [Spec 391](../spec/spec-0391-benchmark-comparison-completeness.md), `tests/bench_compare.rs` |
| R6-09: Video renders cloned rows and repeats dialog styling with untranslated errors | Fixed | Borrow visible rows, reuse shared floating dialog and card components, translate video feedback, and track locale changes in incremental builds | [Spec 389](../spec/spec-0389-shared-localized-video-viewer.md), [Spec 432](../spec/spec-0432-incremental-locale-catalogs.md), `tests/ui.rs`, `tests/i18n.rs` |
| R6-10: Desktop video bypasses the typed client boundary | Fixed | Video workers use `Client::download_video` and adapters provide bounded binary transport with typed errors; detached remote workers are created in the composition root and the UI boundary is guarded | [Spec 386](../spec/spec-0386-typed-binary-media-client.md), [Spec 393](../spec/spec-0393-behavioral-client-ui-boundaries.md), `tests/remote.rs`, `tests/architecture.rs` |
| Review §8.3: recovery and media errors collapse failure phases | Fixed | Backup/restore errors retain operation, phase, category and source; media staging retains its failed phase and I/O kind | [Spec 394](../spec/spec-0394-contextual-application-errors.md), `tests/release.rs`, `tests/media.rs` |
| R6-11/R6-12: readiness vocabulary and document status drift | Fixed | Shared readiness levels distinguish build, integration, runtime and operational verification; spec index covers every file and rejects stale plan/component text | [Spec 395](../spec/spec-0395-documentation-consistency.md), `tests/docs.rs` |
| Review §9.2: Android editor runtime and release evidence | Emulator editor and network smoke verified | OpenGL ES restored rendering after the first frame. Touch, virtual keys, resume, durable reopen and live display changes passed. The authenticated client received a peer edit after the server restarted | [Spec 434](../spec/spec-0434-android-editor-runtime.md), [Spec 435](../spec/spec-0435-document-touch-scrolling.md), [Spec 436](../spec/spec-0436-android-network-runtime.md), [Android release readiness](operations/android-release-readiness.md) |
| Review §9.3: multi-node consistency and operational ownership | Runtime and operational rehearsal verified | ADR-023 defines authoritative revisions, shared content, event distribution, fenced workers and cross-node auth consistency; production PostgreSQL shared adapters and startup wiring (spec 472) passed the independent two-container rehearsal (spec 473) and cross-version v6→v7 rolling migration rehearsal (spec 474) | [ADR-023](adr/adr-023-multi-node-consistency.md), [Multi-node guide](operations/multi-node.md), [Specs 401-408](../spec/spec-0408-multi-node-operations.md), [Spec 472](../spec/spec-0472-production-shared-cluster-adapters.md), [Spec 473](../spec/spec-0473-independent-multi-node-container-rehearsal.md), [Spec 474](../spec/spec-0474-rolling-migration-rehearsal.md), `tests/cluster.rs`, `tests/multi_node_postgres/`, `scripts/powershell/smoke-multi-node.ps1`, `scripts/powershell/smoke-rolling-migration.ps1` |
| Complete Docker recovery rehearsal (review §9.1) | Operationally verified | Fresh-volume restore recovered both accounts and media after the source volume was removed. A second backup captured an edit after recovery | [Spec 383](../spec/spec-0383-docker-disaster-recovery.md), `scripts/smoke_backup_restore.py` |

## Seventh comprehensive review (R7-01 through R7-13)

| Finding | Status | Response | Evidence |
| ------- | ------ | -------- | -------- |
| R7-01: Container uploads written outside `/data` | Fixed | Image and Compose declare `/data`; startup/readiness validate writable upload storage and container recreation preserves media | [Spec 409](../spec/spec-0409-container-upload-persistence.md), `scripts/smoke_upload_persistence.py`, `tests/deployment.rs`, `tests/web.rs` |
| R7-02: Production backup profile and Compose drift | Fixed | Complete database+media bundle backup profile, Compose-rendered config validation and fresh-volume restore rehearsal | [Spec 410](../spec/spec-0410-production-backup-and-compose-rehearsal.md), `scripts/smoke_backup_restore.py`, `tests/deployment.rs` |
| R7-03: Upload limits do not support real media | Fixed | Binary upload routes bypass JSON limits/lossy decoding with shared 50 MiB video and 5 MB image/attachment caps and route-specific body limits | [Spec 411](../spec/spec-0411-real-sized-video-upload-limits.md), `tests/media.rs`, `tests/remote.rs`, `tests/web.rs`, `tests/limits.rs` |
| R7-04: Local Play panics on new session identity | Fixed | Unified desktop UUID session IDs, removed playback `expect`, added fresh local Play regression | [Spec 412](../spec/spec-0412-local-video-playback-session-identity.md), `tests/ui.rs` |
| R7-05: Clustered reload/events/CRDT are not fail-closed or convergent | Fixed | Fallible state/event sync returns 503, retries queued events, resyncs on reset, routes WS CRDT through lease/reload/commit, applies remote CRDT updates to preserved documents and closes revoked sockets | [Spec 413](../spec/spec-0413-cluster-fail-closed-crdt.md), `tests/cluster.rs`, `tests/crdt.rs` |
| R7-06: Deployment validation disconnected from adapters | Fixed | Pure backend resolver derives selection from mode, compiled features, `--database` and URLs; conflicts/unavailable adapters fail closed; serve uses only resolved adapters | [Spec 414](../spec/spec-0414-deployment-adapter-validation.md), `tests/cluster.rs` |
| R7-07: Close-flush UI test is timing-dependent | Fixed | Controlled store/catalog channels and bounded polling replace wall-clock deadline; repeated run verified | [Spec 415](../spec/spec-0415-deterministic-close-flush-test.md), `tests/ui.rs` |
| R7-08: Image assets bypass page authorization | Fixed | Assets carry owning page; projections and media GET enforce page read access; upload binds destination; legacy unowned assets are owner-only | [Spec 416](../spec/spec-0416-page-scoped-image-assets.md), `tests/authorization.rs` |
| R7-09: Credential fallback lies about migration and leaks temp files | Fixed | Write outcomes distinguish native/fallback/disabled; only native migration clears metadata and reports Completed; fallback path reported; crash-left temp files swept | [Spec 417](../spec/spec-0417-credential-fallback-honesty.md), `tests/credentials.rs` |
| R7-10: Account mutations block the egui thread and UI leaks transport generics | Fixed | Password change/reset and registration run on background jobs with typed results, duplicate prevention and session ownership; UI transport generics removed; semantic boundary guard added | [Spec 418](../spec/spec-0418-async-account-mutations-boundary.md), `tests/remote.rs`, `tests/architecture.rs` |
| R7-11: Benchmark comparison ignores environment and bytes | Fixed | Environment class mismatches require explicit approval; per-scenario bytes budget/regression; real-commit environment baseline; matching runner-image CI cache/bootstrap | [Spec 419](../spec/spec-0419-environment-aware-benchmarks.md), `tests/bench_compare.rs`, `.github/workflows/performance.yml`, `perf/baseline.json` |
| R7-12: Architecture/documentation inventories disagree | Fixed | AGENTS module tree generated from filesystem, canonical work status, dynamic ADR range through ADR-023 and Android capability table parity | [Spec 420](../spec/spec-0420-architecture-documentation-inventory.md), `tests/docs.rs`, `tests/android.rs`, `tests/architecture.rs` |
| R7-13: Workspace bundle has no completion marker or private ACL | Fixed | Synced `COMMITTED` marker written/published last and validated on restore; private Unix/Windows permissions on bundle/restore roots/files; authenticity documented as integrity-only | [Spec 421](../spec/spec-0421-bundle-publication-hardening.md), `tests/release.rs`, `docs/security/persistence-integrity.md` |

## 0. 2026-11-24 review convergence (Kimi + ChatGPT)

| Finding | Status | Response | Evidence |
| ------- | ------ | -------- | -------- |
| Nested block/comment/database/view resources bypassed page shares | fixed | `server::authorization` resolves the owning page and applies read/write access | spec-115, `tests/authorization.rs` |
| `/api/workspace`, `/api/pages`, search, sync and v1 returned every page | fixed | principal-aware projection and filtered lists | spec-115 |
| CRDT REST/WebSocket did not authorize the page | fixed | read/write checks before sync/update; backlog and live messages filtered | spec-115, `tests/authorization.rs` |
| Webhook secrets and deliveries visible to members | fixed | routes owner-only; list uses `WebhookSubscriptionDto` without the token | spec-115, `tests/web.rs` |
| Export exposed the whole workspace to any reader | fixed | owner-only v1/v2 export | spec-115 |
| `X-Forwarded-For` bypassed login throttling | fixed | trusted-proxy check (loopback or `ION_OF_NOTES_TRUSTED_PROXIES`) | spec-116, `docs/security/security-hardening.md` |
| Hardcoded `owner-token` reachable on a network bind | mitigated | unauthenticated non-loopback bind is refused unless explicitly overridden | spec-116, `tests/web.rs` |
| Default owner password compiled into release | mitigated | development default is debug-only | spec-116 |
| Session token in the WebSocket query string | mitigated | remote client sends `Authorization`; query fallback kept for old clients/tests | spec-116 |
| 500 leaked task internals | fixed | generic body plus `tracing::error` | spec-116 |
| Dummy hash could fall back to an empty string | fixed | constant Argon2id PHC hash | spec-116 |
| Rate-limiter maps grew without bound | fixed | purge at a bound; new keys denied while full | spec-116 |
| Shared limiter failed open | fixed | local contingency limiter on storage error | spec-116 |
| Login workspace budget charged twice | fixed | `check_login` charges IP + account + workspace once | spec-116, `tests/security.rs` |
| Session file kept permissive modes | fixed (Unix) | `set_permissions(0600)` before rewriting | spec-116 |
| JSON corruption was overwritten with a seed | fixed | only `NotFound` seeds; errors propagate; desktop opens read-only in memory | spec-116, `tests/store.rs` |
| Copy-over fallback could truncate the live file | fixed | sibling backup + rename; failure restores the backup | spec-116 |
| Webhook DNS rebinding | fixed | validated addresses pinned in a custom ureq resolver | spec-116, `tests/webhooks.rs` |
| Webhook persistence errors swallowed | fixed | `persist_collab_logged` | spec-116 |
| Sync log and delivery history unbounded | fixed | `MAX_CHANGES`, `MAX_WEBHOOK_DELIVERIES` | spec-116 |
| SQLite rewrote all positions on every edit | fixed | refresh only on create/delete/reorder | spec-116 |
| O(N²) initial search index | fixed | one page map per dirty pass | spec-116, `tests/model.rs` |
| Excerpt offset used bytes as characters | fixed | byte-to-char conversion | spec-116 |
| Rendering marked the search cache dirty | fixed | `page_mut_untracked` in the renderer | spec-116 |
| Focused text field cloned the workspace every frame | fixed | snapshot only when a text/key event arrives | spec-116, `tests/ui.rs` |
| Block fingerprint hashed all text; selection was a Vec | fixed | cheap metadata fingerprint and `HashSet` | spec-116 |
| String-prefix connection identity | fixed | `ConnectionKind` | spec-116 |
| Offline awareness lost while disconnected | fixed | one-entry pending cursor flushed on reconnect (spec-122) | `tests/remote.rs` |
| Multi-line remote caret used a first-line width | fixed | galley row geometry and per-row selection (spec-123) | `tests/ui.rs` |
| Observability stopped at request/webhook counters | fixed | pages, blocks, members, version, sync, request-log gauges (spec-124) | `tests/web.rs` |
| No randomized invariant coverage | fixed | deterministic mixed-mutation fuzz test (spec-125) | `tests/model.rs` |
| No concurrent latency baseline | fixed | opt-in 8-thread read/write p50/p95 harness (spec-126) | `tests/load.rs` |
| PowerShell-free quality gate | fixed | Markdown checks run in `tests/docs.rs` and `scripts/bash/quality.sh` needs no pwsh (spec-128) | `tests/docs.rs` |
| Concurrent SQLite instances could fail on startup/count | fixed | busy timeout, bounded schema retry and a four-connection count test (spec-129) | `tests/shared_limits.rs` |
| No tagged binaries | fixed | `v*` tag workflow builds Linux server and Windows desktop/server archives (spec-130) | `.github/workflows/release.yml` |
| Block anchors for inline comments | fixed | anchors validate at the API/model layer (spec-131); the page panel renders threads and creates a whole-block anchor (spec-136) | `tests/comments.rs`, `tests/ui.rs` |
| Remote UI blocked on CRUD | fixed | create/delete/invite/share/version restore run on the worker (spec-132) | `tests/remote.rs` |
| Page writes rewrote every block | fixed | `workspace_blocks` rows; single-block writes use `persist_block` and legacy pages migrate (spec-133) | `tests/sqlite_store.rs` |
| CRDT only covered text | fixed | server registers plus desktop seeding/projection/planning (spec-134, spec-135) | `tests/crdt.rs`, `tests/ui_crdt.rs` |
| SQLite-only persistence / rate limits | fixed | optional `PostgresStore` and `RedisRateLimitStore` behind features/env (spec-137) | `tests/postgres_store.rs`, `tests/redis_limits.rs` |
| Webhook network I/O under the global mutex | fixed | events queue in the outbox; the worker sends outside the lock (spec-117) | `tests/webhooks.rs` |
| Database view pagination after loading every row | fixed | index selection + `PageWindow`; only the requested slice is cloned (spec-118) | `tests/model.rs`, `tests/pagination.rs` |
| Renderer still visits every block; height tree absent | fixed | Fenwick height index renders only the visible window (spec-119) | `tests/ui.rs`, screenshot |
| Hand-written loopback HTTP parser and three HTTP layers | fixed | shared auth seam, bounded parser (spec-120) and `serve_on` now uses Axum (spec-121) | `tests/server.rs`, `tests/contract.rs` |
| Windows session-file ACL | fixed | explicit current-user DACL through `windows-sys` (spec-127) | `tests/remote.rs` |

The security items above are enforced server-side. The desktop UI is not an
authorization boundary.

### 1.1 Second audit and latency review (2026-11-25)

| Finding | Status | Response | Evidence |
| ------- | ------ | -------- | -------- |
| View move skipped destination authorization | fixed | destination data source resolves (404) and needs write access (spec-138) | `tests/moves.rs`, `tests/views.rs` |
| Database move skipped destination authorization | fixed | destination page must exist and be writable (spec-138) | `tests/moves.rs` |
| Uploads had no creator/page and stored no content | fixed | `created_by`/`page_id`, creator checks, declared-length validation and atomic body storage (spec-138) | `tests/moves.rs`, `tests/comments.rs` |
| Corrupt collaboration JSON was replaced by a seed | fixed | only `NotFound` seeds; other errors propagate and the file is preserved (spec-139) | `tests/collab_store.rs` |
| Webhook persistence errors were only logged | fixed | non-durable outbox blocks sends until a persist succeeds (spec-139) | `tests/webhooks.rs` |
| Retention could drop a pending delivery | fixed | only completed records are pruned; new work is refused instead (spec-139) | `tests/webhooks.rs` |
| Stale sync cursor was not signalled | fixed | `oldest_seq` + `reset_required` on REST and WebSocket ready (spec-139) | `tests/collab.rs`, `tests/realtime.rs` |
| Lagged WebSocket was ignored | fixed | server sends `resync` and closes; the client resets its cursor (spec-139) | `tests/realtime.rs` |
| Delete events invisible after the page vanished | fixed | visibility resolves from shares, not the page tree (spec-139) | `tests/moves.rs` |
| Awareness identity could be spoofed | fixed | session identity overwrites the payload; page/block/index validated (spec-140) | `tests/remote.rs` |
| Awareness filtering dropped whole batches | fixed | entries are filtered individually (spec-140) | `src/server/web/websocket.rs` |
| SSRF gaps for mapped IPv6/CGNAT | fixed | IPv4 normalization plus the special ranges (spec-140) | `tests/webhooks.rs` |
| WebSocket bypassed rate limiting | fixed | 120 messages per 10 s per connection (spec-140) | `tests/realtime.rs` |
| Typing sent the whole CRDT document and persisted per key | fixed | transaction-only update; local mode commits through the debounced REST write (spec-141) | `tests/ui_crdt.rs` |
| Structural scan on every text edit | fixed | sync only on structural commands (spec-141) | `tests/ui_crdt.rs` |
| Undo cloned the workspace on every key | fixed | one snapshot per 0.8 s typing burst (spec-141) | `tests/ui.rs` |
| Emoji picker rebuilt the UI behind it | superseded | normal background restored; the picker is warmed in batches and the font stack is optimized (spec-156) | `tests/ui.rs`, screenshot |
| Snapshot cache invalidated on every write | fixed | version-keyed cache only (spec-141) | `tests/web.rs` |
| Projection cloned the whole workspace | fixed | builds from authorized resources only (spec-141) | `tests/web.rs`, `tests/authorization.rs` |
| Writes recorded the owner as actor | fixed | request actor context from the session (spec-142) | `tests/authorization.rs`, `tests/comments.rs` |
| Session-store failure looked like a bad token | fixed | 503 `service_unavailable` (spec-142) | `tests/web.rs` |
| Authorization/projection ran under the workspace lock | fixed | rules shared by `ReadView`; v1 and the heavy v2 GETs project after unlock from a snapshot published by writes (spec-143, spec-150, spec-151) | `tests/authorization.rs`, `tests/web.rs` |
| Block lookup scanned every page | fixed | block→page index with verified fallback (spec-144) | `tests/model.rs` |
| Session looked up in the store per request | fixed | 30 s bounded cache with logout invalidation (spec-145) | `tests/auth.rs` |
| Undo cloned the workspace per typing burst | fixed | page patches for text frames, snapshots for structure (spec-146) | `tests/ui.rs` |
| Sidebar painted every expanded page | fixed | flat rows limited to the clip rect (spec-147) | `tests/ui.rs` |
| WebSocket session token in the query string | fixed | single-use 30 s ticket; header still preferred (spec-148) | `tests/realtime.rs` |
| Releases had no checksums | fixed | `SHA256SUMS` job after both platforms (spec-149) | `tests/deployment.rs` |

### 1.2 Third review (Kimi + ChatGPT, 2026-11-25)

| Finding | Status | Response | Evidence |
| ------- | ------ | -------- | -------- |
| Registration could claim an invited email without proof | fixed | single-use invite token, hashed, 7-day expiry, owner-issued (spec-155) | `tests/auth.rs` |
| Production proxy not trusted, collapsing login buckets | fixed | Caddy fixed `172.30.0.2` and `ION_OF_NOTES_TRUSTED_PROXIES` in Compose (spec-155) | `tests/deployment.rs` |
| Uploads had no quota or garbage collection | fixed | 2 MiB/file, 1 GiB/workspace, 64 pending, expired/orphan GC, metrics (spec-155) | `tests/comments.rs` |
| Uploads were not binary-safe | fixed | adapter keeps raw `body_bytes`; send reads bytes (spec-155) | `tests/web.rs` |
| Remote client accepted plaintext HTTP/WSS | fixed | HTTPS/WSS outside loopback enforced before login/connect (spec-155) | `tests/remote.rs` |
| WebSocket size limit applied after allocation | fixed | 1 MiB message/frame limits on the upgrade, 120 s idle close (spec-155) | `tests/realtime.rs` |
| Ticket not bound to the workspace | fixed | redemption checks the ticket's workspace (spec-155) | `tests/realtime.rs` |
| Mutex poisoning ignored | fixed | `lock_or_log` logs and counts, metric exposed (spec-155) | `/metrics` |
| Webhooks blocked a Tokio worker | fixed | sends run on `spawn_blocking` (spec-155) | `tests/webhooks.rs` |
| CRDT sync/update ran synchronously on the socket task | fixed | `spawn_blocking` around sync/update (spec-155) | `tests/crdt.rs` |
| Browser search fired per keystroke, stale saves, no cursor/tree | fixed | 300 ms debounce + abort, local text update, cursor loop, recursive blocks (spec-155) | `tests/web.rs` |
| Awareness broadcasts full list | deferred | delta/coalescing tracked in `docs/engineering/performance-roadmap.md` | roadmap |
| Snapshot publication clones the workspace | accepted | writes pay the clone; reads are lock-free; incremental `Arc` copy-on-write tracked | roadmap |
| Single writer and per-process realtime | accepted | documented long-term items | ADR-016, roadmap |
| Large server/UI files | deferred | split by responsibility when touched | `docs/engineering/refactoring-roadmap.md` |

Still open and tracked in `docs/engineering/performance-roadmap.md`: awareness deltas, the
incremental snapshot publication, the single-writer mutex, a scheduled
performance gate and the large-file splits. Spec 348 subsequently added email verification and reset tokens. Production multi-node operation was completed later in specs 472-473.

## 1. Implemented in this cycle

| Area | Finding | Response | Spec | Evidence |
| ---- | ------- | -------- | ---- | -------- |
| Auth boundary | v1 routes were unauthenticated on a production-capable server | v1 now requires a session token when `AuthStore::requires_auth()` is true; `/health` stays public; local `NoAuthStore` remains in-process | spec-073 | `tests/security.rs` |
| Static token | `owner-token` was registered even with a real auth store | The demo owner connection is only registered for `NoAuthStore`; a real store cannot authenticate with `owner-token` | spec-073 | `tests/security.rs` |
| Remote v1 | The remote client did not attach its token to v1 | `Client::call` adds the bearer header when a token is configured | spec-073 | `tests/security.rs` |
| Login limits | One global login bucket allowed lockout and no per-account protection | Dedicated per-client and per-account login limiter with a workspace cap | spec-073 | `tests/security.rs` |
| Memory growth | Request log and session connections grew without bound | Request log cap; sessions resolved from the auth store instead of retained connections | spec-073 | `tests/security.rs` |
| Session file | Write-then-chmod race on Unix | File is opened with `0600` before writing; Windows limitation documented | spec-073 | `tests/remote.rs` (`cfg(unix)`) |
| Timeouts | No request timeout in the Axum adapter | 30-second `TimeoutLayer` | spec-073 | `src/server/web/mod.rs` |
| Owner password | Development password could be used silently in production | Startup fails unless an env/file password is set; `ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD=1` is the explicit development override | spec-073 | `tests/security.rs` |
| Login timing | Unknown email returned early without hashing | Dummy Argon2id verification before the same `401` | spec-073 | `src/server/services/auth.rs` |
| Persistence | Workspace and collaboration snapshots could commit separately | `SnapshotStore` port; SQLite writes both rows in one transaction; failed writes reload the durable state | spec-074 | `tests/persistence.rs` |
| Webhook SSRF | Any HTTPS URL was accepted, including private/link-local targets | Creation-time private-host policy plus delivery-time DNS resolution guard; development override for loopback | spec-075 | `tests/webhooks.rs` |
| Authorization | Sessions received all capabilities and page shares were not enforced | Role-derived capabilities; direct/general page share checks; owner-only management routes; v1 and v2 page checks | spec-076 | `tests/authorization.rs` |

## 2. Partially addressed

| Finding | What is done | What remains |
| ------- | ------------ | ------------ |
| Principal-aware authorization | Direct and nested resources, projections, CRDT/WebSocket, webhooks and export are enforced (spec-115) | Client-side hiding and page-level-only grant granularity |
| Session storage | Session tokens are hashed at rest; the remote session file is private on Unix and has an owner-only DACL on Windows (spec-127) | OS credential-store/keychain integration would be a further hardening step |
| Webhook egress | Private hosts are rejected and the validated DNS answer is pinned | An operator egress allowlist is still recommended |
| Documentation | Security, authorization, persistence, performance and review response are documented | Architecture/API status text still needs a full reconciliation pass |

## 2.4 2026-12-01 comment audit (Kimi + ChatGPT)

| Finding | Status | Response | Evidence |
| ------- | ------ | -------- | -------- |
| v2 resolve/read/mute/reaction/edit were not persisted | fixed | `CommentStateInput` and `PATCH /api/v2/comments/{id}/state`; the UI calls it for every action | spec-182, `tests/comments.rs` |
| Comment writes blocked the remote UI thread | fixed | worker create/update/delete/upload with optimistic rows and rollback | spec-182, `src/ui/apply/comments.rs` |
| Two comment models rendered two sources | mitigated | one projection merges legacy page rows and v2 page/anchor rows; new page comments are v2 | spec-182 |
| Author and reaction identity used a display name | fixed | `CommentDisplayName::User`; reactions keyed by the authenticated member id | spec-182, `tests/comments.rs` |
| Attachment-only comment was rejected by the frontend | fixed | text or attachment gates the page and inline handlers | spec-182, `tests/comments.rs` |
| Four comment projections ran per frame | fixed | one cached `PageCommentProjection` per page/data revision | spec-182, `tests/ui.rs` |
| Discussion grouping and reply ordering were linear/quadratic | fixed | discussion index, parent map and per-thread sets | spec-182 |
| Highlight layout was `O(text × marks)` | fixed | interval sweep with a no-marks fast path | spec-182 |
| Excerpt copied the whole block twice | fixed | single pass limited to 80 characters | spec-182 |
| Nested blocks had no tree order | fixed | recursive block index | spec-182, `tests/ui.rs` |
| Sidebar and picker filters rebuilt every frame | fixed | `SidebarCache`, emoji-row cache and icon-index cache | spec-182 |
| Local mode built CRDT updates with no remote target | fixed | `remote.is_remote()` is checked first | spec-182 |
| Commands cloned whole text payloads | fixed | `mem::replace` moves the command out of the queue | spec-182 |
| Containers, headers, avatars, CTAs and labels were duplicated | fixed | `surface_frame`, `panel_header`, `avatar`, `picker_cell`, `primary_button`, `secondary_button`; duplicate label/wrapper removed | spec-182 |
| Comment layout numbers were hardcoded | fixed | semantic `COMMENT_*` / `DISCUSSION_*` constants | spec-182 |
| Anchor rebasing after text edits | fixed | `TextEdit` + half-open range mapping on client, server page/block/CRDT paths | spec-183, `tests/model.rs`, `tests/comments.rs` |
| Local persistence on a background thread | fixed | bounded background store worker with queue-overflow fallback, flush and failure metric | spec-183, `tests/persistence.rs` |
| Per-block undo patches | fixed | focused block capture plus `UndoEntry::Block`; page/workspace snapshots stay for structural edits | spec-183, `tests/ui.rs` |

## 3. Deferred with a documented plan

| Finding | Why deferred | Where it is tracked |
| ------- | ------------ | ------------------- |
| Shared browser realtime tickets | Browser WebSocket tickets remain node-local; use sticky routing or Authorization-header clients/reconnects across nodes. | [Multi-node guide](operations/multi-node.md) |

## 4. Review scope and limitations

The reviews were static: none of the reviewers built the project, ran the test
suite or performed a live penetration test. The findings above were verified
with targeted regression tests in this repository; the security review is still
not a substitute for an independent audit.

The most valuable next step is a focused security review of the auth, session,
webhook and authorization paths after these changes, followed by the nested
resource authorization slice.










## Follow-up review work (specs 222–245)

| Review area | Verification and current status |
| ----------- | ------------------------------- |
| Persistence ordering and recovery | Specs 222–225 cover queue order, durability barriers, restart recovery and workspace transitions. Spec 242 brings collaboration-only writes into the queue. See [Persistence integrity](security/persistence-integrity.md) and [collaboration store tests](../tests/collab_store.rs). |
| Desktop session lifecycle | Specs 226–228 isolate local profiles, protect credential entry and reporting, and move connection lifecycle to the desktop session controller. See [desktop composition tests](../tests/app.rs) and [remote session tests](../tests/remote.rs). |
| UI state and commands | Specs 229–233 cover search request identity, typed feature commands, borrowed projections, sidebar decomposition and account actions. |
| UI consistency and accessibility | Specs 234–239 cover design tokens, controls, dialogs, form fields, navigational labels and accessible Library disclosure. See [desktop UI tests](../tests/ui.rs). |
| Error handling and architecture enforcement | Specs 240 and 243 cover partial save acknowledgment, visible save errors and targeted [architecture tests](../tests/architecture.rs). |
| Performance | Spec 241 bounds recent-page text and removes catalog rewrites after ordinary page edits. Spec 246 shares page data, the block lookup and history bodies across queued revisions. See the measured cost in the [performance roadmap](engineering/performance-roadmap.md). |
| Localization | Spec 244 translates desktop Server status at render time and checks its keys. Other UI surfaces with literal English remain candidates for incremental migration. |
| Documentation | Spec 245 updates the current architecture, evidence and baselines. The [refactoring roadmap](engineering/refactoring-roadmap.md) records remaining work. |

### Security verification matrix

| Boundary | Exercised behavior | Evidence |
| -------- | ------------------ | -------- |
| Remote request authentication | Configured auth requires a bearer credential for protected routes. The local no-auth mode has its own coverage. | [Security integration suite](../tests/security.rs) |
| Resource authorization | Member and guest page shares, nested resource ownership, projected reads and owner-only workspace replacement. | [Authorization integration suite](../tests/authorization.rs) |
| Desktop session storage | Saved session round-trip, Unix ownership permissions, corruption reporting and redaction. | [Remote client integration suite](../tests/remote.rs) |
| Webhook outbound boundary | Private destination and resolution rejection, worker delivery and durable outbox behavior. | [Webhook integration suite](../tests/webhooks.rs) |
| Persistence | Corrupt collaboration data is preserved, and collaboration saves on the worker cannot advance a workspace durability revision. | [Collaboration store integration suite](../tests/collab_store.rs) |

The matrix records repository coverage. Host permissions, TLS deployment and
backup restores remain operational checks.

## Second desktop review (specs 247–259)

| Finding | Response | Verification |
| ------- | -------- | ------------ |
| R-01 interrupted transition | Checkpoint the selected workspace before replacing the active file. | Process interruption and reopen in [persistence tests](../tests/persistence.rs). |
| R-02 remote close | Recompute and dispatch pending edits after earlier completions. Close waits for acknowledgments. | Gated remote write followed by a second edit and a fresh read in [remote tests](../tests/remote.rs). |
| R-03 local durability | Observe the local write barrier, retain failed edits and provide ordered retry. | Failed close, recovery and successful close in [desktop UI tests](../tests/ui.rs). |
| R-04 backpressure | Preserve unadmitted editor diffs and defer reload while edits are pending. | Saturated queue admission and ordering in [persistence tests](../tests/persistence.rs). |
| R-05 and R-06 directory | Use the remote worker, retain the cached result and distinguish loading, failure and a successful empty list. | Delayed response and failed request followed by retry in [remote tests](../tests/remote.rs). |
| R-07 catalog ownership | Publish and transition the local catalog through the desktop session. | Real-file publication in [application tests](../tests/app.rs). |
| R-08 architectural enforcement | Verify locked editing through a real frame and protect the shared widget and catalog seams. | [Architecture tests](../tests/architecture.rs) and [desktop UI tests](../tests/ui.rs). |
| R-09 session ownership | Detach superseded connection requests and identify imports and cover jobs by editor session. | Delayed endpoint replacement in [remote tests](../tests/remote.rs). |
| R-10 mutation and memory | Measure the first and later writes and count retained allocation for snapshots and history. | [Performance baseline](engineering/performance-roadmap.md). |
| R-11 shared accessibility and visual coverage | Test tab semantics, keyboard activation and clear-field focus. Exercise a viewport matrix and capture native PNG fixtures. | [UI tests](../tests/ui.rs), [layout matrix](../tests/visual_matrix.rs) and [native capture](../tests/screenshot.rs). |

The synchronous administrative transition remains an explicit durability
boundary. The benchmarks identify first mutation of a very large page and
history serialization as remaining performance costs. The interaction
matrix covers the reviewed control paths and can be expanded as keyboard
behavior is added to other composite menus.

## Eighth comprehensive review (R8-01 through R8-13)

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R8-01 | Publication retry lost the unpublished suffix, and pending events were not durable across restart | Fixed | [Spec 422](../spec/spec-0422-ordered-cluster-publication-retry.md), [Spec 428](../spec/spec-0428-durable-cluster-publication.md) | `tests/cluster.rs` ordered retry, restart delivery and acknowledgment tests | External PostgreSQL/Redis multi-node runtime rehearsal completed in spec 473. |
| R8-02 | Cluster consumer advanced its cursor before required event effects succeeded | Fixed | [Spec 423](../spec/spec-0423-cluster-event-acknowledgment.md) | `tests/cluster.rs` failed-effect retry and applied-prefix replay regressions | External cluster runtime gate completed in spec 473. |
| R8-03 | Interrupted authoritative reset recovery could acknowledge a reset before reload/resync completed | Fixed | [Spec 424](../spec/spec-0424-cluster-reset-recovery.md) | `tests/cluster.rs` interrupted reset and later-event replay tests | External cluster runtime gate completed in spec 473. |
| R8-04 | Concurrent SQLite writer crash test could time out without identifying the failed child phase | Fixed | [Spec 425](../spec/spec-0425-concurrent-writer-coordination.md) | `tests/crash_recovery.rs` shared write rounds, child diagnostics and integrity checks | Process crash tests remain opt-in on constrained runners. |
| R8-05 | Split revision/publication acceptance and uncertain mutation outcomes could duplicate writes | Fixed | [Spec 427](../spec/spec-0427-authoritative-cluster-revision.md), [Spec 428](../spec/spec-0428-durable-cluster-publication.md), [Spec 429](../spec/spec-0429-cluster-mutation-reconciliation.md) | `tests/cluster.rs` revision mirror repair, durable publication and idempotency reconciliation tests; optional PostgreSQL outcome tests | Live PostgreSQL reconciliation is opt-in and requires a disposable database. |
| R8-06 | Bounded cluster catch-up did not report applied versus observed progress | Fixed | [Spec 426](../spec/spec-0426-bounded-cluster-event-catch-up.md) | `tests/cluster.rs` bounded pull and projection catch-up request tests | Multi-page replay still advances one bounded pull at a time. |
| R8-07 | Video ranges read the full object under the server lock | Fixed | [Spec 465](../spec/spec-0465-bounded-video-range-reads.md) | `tests/web.rs` bounded/blocking content-store fixture and concurrent workspace request; `tests/cluster.rs` local range | Streaming/chunked download API beyond bounded range responses remains future work. |
| R8-08 | Password completion consults a later draft | Fixed | [Spec 418](../spec/spec-0418-async-account-mutations-boundary.md), [Spec 464](../spec/spec-0464-immutable-account-and-departure.md) | `tests/remote.rs` submitted value vs later draft regression | Disjoint account controller remains a UI organization follow-up. |
| R8-09 | Close discards the account result receiver | Fixed | [Spec 418](../spec/spec-0418-async-account-mutations-boundary.md), [Spec 464](../spec/spec-0464-immutable-account-and-departure.md) | `tests/remote.rs` close waits for pending account operation | Explicit disconnect/logout keeps intentional result abandonment for session replacement. |
| R8-10 | CI cache key covers fewer dimensions than the comparator | Reassessed: fail-closed environment check | [Spec 419](../spec/spec-0419-environment-aware-benchmarks.md), [Spec 467](../spec/spec-0467-review-ledger-and-operational-reassessment.md) | Comparator validates schema/profile/OS/CPU/threads/fixture; cache key is runner-image family and mismatch requires explicit `refresh_baseline` bootstrap | Runner image hardware changes need a deliberate baseline refresh; no silent stale comparison. |
| R8-11 | Account operation ownership spans several UI modules | Fixed | [Spec 418](../spec/spec-0418-async-account-mutations-boundary.md), [Spec 464](../spec/spec-0464-immutable-account-and-departure.md), [Spec 468](../spec/spec-0468-account-operation-controller-and-settings-localization.md) | One `AccountOperations` controller owns immutable submissions, session identity, duplicate prevention, completion policy and departure state; rendering uses `AccountOperationView` and pending controls have localized accessible status | Explicit disconnect/logout keeps intentional session-replacement result discard. |
| R8-12 | Process interruption during restore needs behavioral coverage | Verified at publication boundary | [Spec 421](../spec/spec-0421-bundle-publication-hardening.md), [Spec 467](../spec/spec-0467-review-ledger-and-operational-reassessment.md) | `tests/release.rs` marker-required source validation, exclusive staging, existing interrupted destination refusal/preservation | Process-kill during an external copy is represented by incomplete staging/destination boundaries rather than a live OS kill test. |
| R8-13 | Recovery status overstated | Updated | [Spec 456](../spec/spec-0456-documentation-audit.md), [Spec 467](../spec/spec-0467-review-ledger-and-operational-reassessment.md) | Review ledger, readiness gates and ledger completeness test | Operational verification gates remain explicitly pending where evidence is absent. |
| Additional work | Cluster coordination ownership, typed recovery failures, incremental locale catalogs and runtime evidence gaps | Fixed | [Spec 430](../spec/spec-0430-cluster-coordination-services.md), [Spec 431](../spec/spec-0431-typed-cluster-recovery-failures.md), [Spec 432](../spec/spec-0432-incremental-locale-catalogs.md), [Spec 433](../spec/spec-0433-native-video-viewer-capture.md), [Spec 434](../spec/spec-0434-android-editor-runtime.md), [Spec 435](../spec/spec-0435-document-touch-scrolling.md), [Spec 436](../spec/spec-0436-android-network-runtime.md) | `tests/architecture.rs`, `tests/cluster.rs`, `tests/i18n.rs`, `tests/crdt.rs`, `tests/screenshot.rs`, `tests/visual_matrix.rs` and Android emulator evidence | Android physical-device, IME and accessibility checks remain pending; multi-node adapters and container rehearsal completed in specs 472-473. |

## Ninth comprehensive review (R9-01 through R9-07)

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R9-01 | CRDT reseeding reused client ids and dropped history after REST resets | Fixed | [Spec 437](../spec/spec-0437-crdt-seed-generation.md) | `tests/crdt.rs` reseed convergence and two-node seed collision regressions; `tests/cluster.rs` | Existing JSON/SQLite CRDT documents still seed lazily per page. |
| R9-02 | Collaboration document writes bypassed cluster transactions and cross-node invalidation | Fixed | [Spec 438](../spec/spec-0438-cluster-collaboration-writes.md) | `tests/cluster.rs` cross-node roster/profile/removal revocation; `tests/auth.rs`, `tests/sqlite_store.rs` | Production external cluster adapters and rehearsal completed in specs 472-473. |
| R9-03 | WebSocket CRDT authorization checked stale local state before cluster reload | Fixed | [Spec 439](../spec/spec-0439-cluster-websocket-authorization.md) | `tests/cluster.rs` revoked-share WebSocket sync/update regression; `tests/crdt.rs`, `tests/realtime.rs` | Awareness broadcast visibility still follows the single-node hub contract inside a cluster. |
| R9-04 | Binary uploads buffered up to 50 MiB before authentication/rate limits and copied payloads | Fixed | [Spec 440](../spec/spec-0440-pre-auth-upload-buffering.md) | `tests/web.rs` pre-body rejection and authenticated round trips; `tests/media.rs`, `tests/limits.rs` | Multipart uploads are not part of the current binary transport contract. |
| R9-05 | Local-desktop backend resolution silently ignored the declared SQLite backend | Fixed | [Spec 441](../spec/spec-0441-local-desktop-backend-choice.md) | `tests/cluster.rs` resolver matrix; `tests/deployment.rs`, `tests/cli.rs` | Legacy no-mode startup intentionally preserves historical JSON/SQLite selection. |
| R9-06 | Account and Notifications settings contained hardcoded English copy | Fixed | [Spec 442](../spec/spec-0442-settings-localization.md) | `tests/i18n.rs` catalog/literal guard; `tests/ui.rs` layout regression | Other settings pages remain incremental localization candidates. |
| R9-07 | Review-response ledgers stopped at R7 and status documents drifted | Fixed | [Spec 443](../spec/spec-0443-eighth-review-ledger.md) | `tests/docs.rs` R8/R9 ledger, spec-index status and latest-range checks; this document | Historical review sections remain dated records. |

## Tenth comprehensive review (R10-01 through R10-05)

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R10-01 | Yrs text ranges used character counts as UTF-8 byte offsets for reseeding and desktop edits | Fixed | [Spec 444](../spec/spec-0444-crdt-unicode-offsets.md) | `tests/crdt.rs` non-ASCII/emoji REST reseed convergence; `tests/ui_crdt.rs` Unicode insert/replace/delete projection | Very large single-document interactions still follow Yrs's in-memory model. |
| R10-02 | A paused node replayed a remote REST Change snapshot and later CrdtUpdate out of order; lazy seeds reused generation client ids | Original regression covered, see R12 | [Spec 445](../spec/spec-0445-cluster-change-replay-order.md) | `tests/cluster.rs` paused catch-up Change+CrdtUpdate state-vector and baseline-client convergence; `tests/crdt.rs` lazy/generation client-id separation | Clients reconnecting with a stale pre-generation CRDT document should reload the page rather than merge indefinitely offline state. |
| R10-03 | WebSocket CRDT updates skipped the UpdateContent capability required by HTTP | Fixed | [Spec 446](../spec/spec-0446-websocket-crdt-capability.md) | `tests/realtime.rs` Guest Edit-share rejection over HTTP/WS and Member success; `tests/cluster.rs` WS lease/revocation regressions | ReadContent/UpdateContent are role-level; per-page grants remain the second gate. |
| R10-04 | Background digest, browser-push cleanup and webhook writers bypassed workspace leases/reload and digest/push workers lacked fencing | Fixed | [Spec 447](../spec/spec-0447-cluster-background-writers.md) | `tests/cluster.rs` stale-node digest claim preserves concurrent removal/share and single delivery; worker lease owner/release assertions; failed removal keeps auth session | External PostgreSQL/Redis cluster deployment remains an opt-in operational gate. |
| R10-05 | Settings switches exposed raw English accessible names and descriptions were translated twice | Fixed | [Spec 448](../spec/spec-0448-settings-switch-accessibility.md) | `tests/visual_matrix.rs` localized switch labels in en/pt-BR/eo; `tests/i18n.rs` single-boundary source-key catalog tests | Other composite controls should keep accessible labels localized as they are added. |

## Eleventh comprehensive review (R11-01 through R11-05)

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R11-01 | A peer dropped CRDT history when a remote REST change carried no reseed update because the origin never seeded the page | Original regression covered, see R12 | [Spec 450](../spec/spec-0450-remote-missing-reseed-fallback.md) | `tests/cluster.rs` origin-without-document REST PATCH and full Replace baseline-client convergence | Clients holding stale pre-generation documents still reload the page rather than merging indefinitely offline state. |
| R11-02 | Independent cluster reset reseeds reused deterministic client ids with HashMap-ordered map deletion operations | Fixed | [Spec 451](../spec/spec-0451-deterministic-cluster-reset-reseed.md) | `tests/cluster.rs` rich two-node event-log reset state-vector/baseline convergence and divergent-history id separation | Reset coordination remains snapshot-based across nodes rather than a single broadcast replacement. |
| R11-03 | Existing WebSockets retained Member capabilities after demotion to Guest | Fixed | [Spec 452](../spec/spec-0452-websocket-capability-refresh.md) | `tests/realtime.rs` live Member-to-Guest demotion over an existing socket rejects CRDT update and HTTP write | Existing sockets stay open for permitted read/comment traffic after demotion. |
| R11-04 | Clustered manual webhook retry nested a second workspace lease and silently skipped retries | Original regression covered, see R12 | [Spec 453](../spec/spec-0453-webhook-retry-nested-lease.md) | `tests/cluster.rs` clustered POST retry updates response and durable delivery timestamp | Direct standalone callers still use the background guard. |
| R11-05 | Auth deletion failure after roster removal left an unrecoverable orphan account | Original regression covered, see R12 | [Spec 454](../spec/spec-0454-orphan-auth-account-recovery.md) | `tests/auth.rs` fail-once delete_account, old-session denial, re-invite reconciliation and login | Operators still see the original 500 to retry cleanup if reconciliation is never used. |

## Twelfth review

At `d8b1099`, 799 default tests passed. Separate temporary probes failed in
five scenarios covering two defects. They used the shared in-memory cluster
fixture and were removed after review. No production cluster was exercised.
[Spec 456](../spec/spec-0456-documentation-audit.md) records the findings only.

| Finding | Observation | Evidence | Spec | Disposition |
| --- | --- | --- | --- | --- |
| R12-01 | A REST origin without a CRDT document and a seeded peer can duplicate text after the next CRDT edit. | Reproduced in immediate replay, delayed replay and the peer projection | [Spec 461](../spec/spec-0461-authoritative-collaborative-generations.md) | Fixed: immediate/delayed replay, returning-client, peer-edit and third-node regressions pass |
| R12-02 | The peer's next accepted edit saved duplicated text to the shared test store. | Reproduced by reloading through WorkspaceStore | [Spec 461](../spec/spec-0461-authoritative-collaborative-generations.md) | Fixed: authoritative stored document state is shared and the subsequent peer edit persists exact text |
| R12-03 | Manual webhook retry returned 200 after a simulated failed snapshot write. The stored schedule was unchanged. | Reproduced in the cluster fixture | [Spec 462](../spec/spec-0462-webhook-retry-persistence-outcomes.md) | Fixed: typed retry outcome, explicit 503 on failed/unconfirmed persistence and durable reconciliation |
| R12-04 | Local replacement and lazy initialization can construct distinct histories. | Design analysis of R12-01/02 | [Spec 461](../spec/spec-0461-authoritative-collaborative-generations.md), [ADR-025](adr/adr-025-authoritative-collaborative-generations.md) | Decided and implemented: persisted authoritative Yrs document generation with atomic cluster commits |
| R12-05 | Roster commit, account reassignment and old-session cleanup can fail separately. | Inspection of server/people.rs | [Spec 463](../spec/spec-0463-recoverable-membership-accounts.md) | Fixed: durable membership recovery records, idempotent reconciliation, deferred retry and restart regressions |
| R12-06 | Reconnection can use the edited form instead of the submitted password. | Inspection of ui/apply/server.rs | [Spec 464](../spec/spec-0464-immutable-account-and-departure.md) | Fixed: immutable job submission, draft clearing and captured reconnect-body regression |
| R12-07 | Close drops the account result receiver while a mutation may still finish remotely. | Inspection of ui/transition/mod.rs | [Spec 464](../spec/spec-0464-immutable-account-and-departure.md) | Fixed: close waits for the pending account operation and drains its result |
| R12-08 | Video range responses read the full object under the workspace guard. | Inspection of server/web/http.rs | [Spec 465](../spec/spec-0465-bounded-video-range-reads.md) | Fixed: bounded content-store range reads with lock release, blocking-task I/O and byte-count/lock-contention fixture |
| R12-09 | Generation fingerprinting traverses and sorts document data. | Inspection of server/crdt.rs | [Spec 466](../spec/spec-0466-recovery-outcomes-and-generation-benchmarks.md) | Measured: opt-in scenario matrix and allocation growth recorded in `docs/engineering/performance-roadmap.md`; no optimization before baseline |
| R12-10 | Local reseed fallback obscures which recovery path ran. | Architecture review | [Spec 466](../spec/spec-0466-recovery-outcomes-and-generation-benchmarks.md) | Fixed: typed ReseedOutcome decisions, recovery counters/latency metrics and Prometheus exposition |
| R12-11 | The earlier ledger reused R8-07 and omitted R8-08 through R8-13. | Compared with the original review | [Spec 467](../spec/spec-0467-review-ledger-and-operational-reassessment.md) | Fixed: distinct original IDs, separate spec links, automated completeness checks and R8-10/R8-12 reassessment |

## Thirteenth comprehensive review (R13-01 through R13-10)

Reviewed commit `f0e11bb`. All ten findings were addressed with numbered specs
and regression coverage; the four reproduced PostgreSQL defects now fail
closed at the durable boundary and the previously missing external-gate
configuration ambiguity is explicit.

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R13-01 | Concurrent PostgreSQL writers could acknowledge mutations that were subsequently lost when a lease expired | Fixed | [Spec 475](../spec/spec-0475-durable-postgres-write-fencing.md) | `ClusterWriteContext` carries lease token and expected revisions; PostgreSQL validates inside the accepting transaction; stale writes rejected before documents, CRDT, outcome or publication; lock-delayed server test preserves every acknowledged page | Multi-node production deployment should stay gated until operators use the new write-fencing build; v6 images do not participate in fenced writes |
| R13-02 | PostgreSQL snapshot reads could combine metadata and rows/history from different commits | Fixed | [Spec 476](../spec/spec-0476-consistent-postgres-snapshots.md) | Repeatable-read transactions for workspace/collab; `load_cluster_snapshot` combines both; blocked-reader test proves one committed snapshot | Read-heavy caches still derive from snapshots by design |
| R13-03 | Worker lease generation could be reused after release | Fixed | [Spec 477](../spec/spec-0477-worker-generations.md) | Released rows retain generation with empty owner; stale release/renew and delayed takeover tests pass | Worker result idempotency still depends on consumers checking generation |
| R13-04 | Workspace lease acquisition could succeed after its timeout expired | Fixed | [Spec 478](../spec/spec-0478-lease-deadlines-and-database-time.md) | Bounded pool checkout, try-advisory-lock polling, post-block deadline checks and timeout fixture with held advisory lock | Very long database operations outside acquisition still rely on transaction validation |
| R13-05 | PostgreSQL lease ownership relied on individual node clocks | Fixed | [Spec 478](../spec/spec-0478-lease-deadlines-and-database-time.md) | Lease/worker expiry and fencing checks use PostgreSQL `clock_timestamp()`; synthetic caller time test proves DB authority | Cross-host wall-clock comparison remains unnecessary by design |
| R13-06 | PostgreSQL mutations rewrote every page and block | Fixed | [Spec 483](../spec/spec-0483-incremental-postgres-pages.md) | `write_all_pages` diffs desired rows and upserts/deletes only changed pages/blocks; timestamp fixture observes untouched rows | Full write-amplification benchmark matrix remains an operational performance follow-up |
| R13-07 | PostgreSQL event subscriptions silently skipped retained-history gaps | Fixed | [Spec 480](../spec/spec-0480-subscription-reset-semantics.md) | `ClusterSubscriptionEvent::ResetRequired` delivered on gap; capacity-eviction subscription test passes | Live subscribers must handle reset by reloading state |
| R13-08 | Clustered application initialization ran before coordination was installed | Fixed | [Spec 479](../spec/spec-0479-concurrent-cluster-initialization.md) | Transactional advisory-locked `initialize_or_load_snapshot`; four-thread concurrent empty-database test converges on one snapshot | Owner account seeding still follows the snapshot initialization step |
| R13-09 | PostgreSQL integration tests could silently pass without exercising PostgreSQL | Fixed | [Spec 482](../spec/spec-0482-required-external-integration-gates.md) | Shared opt-in resolver emits explicit skip or fails when `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS`/`REDIS` is set; CI/smoke set both | Optional local default gate still skips external services by design |
| R13-10 | Publication deduplication was bounded by event retention | Fixed | [Spec 481](../spec/spec-0481-durable-publication-identities.md) | Schema v8 `cluster_event_publications` survives event eviction; retry returns original sequence without new event; test passes | Identity table grows with publication count and has no retention policy yet |

Follow-up verification after R12: [Spec 469](../spec/spec-0469-media-range-benchmark.md) records bounded media range seeking/allocation measurements, [Spec 470](../spec/spec-0470-independent-multi-node-verification-plan.md) records the independent multi-node operational verification plan, [Spec 471](../spec/spec-0471-external-smoke-and-operational-verification.md) records passing external PostgreSQL/Redis, Docker backup/restore and Android emulator smoke runs, and [Spec 472](../spec/spec-0472-production-shared-cluster-adapters.md) / [Spec 473](../spec/spec-0473-independent-multi-node-container-rehearsal.md) record production PostgreSQL shared adapters, multi-node startup wiring and the passing independent two-container rehearsal; [Spec 474](../spec/spec-0474-rolling-migration-rehearsal.md) records backward-compatible schema v7 and the passing cross-version v6→v7 rolling migration rehearsal. The thirteenth-review corrections are specs 475-484. Also see the [distributed correctness skill](../.agents/skills/distributed-systems-correctness/SKILL.md) and [study guide](technical-study-guide.md#16-distributed-correctness-lessons-thirteenth-review).

## Fourteenth comprehensive review (R14-01 through R14-12)

Reviewed commit `02a2494`. All twelve findings were addressed with numbered
specs and regression coverage. The reproduced findings are fixed at their
durable boundaries; the inventory finding (R14-09) is fixed for ordinary
page/block edits and structural page diffs with measured evidence, while full
explicit workspace replacements now stage rows and diff server-side (spec
503), and CRDT replacements encode only changed content (spec 504); physical
Android device checks remain the only documented verification follow-up. The Docker rolling-migration rehearsal
was rerun after the follow-up fixes (schema 6→11, commit `959b471`, PostgreSQL
16.16, Redis 7.4.12) and passed including retained and post-migration legacy
publication recovery and an actively blocked old-schema write rolled back
during replacement.

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R14-01 | Schema v8 migration left pending legacy publications permanently blocked until their event rows were evicted | Fixed | [Spec 485](../spec/spec-0485-legacy-publication-identity-recovery.md), [Spec 496](../spec/spec-0496-rolling-migration-labels-and-publication-recovery.md) | Schema v9 backfills retained publication identities; publisher discovers legacy retained events at runtime; server request path acknowledges pending rows without a new sequence; explicit republish-once policy for already-evicted legacy pending events; Rust + Docker rehearsal scenarios pass | An evicted legacy event before migration cannot be distinguished from an undelivered one; documented at-least-once policy |
| R14-02 | Startup could load a workspace assembled from different committed revisions | Fixed | [Spec 486](../spec/spec-0486-coherent-startup-snapshots.md) | `initialize_or_load_snapshot` separates advisory-lock seeding from a fresh repeatable-read snapshot; blocked-writer active-mutation test proves one coherent workspace/collaboration pair | Administrative SQL bypassing the store contract is outside the guarantee |
| R14-03 | Two concurrent writes with the same valid lease and expected revisions could both succeed | Fixed | [Spec 487](../spec/spec-0487-atomic-same-lease-revisions.md) | Workspace and collaboration revision rows locked `FOR UPDATE` in fixed order before expected-revision validation; concurrent workspace and collaboration-only writers serialize, loser returns PermissionDenied and leaves no publication/outcome | CRDT-only fenced writes still rely on lease serialization, not revision-row lock |
| R14-04 | Workspace lease acquisition could return an already-expired lease after waiting on the lease row | Fixed | [Spec 488](../spec/spec-0488-lease-expiry-after-lock.md) | Database time read after the lease-row `FOR UPDATE`; held-row past TTL test returns a lease with positive remaining lifetime and usable `commit_lease` | TTL can still expire downstream; transaction fence rejects late use |
| R14-05 | Worker renewal/claim could revive expired ownership after a row-lock wait | Fixed | [Spec 489](../spec/spec-0489-worker-expiry-after-lock.md) | Claim/renew lock the ownership row then read DB time; blocked renewal returns `None`, blocked claim returns fresh-expiry generation; old generations inert | Callers still must check renewal before applying background results |
| R14-06 | Row-lock contention could exceed the requested lease acquisition deadline | Fixed | [Spec 490](../spec/spec-0490-acquisition-deadline-bounds.md) | Transaction-local `lock_timeout`/`statement_timeout` from remaining budget; row-lock timeout arrives near 100 ms budget; pool factory receives remaining budget; bounded cleanup | DNS resolution inside client library can exceed connect timeout on some platforms |
| R14-07 | Remote close/disconnect tests failed intermittently because frame time advanced faster than network completion | Fixed | [Spec 491](../spec/spec-0491-deterministic-remote-departure-clock.md) | Test clock advances only explicitly; near/past-deadline and repeated close/disconnect tests pass; `DeparturePendingReason` diagnostics exposed from existing readiness checks | Loopback/kittest, not packaged desktop against production TLS; physical Android checks remain |
| R14-08 | Subscription reset test depended on producer/consumer speed | Fixed | [Spec 492](../spec/spec-0492-deterministic-subscription-reset-tests.md) | `subscribe_from` explicit cursor models paused consumer; gapped cursor reset/resume and current-cursor no-reset tests deterministic | Only PostgreSQL adapter exposes explicit-cursor testing; in-memory adapter relies on live subscribe |
| R14-09 | Incremental PostgreSQL persistence still scanned and serialized the whole workspace | Fixed for page/block, structural and snapshot staging; measured | [Spec 493](../spec/spec-0493-scoped-postgres-cluster-writes.md), [Spec 495](../spec/spec-0495-postgres-amplification-benchmarks.md), [Spec 499](../spec/spec-0499-structural-page-diff-persistence.md), [Spec 500](../spec/spec-0500-postgres-persistence-followups.md), [Spec 503](../spec/spec-0503-postgres-bulk-snapshot-staging.md) | Explicit `ClusterWriteScope` page/block paths update only affected rows; structural edits diff copy-on-write page handles into changed/removed page IDs; history writes validate metadata + cached SHA-256 without transferring/parsing all snapshots; full snapshots stage desired rows via POSTGRES COPY and diff server-side without transferring existing JSON, with byte-compatible borrowed block serialization and batched block upserts (spec 503) | Full explicit workspace replacements still serialize the desired workspace into staging rows; the server normally resolves replacements to page diffs; CRDT history compaction remains out of scope |
| R14-10 | Publication identity retention was unbounded in PostgreSQL and memory | Fixed with policy | [Spec 494](../spec/spec-0494-publication-identity-retention.md), [Spec 500](../spec/spec-0500-postgres-persistence-followups.md), [ADR-026](adr/adr-026-publication-identity-retention.md) | Schema v10 adds `recorded_at_ms`; 7-day configurable horizon; PostgreSQL pruning protects pending rows and a proactive startup/maintenance sweep prunes expired identities for dormant workspaces; in-memory bounded by time and count; retention tests pass | Sweep runs at startup and maintenance entry points rather than a database timer; horizon must exceed outbox retry policy |
| R14-11 | Rolling migration labels and artifact names were hard-coded to obsolete schema versions | Fixed | [Spec 496](../spec/spec-0496-rolling-migration-labels-and-publication-recovery.md), [Spec 501](../spec/spec-0501-blocked-write-rolling-rehearsal.md) | Script derives previous/current schema from source, uses derived labels/summary fields, rehearses legacy and late publication recovery through HTTP, guards obsolete labels, and replaces a node while an old-schema write is actively blocked on a database row lock (rolled back, confirmed state preserved); Docker rehearsal passed schema 6→11 | Fixture injects pending SQL and kills the old node while blocked rather than modeling an OS-level network partition; Rust tests cover same durable transitions |
| R14-12 | Recent specs lacked design/verification detail and were delivered in one combined commit | Fixed for subsequent work | [Spec 497](../spec/spec-0497-distributed-skill-fourteenth-lessons.md), [Spec 498](../spec/spec-0498-fourteenth-review-ledger-and-docs.md) | Specs 485-504 include reproduced sequences, acceptance criteria, alternatives, tests, verification commands and residual limits; each spec committed separately; skills/study guide updated | Historical specs 475-484 retain their original combined history and are clarified by the review ledger rather than rewritten |

### Fifteenth comprehensive review (R15-01 through R15-12)

Reviewed commit `10b86ea`. Specs 505-519 implement fixes and measurements;
specs 520-523 reconcile documentation, skills, study material and compatibility
windows without changing the historical fourteenth-review sections above.

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R15-01 | Delayed ownership INSERT/UPDATE could return an expired workspace lease | Fixed | [Spec 505](../spec/spec-0505-usable-workspace-lease-lifetime.md), [Spec 516](../spec/spec-0516-shared-ownership-contract.md), [Spec 519](../spec/spec-0519-contention-deadline-matrix.md) | Expiry calculated in SQL with execution-time database clock and `RETURNING`; post-commit authoritative lifetime validation with cleanup/retry; delayed insert/update, blocked deadline, existing-row preservation and immediate fenced-mutation tests | Long commit waits are rechecked post-commit; retry requires remaining deadline budget |
| R15-02 | Worker claim could return expired ownership after delayed insert/update; renewal could revive expired ownership | Fixed | [Spec 506](../spec/spec-0506-usable-worker-ownership.md), [Spec 516](../spec/spec-0516-shared-ownership-contract.md), [Spec 531](../spec/spec-0531-deadline-bounded-post-commit-validation.md) | Claim expiry in INSERT/UPDATE; renewal UPDATE rechecks expiry at execution time; post-commit validation; delayed claim/takeover/renewal and expired takeover tests; caller timeout variants added by spec 531 | External operation idempotency still depends on delivery records |
| R15-03 | Schema-v8 writers created zero-timestamp identities immediately eligible for pruning | Fixed | [Spec 507](../spec/spec-0507-publication-identity-timestamps.md) | Schema v12 column default uses `clock_timestamp()` and repairs zero rows; old-writer insert + eviction + retry returns sequence 1; pending protection test | Old image cannot restart once newer schema is installed; rolling order must replace old nodes |
| R15-04 | Late legacy publication could lose identity after event eviction before retry | Fixed | [Spec 508](../spec/spec-0508-late-legacy-publication-identity.md), [Spec 518](../spec/spec-0518-mixed-version-publication-rehearsal.md) | Schema v13 trigger on `cluster_events` INSERT registers identity with `ON CONFLICT DO NOTHING`; eviction/retry and independent-connection interrupted publication rehearsal preserve sequence 1 | Events evicted before migration retain at-least-once republish-once policy |
| R15-05 | Cursor ahead of authoritative sequence appeared current | Fixed | [Spec 509](../spec/spec-0509-event-cursor-ahead-recovery.md) | PostgreSQL/in-memory resume reset when `since > latest`; subscription reset then delivery; `ClusterEventProgress::Ahead`; empty-history cursor test | Durable stream generation id remains future work for restored histories |
| R15-06 | Ordinary clustered request reloaded complete snapshot every time | Partially fixed (single-node reuse) | [Spec 510](../spec/spec-0510-clustered-request-benchmark.md), [Spec 511](../spec/spec-0511-revision-aware-projection-reuse.md) | Lightweight revisions+markers; projection cache reused across reads/writes/events; typical sequential 357->58 ms and ~30 MB->0.8 MB alloc; alternating p95 2.96 s->0.44 s | Alternating nodes still load complete snapshot on revision change; incremental affected-document loading future |
| R15-07 | COPY staging improved allocation but increased full-replace duration | Investigated; kept allocation win | [Spec 513](../spec/spec-0513-copy-staging-tradeoff.md) | Debug large breakdown: block serialize+COPY ~94% of write; tiny schema temp-index change immaterial; documented keep decision | Full explicit staging still serializes desired blocks; cached/binary serialization future |
| R15-08 | CRDT generation reconstruction still expensive; long-lived workloads unmeasured | Measured; delta replacement retained | [Spec 504](../spec/spec-0504-crdt-delta-replacement.md), [Spec 514](../spec/spec-0514-crdt-long-lived-workloads.md) | Long-lived 16-round p50 4.41 ms; returning-client 3.3 KB diff; four clients converge; nested/property and deleted-history baselines recorded | Single 5,000-block copy ~0.9 s/78 MB debug; compaction affects stale-client semantics and remains separate decision |
| R15-09 | Publication identity cleanup lacked age index | Fixed | [Spec 512](../spec/spec-0512-retention-index-batched-cleanup.md) | Schema v14 `(workspace_id, recorded_at_ms)` index; 1,000-row batched pending-safe prune loop; 1,500-row regression and EXPLAIN index check | Cleanup timing/deleted-row metrics and scheduling remain observability work |
| R15-10 | Subscription initialization hid `latest_seq` failure as cursor 0 | Fixed | [Spec 515](../spec/spec-0515-subscription-init-error.md) | `subscribe` propagates `latest_seq` error; table-unavailable recovery test | Explicit historical replay remains `subscribe_from` |
| R15-11 | Operational verification wording overstated coverage | Fixed in docs | [Spec 520](../spec/spec-0520-fifteenth-review-ledger-and-docs.md), [Spec 523](../spec/spec-0523-compatibility-and-verification-windows.md), [Spec 538](../spec/spec-0538-sixteenth-review-ledger-and-operational-evidence.md) | Current-open-findings status/levels; schema 12-14 integration coverage separated; schema 6→14 Docker rolling rehearsal recorded 2026-12-27 at `df73755` (`target/review16-77547382/summary.json`) | Physical Android pending |
| R15-12 | Standing agent instructions pointed to obsolete twelfth review | Fixed | [Spec 520](../spec/spec-0520-fifteenth-review-ledger-and-docs.md) | Stable `#current-open-findings` anchor; AGENTS/review-findings/wiki/index updated; docs tests pass | Historical review sections preserved as dated evidence |

Fifteenth-review reference material: [Spec 510](../spec/spec-0510-clustered-request-benchmark.md) and [Spec 511](../spec/spec-0511-revision-aware-projection-reuse.md) record clustered request measurements/projection reuse; [Spec 512](../spec/spec-0512-retention-index-batched-cleanup.md), [Spec 513](../spec/spec-0513-copy-staging-tradeoff.md) and [Spec 514](../spec/spec-0514-crdt-long-lived-workloads.md) record storage/CRDT evidence; [Spec 520](../spec/spec-0520-fifteenth-review-ledger-and-docs.md), [Spec 521](../spec/spec-0521-skills-fifteenth-lessons.md), [Spec 522](../spec/spec-0522-study-guide-fifteenth-lessons.md) and [Spec 523](../spec/spec-0523-compatibility-and-verification-windows.md) record documentation, skills, study material and compatibility boundaries.

### Sixteenth comprehensive review (R16-01 through R16-05)

Reviewed commit `df73755`. Specs 524-535 implement the fixes and benchmark
corrections; specs 536-538 record skills, study material, the review ledger and
operational evidence. The Docker rolling migration rehearsal was rerun on
2026-12-27 at commit `df73755` (PostgreSQL 16.16, Redis 7.4.12) and passed
schema 6→14, including legacy/late publication recovery, mixed-version
content/CRDT, blocked-write rollback during replacement and the old-image
schema guard (`target/review16-77547382/summary.json`; build artifact ignored by
git).

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R16-01 | Projection cache could pair an older snapshot with newer markers, allowing a stale node's unrelated write to overwrite an acknowledged membership mutation | Fixed | [Spec 524](../spec/spec-0524-coherent-projection-snapshot.md), [Spec 525](../spec/spec-0525-advance-collaboration-generation.md) | `load_cluster_projection` reads snapshot+markers in one repeatable-read transaction; fenced writes return committed revisions; every persistent collaboration mutation advances the authoritative generation; PostgreSQL rejects same-version divergent collaboration metadata; concurrent peer-commit and stale-write regressions pass | Alternating nodes still reload the complete coherent snapshot once per switch |
| R16-02 | Failed collaboration persistence left mutated live state in memory that a later unrelated write could make durable | Fixed | [Spec 526](../spec/spec-0526-candidate-collaboration-persistence.md), [Spec 527](../spec/spec-0527-mandatory-projection-recovery.md), [Spec 528](../spec/spec-0528-cross-path-recovery-regression-matrix.md) | Candidate-state persistence for membership/sharing/invitation/auth/webhook/outbox paths; failed or uncertain persistence invalidates the projection and requires coherent recovery or 503; full failure→read→unrelated-write→restart matrix across six paths plus PostgreSQL cross-node/restart matrix | Recovery flag is process-local and rechecked on the next clustered request |
| R16-03 | Ordinary publication deleted 3,500 expired identities in one statement; maintenance prune looped batches inside one transaction with no caller budget | Fixed | [Spec 529](../spec/spec-0529-bounded-on-publish-identity-cleanup.md), [Spec 530](../spec/spec-0530-independent-maintenance-prune-batches.md) | On-publish cleanup limited to 64 pending-aware identities; maintenance prune commits each batch independently with per-workspace and all-workspace admin budgets; bounded-backlog, independent-commit row-lock and pending-protection regressions pass | Cleanup remains caller/startup sweep driven rather than scheduled by the database |
| R16-04 | Clustered benchmark mixed warm/cold reads, used tiny samples with p95=max, mislabeled full-state CRDT updates as edits, and lacked fixture/final-state/reuse assertions | Fixed | [Spec 532](../spec/spec-0532-clustered-workload-separation.md), [Spec 533](../spec/spec-0533-clustered-crdt-incremental-vs-full.md), [Spec 534](../spec/spec-0534-clustered-benchmark-correctness-assertions.md), [Spec 535](../spec/spec-0535-meaningful-benchmark-samples-and-p95.md) | Separate warm/cold/peer-invalidated/recovery workloads with load counters; incremental vs full-state CRDT payload metrics; fixture cardinality, final title/CRDT text and snapshot-load assertions; >=20 samples with nearest-rank p95 and regression test | Debug-profile clustered_small evidence recorded; larger scenarios remain opt-in on release hosts |
| R16-05 | Post-commit `db_now_ms` ran outside transaction timeout and without a final elapsed-deadline check for workspace and worker ownership | Fixed | [Spec 531](../spec/spec-0531-deadline-bounded-post-commit-validation.md) | Post-commit clock read runs in a deadline-bounded transaction; elapsed deadline is rechecked after read/commit; timeout/error/expiry clears ownership; worker claim/renew timeout variants with deterministic delayed-validation regression | DNS resolution inside the client can still exceed connect timeout on some platforms |

Sixteenth-review reference material: [Spec 524](../spec/spec-0524-coherent-projection-snapshot.md)
through [Spec 530](../spec/spec-0530-independent-maintenance-prune-batches.md)
record projection/mutation isolation and bounded cleanup; [Spec 531](../spec/spec-0531-deadline-bounded-post-commit-validation.md)
records deadline-bounded ownership validation; [Specs 532-535](../spec/spec-0532-clustered-workload-separation.md)
record equivalent clustered benchmark evidence; [Specs 536-538](../spec/spec-0536-skills-projection-failure-benchmark-lessons.md)
record skills, study guide, ledger and operational verification updates. The
rolling-migration evidence is in `target/review16-77547382/summary.json`
(ignored build output; scenarios listed in `docs/operations/multi-node.md`).

Fourteenth-review follow-up material: [Spec 497](../spec/spec-0497-distributed-skill-fourteenth-lessons.md) extends the portable skills, [Spec 498](../spec/spec-0498-fourteenth-review-ledger-and-docs.md) records the documentation and ledger update, [Spec 499](../spec/spec-0499-structural-page-diff-persistence.md) adds copy-on-write structural page-diff persistence, [Spec 500](../spec/spec-0500-postgres-persistence-followups.md) adds schema v11 history hashing, the proactive identity sweep, shared lock fixtures, CRDT encoding/hydration benchmarks and modularized PostgreSQL adapters, [Spec 501](../spec/spec-0501-blocked-write-rolling-rehearsal.md) adds the blocked-write rolling rehearsal, [Spec 502](../spec/spec-0502-postgres-followup-verification.md) records benchmark/rehearsal closure, [Spec 503](../spec/spec-0503-postgres-bulk-snapshot-staging.md) adds COPY snapshot staging and borrowed block JSON projections, [Spec 504](../spec/spec-0504-crdt-delta-replacement.md) adds CRDT delta-only replacements and corrected benchmark fixture, [ADR-026](adr/adr-026-publication-identity-retention.md) defines the identity contract, and [Spec 495](../spec/spec-0495-postgres-amplification-benchmarks.md) records the measurement matrix. The rolling rehearsal artifact is `target/rolling-migration/summary.json` (ignored build output; recorded scenarios are in specs 496/501 and `docs/operations/multi-node.md`).

### Seventeenth comprehensive review (R17-01 through R17-06)

Reviewed commit `eb00b07`. Specs 539-554 implement the defects, follow-up
maintainability, performance measurement, skills, study material and ledger
reconciliation. Follow-up specs 555-558 close the documented residuals
(worker lease coordination outside the shared server mutex, durable schema v16
deferred cleanup, periodic resumable background maintenance and the recorded
schema 6→16 Docker rolling rehearsal on 2026-12-27 at commit `850af42`,
PostgreSQL 16.16, Redis 7.4.12, artifact `target/rolling-migration/summary.json`).
All six findings are fixed at their durable boundaries. Current PostgreSQL
schema is v16; the required PostgreSQL suite covers 53 scenarios. Physical
Android device verification remains pending.

| ID | Finding | Status | Spec | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| R17-01 | A timed-out renewal's cleanup cleared a newer successful renewal in the same generation | Fixed | [Spec 539](../spec/spec-0539-worker-renewal-operation-identity.md), [Spec 540](../spec/spec-0540-conditional-worker-cleanup.md), [Spec 541](../spec/spec-0541-overlapping-renewal-and-release-matrix.md) | Schema v15 `renewal_revision`; claim/takeover starts at 0 and renewal increments via `RETURNING`; cleanup/release match job, owner, generation and renewal revision exactly; digest renewal stores the returned lease; delayed revision-1 timeout, overlapping renewals, equal expiry, reassignment and in-memory matrix regressions; included in recorded schema 6→16 Docker rehearsal at `850af42` | Old writers omit the new column and receive default 0 |
| R17-02 | Worker cleanup ran without a bound and could hold the caller on a row lock | Fixed | [Spec 542](../spec/spec-0542-shared-bounded-ownership-cleanup.md), [Spec 544](../spec/spec-0544-post-commit-contention-matrix.md), [Spec 555](../spec/spec-0555-worker-coordination-outside-server-mutex.md) | Shared bounded cleanup contract (50 ms pool checkout, 10 ms lock, 25 ms statement) in `ownership.rs`; classified `CleanupOutcome`; `OwnershipCleanupMetrics` exposed; primary operation error preserved; real PostgreSQL row-lock contention and delayed post-commit matrix regressions; worker lease coordination moved outside the server mutex with gated regression and waiter block 0.00 ms | Workspace mutations triggered by workers still use the workspace lease/guard path under the server lock |
| R17-03 | Failed workspace acquisition could leave active durable ownership after cleanup blocked | Fixed | [Spec 543](../spec/spec-0543-workspace-cleanup-uncertainty-recovery.md), [Spec 544](../spec/spec-0544-post-commit-contention-matrix.md), [Spec 556](../spec/spec-0556-durable-deferred-ownership-cleanup.md) | Token-specific bounded deferred cleanup queue (max 64, deduplicated by workspace/token) persisted in schema v16 `cluster_deferred_ownership_cleanups`, `retry_deferred_ownership_cleanups()`, failed/deferred/uncertain/recovered/pending metrics, natural TTL fallback, lock-held acquisition recovery and restart recovery regressions | Durable row loss or cap overflow falls back to lease TTL |
| R17-04 | All-workspace publication maintenance materialized every workspace id and lacked independent budgets | Fixed | [Spec 545](../spec/spec-0545-paginated-maintenance-discovery.md), [Spec 546](../spec/spec-0546-independent-maintenance-budgets.md), [Spec 547](../spec/spec-0547-maintenance-fairness-and-restartable-progress.md), [Spec 557](../spec/spec-0557-periodic-background-cluster-maintenance.md) | Deterministic keyset eligible-workspace discovery with lookahead and resumable cursor/progress; independent row/workspace/batch/deadline budgets; deadline-bounded discovery transaction; bounded 1 s startup sweep; 2,000 fresh/1,000 protected/backlog+small-workspace resumption and table-contention regressions; periodic background `ClusterMaintenance` task outside the server lock with resumable cursor | A workspace whose row budget is not exhausted keeps the cursor before it for safe resumption; maintenance runs per server interval (default 60 s) |
| R17-05 | Deadline tests accepted overruns far larger than the configured timeout | Fixed | [Spec 548](../spec/spec-0548-separate-deadline-cleanup-tests.md) | Dedicated late-rejection/cleanup/contention observability regression; combined tests replaced blanket 900/1500 ms allowances with diagnostic delay plus `OWNERSHIP_CLEANUP_LOCK/STATEMENT_TIMEOUT` and scheduling margin | Debug-host scheduling margin remains; lock state is the primary ordering evidence |
| R17-06 | One initial gate failure lacked diagnostics; committed trailing whitespace escaped `git diff --check` | Fixed | [Spec 549](../spec/spec-0549-failed-gate-diagnostics-and-committed-whitespace.md) | `check-tests.ps1` writes complete per-pass logs under `target/gate-logs/`, prints log path and output on failure; `check-whitespace.ps1`/quality/CI run committed-range `git diff --check` against the merge base; docs test runs the committed-range check and the line was fixed | Untracked files are not checked by `git diff --check` |

Seventeenth-review reference material: [Spec 550](../spec/spec-0550-modularize-postgres-integration-tests.md)
splits the PostgreSQL suite into responsibility modules; [Spec 551](../spec/spec-0551-measure-server-lock-during-worker-coordination.md)
records measured server-lock hold during worker coordination in
[performance roadmap section 4.11](engineering/performance-roadmap.md); [Spec 552](../spec/spec-0552-document-compensation-identity-and-ownership-uncertainty.md)
and [Spec 553](../spec/spec-0553-skills-cleanup-lessons.md) update owning docs
and portable skills; [Spec 554](../spec/spec-0554-seventeenth-review-study-guide-and-ledger.md)
updates the study guide, ledger, docs completeness tests and schema v15
documentation reconciliation. Residual-closure follow-ups: [Spec 555](../spec/spec-0555-worker-coordination-outside-server-mutex.md)
moves worker lease coordination outside the server mutex, [Spec 556](../spec/spec-0556-durable-deferred-ownership-cleanup.md)
persists deferred cleanup in schema v16, [Spec 557](../spec/spec-0557-periodic-background-cluster-maintenance.md)
runs periodic resumable maintenance, and [Spec 558](../spec/spec-0558-residual-closure-and-schema-16-rolling-rehearsal.md)
records the schema 6→16 Docker rolling rehearsal and reconciles the ledger.

## Consolidated findings ledger

Historical findings are not silently pending after completion and completed
items keep their residual limitations visible.

| Round | Origin | Covered findings | Status | Evidence | Residual risk |
| --- | --- | --- | --- | --- | --- |
| 1 | 2026-11-12 Kimi / ChatGPT / Claude | Architecture, auth, storage, webhooks and UI findings in the tables above | fixed or deferred with a plan | specs 029, 073-076, 101-104, 115-116 | Deferred security/scale items remain in this document and the roadmaps. |
| 2 | 2026-11-24 convergence | Authorization, CRDT, import, deployment and cleanup findings | fixed or explicitly accepted | specs 115-149 | Accepted long-term items stay linked to the performance roadmap. |
| 3 | 2026-11-25 third review and desktop lifecycle R3 | Invite/proxy/upload hardening and desktop save/transition findings | fixed; benchmark/gate follow-ups tracked | specs 155-156, 247-259 | Native captures and scheduled benchmark jobs remain operational follow-ups. |
| 4 | 2026-12-16 at `808b987` | R4-01 through R4-12 | fixed or mitigated; see detail below | specs 277-286, 288-290 | JSON history remains whole-document; transition durability knowledge still spans persistence, catalog and save status. |
| 5 | 2026-12-17 at `eca37fc` | R5-01 through R5-11 | fixed, measured or accepted with a plan | specs 291-300 | Histories remain materialized; live PostgreSQL validation is opt-in. |
| 6 | 2026-12-18 at `78005ad` | R6-01 through R6-12 and review 8/9 items | fixed or runtime verified | specs 381-395, 409-410, 432-436 | Physical Android device checks remain pending; multi-node operational rehearsal completed in specs 472-473. |
| 7 | 2026-12-19 | R7-01 through R7-13 | fixed | specs 409-421 | External multi-node runtime/operational gate completed in specs 472-473. |
| 8 | 2026-12-19 at `b12b2df` | R8-01 through R8-13 | fixed or reassessed with residual scope | specs 422-436, 456, 464-468 | Production PostgreSQL/Redis cluster rehearsal and Android physical-device checks remain pending. |
| 9 | 2026-12-20 | R9-01 through R9-07 | fixed | specs 437-443 | Incremental localization remains tracked; multi-node operational gate completed in specs 472-473. |
| 10 | 2026-12-20 | R10-01 through R10-05 | fixed via R12 follow-up | specs 444-449, 461, 466 | External multi-node operational rehearsal completed in specs 472-473. |
| 11 | 2026-12-20 | R11-01 through R11-05 | fixed via R12 follow-up | specs 450-455, 461-463 | External multi-node operational rehearsal completed in specs 472-473. |
| 12 | At `d8b1099` | R12-01 through R12-11 | fixed or measured | specs 461-474 | Android physical-device checks remain; external PostgreSQL/Redis smoke, Docker backup/restore, Android emulator smoke, production shared adapters, the two-node container rehearsal and cross-version v6→v7 rolling migration passed (specs 471-474). |
| 13 | At `f0e11bb` | R13-01 through R13-10 | fixed with residual follow-ups | specs 475-484 | Multi-node write fencing applies to the new build; publication identity growth and full write-amplification benchmark were closed by specs 493-495, along with Android physical-device checks remaining. |
| 14 | At `02a2494` | R14-01 through R14-12 | fixed or measured with documented residual scope; follow-ups closed by specs 499-504 | specs 485-504 | Scoped page/block and copy-on-write structural page diffs benchmarked through `very_large`/`collab_heavy`, collaboration history hash caching (schema v11), proactive identity retention sweep, PostgreSQL adapters modularized, snapshot COPY staging/server-side diff and borrowed block projections (spec 503), CRDT delta-only generation replacement and corrected matrix fixture (spec 504), rolling rehearsal passed schema 6→11 including blocked-write rollback; later R15 residuals are tracked in current open findings. |
| 15 | At `10b86ea` | R15-01 through R15-12 | fixed or measured with explicit residual scope; specs 505-523 | specs 505-523 | Ownership lifetime after delayed writes, schema v14 old-writer timestamps/trigger/index, cursor-ahead reset, revision-aware single-node projection reuse, COPY breakdown, long-lived CRDT measurements, subscription failure propagation; residual alternating-node full snapshot loads, full-scope serialization/CRDT generation copy and physical Android checks; schema 6→14 Docker rolling rehearsal later recorded by the sixteenth review (spec 538, `target/review16-77547382/summary.json`). |
| 16 | At `df73755` | R16-01 through R16-05 | fixed with explicit residual scope; specs 524-538 | specs 524-538 | Coherent snapshot+revision provenance, authoritative collaboration generation, candidate-state isolation, mandatory recovery/fail-closed after failed writes, bounded on-publish and independently committed budgeted maintenance cleanup, deadline-bounded post-commit ownership validation, equivalent >=20-sample benchmark workloads; schema 6→14 Docker rolling rehearsal passed 2026-12-27; residual alternating-node full snapshot reloads, full-scope COPY serialization, CRDT generation copy/compaction, opt-in larger benchmark reruns and physical Android checks. |
| 17 | At `eb00b07` | R17-01 through R17-06 plus residual closure | fixed; follow-up residual closure in specs 555-566 | specs 539-566 | Worker renewal operation identity (schema v15), bounded shared ownership cleanup with classified outcomes/metrics, durable deferred cleanup (schema v16), paged and periodic resumable maintenance with independent budgets, outside-mutex worker lease coordination, split/tightened deadline tests, retained gate logs and committed-range whitespace checks, modularized PostgreSQL tests and measured server-lock hold; recorded schema 6→16 Docker rolling rehearsal on 2026-12-27 at `850af42`; PostgreSQL/SQLite/harness page-delta projection loading, baseline block JSON reuse across full/scoped/SQLite writes, in-place CRDT updates with checkpoint generations/reset protocol, stale-update rejection, stale-client offline text rebasing and larger benchmark reruns; residual physical Android checks and documented external-adapter/non-text boundary. |
| 30 | 2027-01-01 | R30-01 through R30-11 and roadmap hardening | fixed, measured or verified with recorded residual gaps | specs 0776-0794 | Full desktop/core gates, release benchmark matrix, real Restic drill and Docker PostgreSQL/Redis external smoke passed; physical Android/Windows-native/independent crypto audit/full rolling and recovery rehearsals beyond those runs remain residual outside the R30 environment. |
| 31 | 2027-01-01 | R31-01 through R31-10 and roadmap hardening | fixed, measured or verified with recorded residual gaps | specs 0795-0818 | Single structural snapshot dependency ordering, centralized page edit revisions, structural full persistence, order reconciliation, conflict autosave gate, lifecycle/comment registry fixes, incremental remote confirmation, shared conflict policy, semantic restore verification, real PostgreSQL/Redis + Restic + physical Linux/Android node failover and full final gates passed; Windows-native, independent crypto audit and further rolling/recovery rehearsals remain residual. |
| 32 | 2027-01-01 | R32-01 through R32-08 and roadmap hardening | fixed, measured or verified with recorded residual gaps | specs 0819-0838 | Exact mutation-plan confirmation scopes, digest-verified reconstruction/cursor, server-owned monotonic revisions, ancestor-coherent restore, shared integrity/backup verification, persistent conflicts, field/block/order/deletion resolution, conventional conflict UI/accessibility, durable encrypted E2EE drafts, canonical/edit-cycle control, PostgreSQL/Tokio drop panic fix, preserved panic-checked logs, Redis shared quota and real client failover, artifact-bound evidence, sequence invariants and validated confirmation/independent-writer benchmarks passed; Windows-native, independent crypto audit, full external rolling/recovery drills and future manual Android RC repeat remain residual. |
| 33 | 2027-01-02 | R33-01 through R33-10 and roadmap hardening | fixed, measured or verified with recorded residual gaps | specs 0839-0858 | Mutation admission/response normalization/tombstones, durable E2EE pending conflict copies and MLS local recovery, successive conflict normalization, typed conflict projection/copy capability, zero per-frame private draft reads, evidence protocol validation/sanitized atomic run history, current SM-X230 edit/recovery/conflict protocol, deterministic memory/SQLite/HTTP/PostgreSQL sequence matrix, E2EE frame/accumulated-confirmation/large-subtree release benchmarks and Docker maintenance/worker/prolonged-outage rehearsal passed; Windows-native, independent crypto audit and external environments beyond the recorded host remain residual. |

### Fourth review at 808b987 (specs 277-290)

| ID | Round | Severity | Status | Spec | Test | Commit | Residual risk |
| --- | --- | --- | --- | --- | --- | --- | --- |
| R4-01 Catalog publication blocks UI | 4 | High | fixed | 277 | `tests/app.rs` ordered publication/retry; `tests/ui.rs` held catalog write | `211689e` | Catalog JSON is still serialized whole in the background writer. |
| R4-02 Workspace operations wait indefinitely | 4 | High | fixed | 278 | `tests/ui.rs` delayed workspace operation and deferred close | `48f727e` | No safe cancellation exists while the worker owns storage; user waits, exports or defers close. |
| R4-03 Unexpected worker stop limits recovery | 4 | High | fixed | 279 | `tests/ui.rs` stopped-worker draft export and profile reopen | `f74b184` | Unreturned in-memory worker state requires the visible draft export; disk is re-read on reopen. |
| R4-04 History serialization cost | 4 | High | fixed with residual | 285, 286 | `tests/perf.rs` real save-path benchmark; `tests/sqlite_store.rs` incremental version migration | `b589b74`, `cd4dce7` | Cold first encoding remains large and the JSON adapter still writes full history. |
| R4-05 Durability confirmation distributed | 4 | Medium–High | mitigated | 277, 280, 281 | Ordered catalog writer, explicit session ownership, transition module architecture test | `211689e`, `186fba8`, `def73e8` | Save status, local persistence, catalog and transition coordination still share knowledge through `IonOfNotesApp` fields. |
| R4-06 Worker substitutes placeholder client | 4 | Medium–High | fixed | 280 | `tests/app.rs` session ownership; `tests/ui.rs` switch/import/worker-stop | `186fba8` | Unavailable-state access is checked at one runtime boundary rather than statically removing every call site. |
| R4-07 Silent history serialization failure | 4 | Medium | fixed | 282 | `tests/collab.rs` cached encoding and legacy restore error | `36c8a4f` | Public `Page` fields cannot cheaply force a `serde_json` failure; the error branch is explicit and propagated. |
| R4-08 Unix session test outside release gate | 4 | Medium | fixed | 288 | `tests/remote.rs` Unix permissions/Windows ACL; `tests/deployment.rs` step checks | `bbb1660` | Hosted Linux runner execution happens on release tags; the Windows ACL test also fixed protected DACL inheritance. |
| R4-09 Recent operations not localized | 4 | Medium | fixed | 284 | `tests/i18n.rs` literal coverage and dynamic plural/parameter tests | `78b2d85` | Engine/parser error details passed as parameters remain raw diagnostics. |
| R4-10 Coordination coupled to presentation | 4 | Medium | fixed | 281 | `tests/architecture.rs` separation guard; desktop transition suites | `def73e8` | State and coordination remain crate-private rather than a public testable service facade. |
| R4-11 Visual tests lack interaction coverage | 4 | Medium | fixed with residual | 289 | `tests/visual_matrix.rs` resize, Escape focus, locale, save failure, deep tree/scale | `6b8d340` | Native captures stay opt-in and additional composite menus can add the same scenarios incrementally. |
| R4-12 Historical documentation consolidation | 4 | Low–Medium | fixed | 290 | `tests/docs.rs`; this ledger and reorganized performance roadmap | spec-290 | Older specs remain historical records; current status lives in this ledger and the roadmaps. |

### Fifth review at eca37fc

| Finding | Status | Specs and evidence | Remaining scope |
| --- | --- | --- | --- |
| R5-01 and R5-04, conflicting revisions and identity | Fixed | 291, 293 and 294. Store contracts and legacy migration reject divergent retained keys. | PostgreSQL live validation requires a disposable database. |
| R5-02, mixed SQLite reads | Fixed | 292. The independent reader/writer integration reproduces the old mixed state and verifies one committed snapshot. | |
| R5-03 and R5-05, persistence and retained history cost | Measured and reduced | 295–297. The storage benchmark compares adapters and the SQLite warm path applies a verified delta. | Histories remain materialized and the JSON adapter still writes full documents. |
| R5-06 and R5-07, desktop session and transition coupling | Readiness centralized | 298. The architecture guard and desktop transition tests cover the readiness interface. | Session availability remains a runtime boundary. |
| R5-08, adapter contract coverage | Shared coverage | 293 and 294. One history contract covers JSON, SQLite and the opt-in PostgreSQL fixture. | |
| R5-09, collaborative benchmark | Implemented | 287. Loopback WebSocket delivery, resume, SQLite reopen and sampled live allocations across eight cases. | Sustained production load and operating-system memory remain outside the benchmark. |
| R5-10, visual coverage | Current desktop audited | 299 and 300. Component contracts, interaction tests and seven native screenshots. | Complete reference comparison awaits the missing image sets. |
| R5-11, documentation | Updated | This ledger, the performance roadmap, the UI guidelines and the reference inventory. | |

## R18 verification and release decision

**Historical R18 gate (superseded by spec 0670; clarified by spec 0691).**
**Production gate remains blocked** at R18 pending independent review; spec 0670 later
recorded the project production decision with the README disclaimer, while the
[spec 611 checklist](security/e2ee.md#security-verification-and-release-gate-spec-611)
remains verification guidance and the independent audit stays outstanding.

### Disposition by finding

The [spec catalog](../spec/README.md) links each numbered regression, its initial failure and the targeted verification. The starting revision was `d690366`.

| Finding | Specs | Local outcome and limits |
| --- | --- | --- |
| R18-01 | [0617](../spec/spec-0617-encrypted-write-boundary.md), [0634](../spec/spec-0634-desktop-recovery-drill.md) | Encrypted mode rejects conventional editor writes, replacement and import. The R18 drill exercised typed calls. The graphical text editor followed in [spec 0638](../spec/spec-0638-encrypted-desktop-editor.md). Inspect older stores separately for previously saved plaintext. |
| R18-02 | [0618](../spec/spec-0618-catalog-encryption.md) | SQLite catalog transitions retain workspace-specific records across switches. Recovery of previously overwritten records requires an older intact backup. |
| R18-03 | [0619](../spec/spec-0619-default-server-image.md), [0635](../spec/spec-0635-deployment-rehearsal.md) | Default image starts the server. Backup builds use their own target. |
| R18-04 | [0620](../spec/spec-0620-stable-retention.md) | Stable host and tags group changing staging paths for retention. Check historical snapshot groupings before pruning. |
| R18-05 | [0621](../spec/spec-0621-backup-cycle-lock.md) | Each backup cycle releases its lock before sleeping. |
| R18-06 | [0622](../spec/spec-0622-revoked-recovery.md) | Explicit recovery detaches a revoked identity without granting trust. |
| R18-07 | [0630](../spec/spec-0630-encrypted-share-boundary.md), [0633](../spec/spec-0633-device-module-boundaries.md) | Encrypted Share displays status and management only. Conventional invitations are disabled. MLS membership and key rotation still need integration. |
| R18-08 | [0623](../spec/spec-0623-resume-encryption.md) | Staged credentials allow setup retry after an injected interruption following enrollment. Physical power loss remains untested. |
| R18-09 | [0624](../spec/spec-0624-legacy-enrollment.md) | Only eligible signed legacy first devices migrate. Explicit pending records stay pending. |
| R18-10 | [0625](../spec/spec-0625-pending-code-cleanup.md) | Reconciliation retires indexed local comparison codes. Older unindexed orphan entries may remain. |
| R18-11 | [0628](../spec/spec-0628-device-pairing.md), [0629](../spec/spec-0629-verified-envelope.md), [0631](../spec/spec-0631-device-refresh.md) | Copy a signed public request between profiles, compare codes and confirm. The final signed operation can deliver the envelope. Visible settings refresh automatically. |
| R18-12 | [0626](../spec/spec-0626-restore-smoke.md), [0635](../spec/spec-0635-deployment-rehearsal.md) | Exercised a newly initialized Restic repository and compared the restored SQLite revision. |
| R18-13 | [0626](../spec/spec-0626-restore-smoke.md), [0635](../spec/spec-0635-deployment-rehearsal.md) | Both non-root container users can write the same lock volume. |
| R18-14 | [0627](../spec/spec-0627-recoverable-pg-restore.md), [0635](../spec/spec-0635-deployment-rehearsal.md) | Media is published before transactional database restore. A pending marker supports retry with the same verified input. Keep writers offline and use a fresh database. If interrupted near commit, inspect the database before retrying because the marker alone cannot prove rollback. |
| R18-15 | [0631](../spec/spec-0631-device-refresh.md) | Counts include only active trusted devices for the current member and workspace. |
| R18-16 | [0632](../spec/spec-0632-remote-encryption-jobs.md), [0633](../spec/spec-0633-device-module-boundaries.md) | Remote operations leave the frame thread. Session and workspace checks guard completion. Local calls remain synchronous. |
| R18-17 | [0628](../spec/spec-0628-device-pairing.md), [0629](../spec/spec-0629-verified-envelope.md), [0634](../spec/spec-0634-desktop-recovery-drill.md), [0635](../spec/spec-0635-deployment-rehearsal.md), [0636](../spec/spec-0636-release-evidence.md) | Separate-profile pairing and a SQLite desktop catalog to CLI restore drill exercise recovery. Encrypted page and attachment writes use the typed client. |

### Reproduce the local checks

Local result for the batch through spec 636: 959 tests passed across 91 targets, zero failures and zero ignored. Formatting and both Clippy configurations passed. Optional service checks are described separately below.

Run from the repository root. The integration tests need loopback sockets. The optional Linux rehearsals use disposable resources and require the corresponding local tools.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --no-default-features -- -D warnings
cargo test --locked --all-targets --no-fail-fast
ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --locked --test backup_restic
bash scripts/bash/smoke-retention.sh
bash scripts/bash/smoke-recovery.sh
bash scripts/bash/smoke-images.sh
```

The Restic retention dry run isolated the second host. The SFTP rehearsal used a local OpenSSH subsystem over pipes. PostgreSQL 16 restored a row and matching media in a disposable container. The image rehearsal reused locally built images from this batch and checked the entry points, health, readiness and shared volume. Repeat with fresh images for the exact release revision on every target architecture.

### Evidence required to change the decision

- **Independent cryptographic review** is outstanding. Record the reviewer, exact revision, dependency advisory report, scope, findings, remediation and signed disposition. Include enrollment, migration, key delivery, recovery and revocation. The lockfile includes OpenMLS 0.10.0 with `openmls_rust_crypto` 0.7.0, HPKE 0.15.3 and AES-GCM 0.11.1.
- **Rollout evidence** is outstanding. Attach image digests, authenticated remote SFTP and retention results, restore timings against recovery objectives, alert delivery, rollback rehearsal and operator approval for the intended deployment. Use test keys and omit credentials and private content from reports.
- Recheck all spec 611 criteria, including leakage outside the fixture scan, platform credential storage and multi-device changes. Record exceptions and retain the block while any required evidence is missing.


## R19 disposition

The nineteenth deep review analysed commit `17d3741`. Findings and proposed
specs are implemented sequentially with one local commit per spec.

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R19-01 encrypted remote refresh overwrites drafting | [0644](../spec/spec-0644-preserve-drafts-during-refresh.md) | Fixed | Loopback refresh-during-typing regression; draft persisted on close |
| R19-02 removed MLS device cannot rejoin group | [0645](../spec/spec-0645-mls-readmission.md) | Fixed | Fresh KeyPackage grant re-admits the same SQLite/credential checkpoint over HTTP and after reopen |
| R19-03 one invalid page blocks the catalog | [0646](../spec/spec-0646-isolate-mls-page-failures.md) | Fixed | Two-page corruption test returns the valid page, reports `RecoveryRequired`, and persists valid epoch progress |
| R19-04 repeated save returns artificial conflict | [0647](../spec/spec-0647-mls-save-confirmation.md) | Fixed | Same signed save replay returns 200 without rewriting; lost desktop acknowledgement reconciles through the pending request |
| R19-05 conflicts have no resolution path | [0648](../spec/spec-0648-editor-conflict-resolution.md) | Fixed | Headless loopback UI test covers compare, confirmed reload and save-as-new-page with exact stored revisions |
| R19-07 sharing can publish an unsaved draft | [0649](../spec/spec-0649-share-confirmed-revision.md) | Fixed | Access controls gate on clean confirmed revision; UI test decrypts shared snapshot matching the saved draft |
| R19-06 revoking last administering device lacks impact | [0650](../spec/spec-0650-revocation-impact.md) | Fixed | Server impact test plus headless UI test; emergency revocation remains possible and signed remote DELETE bodies now transmit |
| R19-10 module/domain boundaries and legacy E2EE model | [0651](../spec/spec-0651-e2ee-architecture.md) | Decided | ADR-030 fixes the E2EE model and retirement; crate extraction follows specs 0655–0659 |
| R19 recovery / device-loss policy gap | [0652](../spec/spec-0652-recovery-policy.md) | Fixed (policy) | Per-incident matrix in `docs/security/e2ee.md`; product support decided by spec 0670 with disclaimer, independent audit/drills remain outstanding verification |
| R19 duplicate encrypted page model/write paths | [0653](../spec/spec-0653-consolidate-encrypted-pages.md) | Fixed | Single revisioned snapshot writer serves both private and MLS pages |
| R19 legacy E2EE flows and formats | [0654](../spec/spec-0654-remove-legacy-e2ee-flows.md) | Fixed | Retired vault, attachment and sync-log routes/catalog fields removed |
| R19-10 client/server contract coupling | [0655](../spec/spec-0655-extract-ion-contract.md) | Fixed | `ion-contract` crate with dependency guard; client imports shared contracts |
| R19-10 crypto conflation in ion-model | [0656](../spec/spec-0656-extract-ion-e2ee.md) | Fixed | `ion-e2ee` crate owns identities/envelopes/MLS; ion-model has no crypto deps |
| R19-10 client extraction / coupling | [0657](../spec/spec-0657-extract-ion-client.md) | Fixed | `ion-client` owns typed core/request modules; root facade keeps extensions |
| R19-10 persistence ports / ion-storage evaluation | [0658](../spec/spec-0658-persistence-ports.md) | Evaluated | Ports consolidated in `src/store/ports.rs`; ADR-031 defers crate extraction with criteria |
| R19-10 server extraction | [0659](../spec/spec-0659-extract-ion-server.md) | Partial/fixed contract slice | `ion-server` owns route policy/capabilities/OpenAPI; full state extraction deferred with criteria |
| R19-08 full encrypted catalog refresh every 6s | [0660](../spec/spec-0660-incremental-encrypted-sync.md) | Fixed | Delta cursor endpoint; headless test verifies zero full page/MLS lists on unchanged scheduled polls and delta-only private updates |
| R19-09 unbounded MLS history and consumed-package scan | [0661](../spec/spec-0661-mls-history-retention.md) | Fixed | 64-transition retention, history floor, consumed-reference index and atomic stale-device recovery tested after 66 rotations |
| R19 benchmark gap for large E2EE catalogs/devices/history | [0662](../spec/spec-0662-e2ee-benchmark.md) | Measured | Opt-in `tests/e2ee_perf.rs` with recorded debug measurements |
| R19-11 contradictory E2EE docs and release evidence | [0663](../spec/spec-0663-consolidate-docs-recovery.md) | Fixed | Single feature-status matrix, corrected editor/sharing text and docs regression test |
| R19 web editor / E2EE distribution boundary | [0664](../spec/spec-0664-native-first-clients.md) | Decided | ADR-032 retires web document editing for a minimal administrative portal |
| R19 `/app` coupling for account/auth links | [0665](../spec/spec-0665-separate-auth-account-routes.md) | Fixed | Dedicated portal routes and token email links with web tests |
| R19 browser admin portal requirement | [0666](../spec/spec-0666-admin-portal.md) | Implemented | Minimal portal home/admin tested for account/invite/status/device metadata and absence of editing/key routes |
| R19 web editor duplication | [0667](../spec/spec-0667-remove-web-editor.md) | Fixed | Editor assets and routes deleted; `/app` redirects to `/admin`; portal-only tests pass |
| R19 residual PWA/browser push | [0668](../spec/spec-0668-review-pwa-push.md) | Fixed | Manifest, service worker, push API/persistence and webpush dependency removed |
| R19 client distribution / doc consolidation | [0669](../spec/spec-0669-consolidate-release-evidence.md) | Implemented | Native-first distribution policy and current-doc cleanup; production status recorded in spec 0670 |
| E2EE production decision/disclaimer | [0670](../spec/spec-0670-e2ee-production-disclaimer.md) | Decided | README E2EE production disclaimer; project permits production use without absolute security guarantee |
| Documentation update for recent improvements | [0671](../spec/spec-0671-documentation-refresh.md) | Implemented | README/architecture/API refreshed; study guide sections 24–25 for E2EE/crates/portal |
| Script layout and bilingual counterparts | [0672](../spec/spec-0672-scripts-bilingual-layout.md) | Implemented | scripts/powershell and scripts/bash parity; PowerShell and bash checks verified |
| Client/server packaging for Linux, Android and Windows | [0673](../spec/spec-0673-client-server-packaging.md) | Implemented | Bilingual packaging scripts; natural Linux/Android builds verified, Docker/cross Windows path provided |
| Client server-endpoint failover and UX | [0674](../spec/spec-0674-client-failover-ux.md) | Implemented | Multi-endpoint login/restore/runtime failover, remembered last-good node and settings status |
| Physical Android validation and system-bar safe area | [0675](../spec/spec-0675-android-physical-validation.md) | Implemented | Physical SM-X230 ADB smoke/evidence; IonActivity WindowInsets bridge keeps chrome/dialogs inside safe area |
| Android emoji glyphs | [0676](../spec/spec-0676-android-emoji-fonts.md) | Implemented | Bundled NotoEmoji/emoji-icon-font fallback via egui monochrome_emoji_fonts |
| Linux + Android multi-node redundancy | [0677](../spec/spec-0677-linux-android-multi-node.md) | Implemented | Physical SM-X230 + Linux nodes over PostgreSQL/Redis; cross-node auth/pages/CRDT/media and offline/restart recovery verified |
| Batch documentation consolidation | [0678](../spec/spec-0678-final-batch-consolidation.md) | Implemented | README/study guide synced; full local gate recorded |
| Android physical protocol completion and offline sync fixes | [0679](../spec/spec-0679-android-physical-validation-completion.md) | Implemented | SM-X230 IME/rotation/insets/export/flush/history/offline-merge/backup evidence; CRDT retry/merge integration tests; Windows Docker packaging verified; TalkBack and independent audit remained release blockers at that point |
| Android TalkBack accessibility bridge | [0680](../spec/spec-0680-android-talkback-accessibility.md) | Implemented | AccessKit Android delegate with semantic tree/actions; physical SM-X230 TalkBack page/settings/share/to-do/block-focus evidence; keyboard-reopen ordering fix; only independent audit remains external |

## R20 disposition (specs 0681–0695)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R20-01 failover duplicates committed mutations | [0681](../spec/spec-0681-failover-idempotent-mutations.md), [0694](../spec/spec-0694-combined-mutation-and-recovery-rehearsals.md) | Fixed | Client `Idempotency-Key` on v2 mutations; durable response replay across nodes/restarts; failover retries only reads or keyed mutations; page/block/comment/upload replay tests |
| R20-02 older MLS save confirmed as newer draft | [0682](../spec/spec-0682-mls-pending-save-reconciliation.md) | Fixed | Pending-save content fingerprint; reconcile prior save then persist newer draft as next revision |
| R20-03 pending MLS save blocks edits after reopen | [0682](../spec/spec-0682-mls-pending-save-reconciliation.md) | Fixed | Catalog refresh reconciles persisted pending saves before editing; FileCredentialStore+SQLite reopen test |
| R20-04 incremental cursor skips concurrent edit | [0683](../spec/spec-0683-consistent-encrypted-catalog-snapshot.md) | Fixed | Atomic `/api/v2/e2ee/catalog/snapshot` pairs pages/shared/directory state with exact cursor; full editor loads use it |
| R20-05 TalkBack edits locked page | [0684](../spec/spec-0684-unified-page-editability.md) | Fixed | `Page::editable()` unified across render/commands/accessibility; locked/trashed/archived nodes read-only/disabled and actions rejected |
| R20-06 tested APK differs from distributed package | [0685](../spec/spec-0685-transactional-packaging-and-manifest-identity.md), [0695](../spec/spec-0695-packaged-apk-physical-validation.md) | Fixed | Staged package + manifest/checksum/archive verifier; clean-source package verified and extracted APK used for SM-X230 TalkBack PASS |
| R20-07 `--skip-build` deletes existing APK | [0685](../spec/spec-0685-transactional-packaging-and-manifest-identity.md) | Fixed | Android Bash/PowerShell reuse existing APK from output directory; transactional staging preserves prior output/archive on failure |
| R20-08 official server smoke missing version header | [0686](../spec/spec-0686-server-smoke-version-header.md) | Fixed | Bash smoke sends `ion-of-notes-version`; release `SMOKE PASSED` recorded |
| R20-09 delayed MLS device recovery missing UI action | [0687](../spec/spec-0687-mls-device-recovery-ui.md) | Fixed | Stale device Request recovery; full-access Recover device; entry/issue refresh and reopened-content test |
| R20-10 MLS page update forces full reload | [0689](../spec/spec-0689-incremental-mls-catalog-updates.md) | Fixed | `refresh_changed` processes only changed shared pages; reset/missing-access still uses snapshot |
| R20-11 per-page MLS checkpoints quadratic | [0690](../spec/spec-0690-single-baseline-mls-checkpoint.md), [0693](../spec/spec-0693-mls-refresh-checkpoint-benchmark.md) | Fixed/measured | One baseline checkpoint + replay on failure; isolation test with prior valid page; benchmark 50 groups 172.5 ms baseline vs 8588.5 ms legacy per-page |
| R20-12 TalkBack tree diverges from E2EE editor | [0688](../spec/spec-0688-encrypted-editor-accessibility-projection.md) | Fixed | Encrypted projection exposes pages/title/blocks/status/conflicts/read-only/recovery and draft edit actions |
| R20-13 crate boundaries partially coupled | [0692](../spec/spec-0692-server-mutation-contract-and-coordinator-boundaries.md) | Addressed | Mutation identity/outcome moved into `ion-server` with root facade; coordinator/presentation guards; `ion-storage` re-evaluation recorded |
| R20-14 production policy/docs inconsistent | [0691](../spec/spec-0691-release-policy-documentation-consistency.md) | Fixed | Product support separated from technical verification; stale `/app`/Android-pending wording removed; ADR/historical supersession notes |

## Post-R20 verification follow-up (spec 0696)

| Item | Spec | Status | Evidence |
| --- | --- | --- | --- |
| REST snapshot reseed moved concurrent offline append before remote text | [0696](../spec/spec-0696-rest-snapshot-crdt-order.md) | Fixed | Snapshot reseed applies a minimal CRDT text diff; deterministic `rest_snapshot_reseed_preserves_offline_append_order` red/green test; remote CRDT harness waits for initial sync completion and gates the snapshot endpoint; final package rebuilt from clean `3640ac2` and SM-X230 TalkBack revalidated |
## R21 disposition (specs 0697–0712)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R21-01 mutation persisted separately from idempotency receipt | [0697](../spec/spec-0697-atomic-mutation-idempotency-persistence.md) | Fixed | SQLite/PostgreSQL `SnapshotStore::persist_with_outcome` commits workspace, collaboration and mutation outcome in one transaction; receipt failure replays without duplicate page; outcome failure rolls back effect |
| R21-02 MLS recovery overwrites peer-confirmed revision | [0698](../spec/spec-0698-revision-safe-mls-save-reconciliation.md) | Fixed | Reconciliation compares acknowledged receipt revision with current revision; unknown intermediate revision returns `MlsSaveConflict` and enters conflict UI instead of saving over peer content |
| R21-03 recovery returns catalog older than persisted save | [0699](../spec/spec-0699-consistent-catalog-after-save-recovery.md) | Fixed | Shared pages re-read after pending-save reconciliation; snapshot/delta callers receive `catalog_stale` and reload a fresh consistent cursor |
| R21-04 idempotency key reuse with different payload accepted in memory | [0700](../spec/spec-0700-unified-idempotency-identity.md) | Fixed | In-memory cache key uses workspace/member/operation id; stored fingerprint mismatch returns 409 in memory and after restart |
| R21-05 REST update shifts offline CRDT edit | [0701](../spec/spec-0701-multi-range-crdt-reconciliation.md) | Fixed | Multi-range Myers text diff applied in reverse preserves unchanged middle runs; offline middle edit stays between both new ends |
| R21-08 idempotency cache grows without bound | [0702](../spec/spec-0702-bounded-idempotency-cache.md) | Fixed | Bounded entries/bytes/TTL cache, durable created_at retention with delete/prune, metrics and env configuration; expired receipts no longer replay |
| R21-09 incremental MLS updates retain stale pages and duplicate errors | [0703](../spec/spec-0703-incremental-catalog-issue-lifecycle.md) | Fixed | Per-entry state (current/stale/recovery/conflict/removed), issues replaced by page id, stale entries read-only with banner, drafts preserved |
| R21-06 interrupted publication leaves package/archive divergent | [0704](../spec/spec-0704-recoverable-package-generation-publication.md) | Fixed | Immutable generation directories plus one atomic current pointer; previous verified pair preserved on failed publication; all six packagers use shared publisher |
| R21-07 verifier accepts incompatible tested artifact hash | [0705](../spec/spec-0705-tested-artifact-identity-verification.md) | Fixed | Manifest records tested_artifact_path, validates 64-hex format and compares declared hash to packaged artifact; mismatch fails verification |
| Roadmap 0706 cross-adapter mutation conformance | [0706](../spec/spec-0706-cross-adapter-mutation-conformance.md) | Implemented | Shared `tests/common/idempotency.rs` contract exercised by memory, SQLite and opt-in PostgreSQL tests |
| Roadmap 0707 combined MLS recovery rehearsal | [0707](../spec/spec-0707-combined-mls-recovery-rehearsals.md) | Implemented | Combined lost ack, peer save, conflict, refresh and SQLite reopen test in `tests/e2ee_sharing.rs` |
| Roadmap 0708 MLS mixed-failure benchmark | [0708](../spec/spec-0708-mls-mixed-failure-benchmark.md) | Measured | Opt-in 50/200/1000-group 0/10/50% failure harness; 50-group debug run recorded in performance roadmap |
| Roadmap 0709 recovery/conflict UX | [0709](../spec/spec-0709-collaborative-recovery-conflict-ux.md) | Implemented | Accessibility status reports selected conflict/stale/recovery state; render banner and draft-preserving conflict actions remain covered |
| Roadmap 0710 storage architecture decision | [0710](../spec/spec-0710-storage-architecture-decision.md) | Decided | ADR-031 amendment keeps adapters in root crate and records transactional/idempotency/conformance preconditions for future `ion-storage` |
| Roadmap 0711 end-to-end operational recovery | [0711](../spec/spec-0711-end-to-end-operational-recovery.md) | Implemented | Real Axum listener + SQLite restart/replay smoke test verifies keyed mutation replay and durable single page |
| R21 verification follow-up cluster state-vector flake | [0712](../spec/spec-0712-cluster-state-vector-assertions.md) | Fixed | Decoded/sorted state-vector comparison replaces raw encoded byte comparison in affected cluster tests |

## R22 disposition

| Finding | Spec | Result | Evidence |
| --- | --- | --- | --- |
| R22-01 locking can overwrite an unresolved encrypted edit | [0713](../spec/spec-0713-conflict-safe-encrypted-workspace-locking.md) | Fixed | Desktop conflict test clicks Lock workspace after comparison, then checks the remote revision and both titles before resolving explicitly |
| R22-02 Myers trace grows quadratically on large replacements | [0714](../spec/spec-0714-bounded-crdt-text-reconciliation.md) | Fixed | Large Unicode replacement passes under the same process memory cap that aborted before the fix; multi-range CRDT tests preserve offline ordering |
| R22-09 encrypted editor save and conflict state diverge across surfaces | [0715](../spec/spec-0715-encrypted-editor-save-policy.md) | Fixed | Persist the conflict on the editor entry, block normal save in both views and consult the same guard before lock and departure |
| R22-03 committed write replay returns a response incompatible with the client | [0718](../spec/spec-0718-typed-page-creation-replay.md) | Fixed for page creation; explicit error without an original response | Persist the typed page with the mutation outcome; test intervening edit, restart and older outcome compatibility |
| R22-04 in-memory response eviction allows a duplicate mutation | [0719](../spec/spec-0719-memory-mutation-identity-retention.md) | Fixed | A separate bounded ledger retains the identity after eviction and enforces replay and fingerprint conflict without changing workspace state |
| R22-05 durable outcomes remain after receipt expiry | [0720](../spec/spec-0720-durable-mutation-retention.md) | Fixed | Share the acceptance timestamp, maintain the cache deadline, and verify key reuse after queued publication completes |
| R22-06 a single response can exceed the cache byte budget | [0721](../spec/spec-0721-strict-idempotency-cache-budget.md) | Fixed | Oversized bodies bypass caching, existing eligible entries stay available, and reconfiguration enforces the limit for singletons |
| R22-07 interrupted initial migration can remove a public package path | [0722](../spec/spec-0722-recoverable-initial-package-migration.md) | Fixed on Linux | Keep both legacy paths readable across a forced process exit, restart publication and verify the promoted pair |
| R22-08 checkpoint microbenchmark does not exercise the MLS catalog refresh | [0723](../spec/spec-0723-mls-session-refresh-benchmark.md) | Fixed | Public sharing session benchmark validates a healthy cold/warm catalog and two pruned-history rates through the in-process adapter |
## R23 disposition (specs 0724–0730)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R23-01 async persistence confirms a mutation without durable effect | [0724](../spec/spec-0724-durable-ack-async-keyed-mutations.md) | Fixed | Async keyed mutations wait for flush before receipt publication; failure recovers durable state and same-server/restart retries persist one page |
| R23-02 accessibility reload discards conflict draft without confirmation | [0725](../spec/spec-0725-accessible-conflict-confirmation.md) | Fixed | Shared conflict actions; AccessKit reload requests confirmation, cancel preserves draft and confirm performs discard |
| R23-03 accessibility edit removes encrypted rich-text formatting | [0726](../spec/spec-0726-encrypted-block-editing-capabilities.md) | Fixed | `Block::supports_plain_text_editing()` keeps formatted/multi-span blocks read-only with rejected SetValue in E2EE and general accessibility |
| R23-04 Myers limit fallback shifts offline edit | [0727](../spec/spec-0727-anchor-preserving-bounded-text-diff.md) | Fixed | Recursive longest-common-anchor fallback preserves unchanged `Overview` anchor at distance 255/256/257 and concurrent offline insertion |
| R23-05 HTTP 410 lacks client reconciliation and typed durable responses | [0728](../spec/spec-0728-typed-client-mutation-outcomes.md) | Fixed | Typed `CommittedWithoutResponse`, pending idempotency-key reuse, prepared typed responses for comments/blocks/uploads/pages/media/MLS and comment 410 reconciliation |
| R23-06 fallback publisher leaves mixed distribution after abrupt exit | [0729](../spec/spec-0729-recoverable-fallback-publication.md) | Fixed | Journaled fallback generations recover/roll forward or back on next startup; abrupt-exit fixture exits 74 and recovery verifies V2 pair |
| R23-07 conflict copy offered without content key | [0730](../spec/spec-0730-mls-aware-conflict-copy-capability.md) | Fixed | Explicit `can_save_as_private_copy` capability gates accessibility projection/action and graphical copy creation |

## R24 disposition (specs 0731–0739)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R24-01 rollback then reload failure duplicates persisted state | [0731](../spec/spec-0731-fail-closed-persistence-recovery.md) | Fixed | Failed async recovery restores the durable baseline, blocks mutations until coherent workspace/collab reload and worker confirmation, and validates identity/revisions |
| R24-02 rejected async mutations publish realtime effects | [0732](../spec/spec-0732-deferred-publication-until-durable.md) | Fixed | Realtime/CRDT/snapshot/comment/webhook effects are deferred until flush acknowledgement and discarded on rejection |
| R24-03 client drops identity before typed response decoding | [0733](../spec/spec-0733-decode-before-acknowledging-mutations.md) | Fixed | Pending intent completes only after valid typed decoding; corrupt/empty 2xx bodies preserve the key and retry replays |
| R24-04 comment recovery can return another identical comment | [0734](../spec/spec-0734-resource-bound-mutation-recovery.md) | Fixed | Outcomes record resource kind/id/revision, 410 exposes it, recovery fetches by id and legacy ambiguous outcomes stay errors |
| R24-05 reconciled intent remains pending forever | [0735](../spec/spec-0735-complete-reconciled-intent.md) | Fixed | Successful resource reconciliation completes the pending intent so a later identical submission creates a distinct resource |
| R24-06 different binary uploads reuse one identity | [0736](../spec/spec-0736-binary-aware-mutation-identity.md) | Fixed | Pending identity hashes method/path/raw bytes/session context; video and file upload builders include bytes before identity assignment |
| R24-07 interrupted fallback recovery can remove both public paths | [0737](../spec/spec-0737-idempotent-fallback-publication-recovery.md) | Fixed | Per-artifact roll-forward/rollback with synced journal preserves a verified pair across package/archive backup and install interruptions and repeated recovery |
| R24-08 accessible comparison omits remote content | [0738](../spec/spec-0738-accessible-conflict-comparison.md) | Fixed | Shared comparison projection exposes local/remote titles, block contents and differences to graphical preview and AccessKit nodes |
| R24-09 pending client identities retain payloads without bounds | [0739](../spec/spec-0739-bounded-pending-mutation-storage.md) | Fixed | Digest-keyed store enforces entry/byte/TTL budgets, fails closed at capacity, removes completed intents and exposes metrics |

## R25 disposition (specs 0741–0746)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R25-01 lost commit acknowledgement blocks server recovery | [0741](../spec/spec-0741-uncertain-commit-reconciliation.md) | Fixed | Recovery accepts ahead durable revisions only with matching identity/fingerprint/revisions, publishes deferred effects, confirms worker and replays after temporary reload outage/restart; unexplained ahead revisions stay rejected |
| R25-02 upload cleanup records creation outcome before upload exists | [0742](../spec/spec-0742-atomic-upload-cleanup-and-creation.md) | Fixed | Validation precedes cleanup; pruning and new upload commit once with outcome only with the upload; failure/validation retries create without 410 or duplicate outcome |
| R25-03 composite attachment comment retry duplicates comment/upload | [0744](../spec/spec-0744-recoverable-comment-submission.md) | Fixed | Explicit `CommentSubmission` operation id and bounded confirmed-upload reuse; public helper retry keeps same upload and pending comment identity, one upload/one comment |
| R25-04 stale pending identity confirms an unexecuted change | [0743](../spec/spec-0743-explicit-intent-lifecycle.md) | Fixed | Pending entries carry resource path; successful resource mutation supersedes older intents so resolve -> reopen -> resolve executes the new intent |
| R25-05 concurrent fallback publishers remove public paths | [0745](../spec/spec-0745-serialized-fallback-publishers.md) | Fixed | Shared cross-process publication lock covers POSIX/fallback recover-stage-move-cleanup; concurrent publisher waits, recovers after abrupt kill and repeated recovery verifies V7; journal records owner/pid |
| R25-06 E2EE conflict comparison is quadratic and uncached | [0746](../spec/spec-0746-linear-cached-conflict-comparison.md) | Fixed | Id-indexed linear block comparison preserving order, shared `Rc` cache keyed by page/edit/revision with explicit invalidation on edits/reloads/switches/lock |

## R26 disposition (specs 0748–0749)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R26-01 concurrent recovery with late commit loses confirmed page | [0748](../spec/spec-0748-persistence-barrier-and-outcome-unknown.md) | Fixed | Ordered worker barrier drains timed-out writes before durable read; OutcomeUnknown preserves recovery context/effects; monotonic confirmation rejects stale revisions; delayed commit survives independent mutation, upload, full persistence and restart |
| R26-02 late commit after timeout leaves server blocked | [0748](../spec/spec-0748-persistence-barrier-and-outcome-unknown.md) | Fixed | First timeout returns 503 with recovery context retained; retry waits for barrier, reconciles matching durable outcome/revisions, installs page and confirms exact durable revision |
| R26-03 HTTP-path invalidation duplicates blocks and undoes reactions | [0749](../spec/spec-0749-client-operation-identity-and-staged-uploads.md) | Fixed | Explicit operation slots supersede only same-field comment state; append block and reaction intents remain independent and retry replays instead of duplicating/toggling off |
| R26-04 interleaved submissions with same attachment duplicate comments | [0749](../spec/spec-0749-client-operation-identity-and-staged-uploads.md) | Fixed | Pending comment entries retain upload references; cache release occurs only when unreferenced; interleaved A/B retry yields two comments and one upload |
| R26-05 lost send/complete response duplicates uploads | [0749](../spec/spec-0749-client-operation-identity-and-staged-uploads.md) | Fixed | Staged upload progress records created/content-sent/completed upload and resumes from server status; both truncated send and complete retries yield one upload and one comment |
| R26-06 explicit identity removes automatic pending intent | [0749](../spec/spec-0749-client-operation-identity-and-staged-uploads.md) | Fixed | Completion/removal requires the effective request key to match stored pending key; explicit same-fingerprint operation leaves automatic pending entry intact and retry A replays |
| R26-07 attachment cache auxiliary queue grows without bound | [0749](../spec/spec-0749-client-operation-identity-and-staged-uploads.md) | Fixed | Cache entries/upload index/order queue stay synchronized on insert/remove/reinsert, stale order positions are removed and all structures are bounded by 256 entries |

## R27 disposition (specs 0751–0752)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R27-01 full writes during OutcomeUnknown remove persisted data | [0751](../spec/spec-0751-persistence-admission-and-source-revisions.md) | Fixed | Central write admission blocks `persist()`, `persist_collab()`, scheduled/collab/snapshot writes and desktop snapshots during non-Healthy recovery; delayed durable page survives full writes and retry recovers |
| R27-02 stale desktop snapshot overwrites recovered pages | [0751](../spec/spec-0751-persistence-admission-and-source-revisions.md) | Fixed | `WorkspaceSnapshotSubmission` validates workspace id and expected source revision; stale draft fails without removing recovered page, current-revision snapshot succeeds and survives restart |
| R27-03 blocking diagnostic reads exceed recovery deadline | [0751](../spec/spec-0751-persistence-admission-and-source-revisions.md) | Fixed | Synchronous diagnostic store reads removed from barrier timeout path; blocked read test returns 503 within deadline and retry recovers after unblock |
| R27-04 multi-field supersession undoes reactions/states | [0752](../spec/spec-0752-composite-operation-integrity.md) | Fixed | Supersession requires completed slots to cover every older intent slot; read-only update keeps pending read+reaction composite entry and retry preserves reaction and later read state |
| R27-05 eviction removes referenced upload and duplicates comments | [0752](../spec/spec-0752-composite-operation-integrity.md) | Fixed | Cache protects uploads referenced by pending operations, evicts only unprotected entries and applies `AttachmentCacheLimit` backpressure when all entries are protected |
| R27-06 reconstructed client loses intermediate upload progress | [0752](../spec/spec-0752-composite-operation-integrity.md) | Fixed | Submission progress writes directly to owning `created_upload`/`confirmed_upload`/state at each transition; reconstructed client resumes the same upload with one upload/comment |
| R27-07 reconciled upload leaves pending intent and blocks at capacity | [0752](../spec/spec-0752-composite-operation-integrity.md) | Fixed | Authoritative GET reconciles/removes pending send/complete intents before next stage; max-entry=1 recovery completes and pending entries return to zero |
| R27-08 confirmed comment retry completes upload again | [0752](../spec/spec-0752-composite-operation-integrity.md) | Fixed | Explicit `FileUpload.completed` skips redundant completion client-side and server `/complete` returns existing record without write/event; retry keeps workspace revision unchanged |

## R28 disposition (specs 0754–0759)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R28-01 incremental PATCH leaves desktop source revision stale | [0755](../spec/spec-0755-desktop-revision-propagation.md) | Fixed | Desktop `commit_edits` learns the local authoritative revision after successful incremental PATCH commits; headless UI regression edits the page then duplicates it and verifies the structural snapshot persists |
| R28-02 V1/V2 full replace accepts stale workspace snapshots | [0756](../spec/spec-0756-revision-guarded-workspace-replacements.md) | Fixed | V1/V2 replacements require the current same-workspace revision, reject stale snapshots without mutation and accept current ones; remote page/CRDT saves propagate authoritative revisions |
| R28-03 snapshot submission ignores coherence and operation id | [0756](../spec/spec-0756-revision-guarded-workspace-replacements.md) | Fixed | `WorkspaceSnapshotSubmission` rejects contradictory `expected_revision`/`workspace.version`, empty ids and conflicting id reuse; identical operation id replays without another revision bump |
| R28-04 replayed mutation returns historical DTO projection | [0757](../spec/spec-0757-replayed-projection-refresh.md) | Fixed | Replay-aware client refetches current comment state after stored receipt replay; regression returns newer `read=false` projection with reaction preserved after a lost composite response plus intervening update |
| R28-05 lost upload creation response duplicates upload after rebuild | [0758](../spec/spec-0758-upload-stage-identity-and-file-change.md) | Fixed | Submission-owned create/complete operation ids replay committed upload creation across reconstructed clients; regression yields one upload/comment |
| R28-06 desktop/worker bypass composite comment submissions | [0759](../spec/spec-0759-desktop-comment-submission-ownership.md) | Fixed | Intent-keyed `CommentSubmission` state is retained by the application; local and worker flows execute `submit_comment_submission`, return updated state on errors and deduplicate uploads; architecture guard forbids direct UI helper calls |
| R28-07 retry rereads changed file and strands send intent | [0758](../spec/spec-0758-upload-stage-identity-and-file-change.md) | Fixed | Submission stores the original send fingerprint and attachment digest; regression changes the local file after an accepted send at capacity 1 and reconciles to zero pending entries with one upload/comment |
| R28-08 visual matrix date and locale poison cascade | [0754](../spec/spec-0754-visual-matrix-determinism.md) | Fixed | Canonical media name asserted by prefix/eight-digit date/extension; poison-recovering visual locale lock; all 20 visual matrix scenarios pass |

## R29 disposition (specs 0761–0775)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R29-01 revision propagation can erase concurrent edits | [0761](../spec/spec-0761-content-bound-revisions-and-reconciliation.md) | Fixed | `Workspace.revision_digest` binds revision to content across JSON/SQLite/PostgreSQL; stale content replacements rejected without mutation; peer confirmation reconciliation preserves peer pages and local drafts through SQLite restart |
| R29-02 desktop snapshot and idempotency receipt are not atomic | [0762](../spec/spec-0762-atomic-snapshot-outcome.md) | Fixed | Snapshot submission uses the transactional mutation-outcome path; injected page-write and outcome-insert failures roll back together and retry persists once after SQLite reopen |
| R29-03 upload recovery associates old bytes with new content | [0763](../spec/spec-0763-attachment-content-identity.md) | Fixed | Submission retains original cache key/digest/length; regression proves original upload keeps A bytes and changed file B creates a distinct upload with B bytes |
| R29-04 failed projection refresh allows repeating reaction/state | [0764](../spec/spec-0764-projection-pending-recovery.md) | Fixed | Replayed receipt keeps pending identity until refresh succeeds; refresh outage returns error, retry refetches current `read=false`/reaction projection and completes with zero residual entries |
| R29-05 comment creation returns historical projection on refresh failure | [0764](../spec/spec-0764-projection-pending-recovery.md) | Fixed | Historical fallback removed for automatic and composite comment creation; resolve-after-lost-create regression returns error during refresh outage and resolved comment on retry |
| R29-06 second remote structural save uses old revision | [0765](../spec/spec-0765-centralized-desktop-confirmations.md) | Fixed | Remote replace/save confirmation updates active/committed revision+digest and reconciles fetched workspace; local duplicate uses incremental command; remote confirmation tests retained |
| R29-07 local comment creation leaves next snapshot stale | [0765](../spec/spec-0765-centralized-desktop-confirmations.md) | Fixed | `apply_confirmed_local_revision` propagates local server revision+digest after comment/upload/page mutations and incremental commits; local comment/page regression matrix passes |
| R29-08 UI submission registry unbounded and unscoped | [0766](../spec/spec-0766-bounded-comment-submission-registry.md) | Fixed | `CommentSubmissionRegistry` uses scoped digest keys, 64-entry/512-KiB/24-h bounds, in-flight protection, settled eviction, expiry, permanent-error discard, cancellation and content-free stats |
| R29 roadmap hardening | [0767](../spec/spec-0767-incremental-duplicate-move-reorder.md), [0768](../spec/spec-0768-incremental-delete-restore-structure.md), [0769](../spec/spec-0769-shared-transactional-conformance.md), [0770](../spec/spec-0770-persistence-coordinator-modules.md), [0771](../spec/spec-0771-consecutive-failure-matrix.md), [0772](../spec/spec-0772-revision-receipt-traffic-benchmark.md), [0773](../spec/spec-0773-release-e2ee-accesskit-mls-benchmark.md), [0774](../spec/spec-0774-operational-validation.md) | Implemented / measured with recorded gaps | Incremental page commands, shared transactional conformance, persistence module split, failure matrix, revision/receipt/traffic and release benchmarks, Restic/Docker operational checks and honest unrun external/release entries |

## R30 disposition (specs 0776–0794)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R30-01 destructive page reorder | [0776](../spec/spec-0776-transactional-page-reorder.md) | Fixed | Cardinality/uniqueness/membership validated before mutation; rejected duplicate/unknown/short/long permutations preserve five pages/blocks/comments/version/digest through later write and SQLite reopen |
| R30-02 reconciliation lost same-page edits | [0777](../spec/spec-0777-three-way-reconciliation.md) | Fixed | Three-way merge by page fields/block ids/entities; independent peer title plus local favorite/block addition merge and same-field divergence reports explicit conflict with local draft |
| R30-03 rejected snapshot remains in memory/reappears | [0778](../spec/spec-0778-rejected-snapshot-recovery.md) | Fixed | Failure latch blocks full persist; same-instance retry reloads durable baseline, clears failed worker state and persists once with outcome |
| R30-04 PATCH confirmation failure overwrites peer edit | [0779](../spec/spec-0779-page-patch-revision-confirmation.md) | Fixed | Page edit token rejects stale PATCH; returned tokens propagate; post-PATCH snapshot confirmation retries read only; peer title/favorite survive reopen |
| R30-05 duplicate immediately after typing copies old content | [0780](../spec/spec-0780-duplicate-after-pending-edits.md) | Fixed | Duplicate flushes/deferred until source baseline confirmed; immediate Ctrl+D UI regression copies freshly typed title into persisted copy |
| R30-06 trash → restore → trash replays old receipt | [0781](../spec/spec-0781-logical-slot-supersession.md) | Fixed | Logical slots for trash/restore/delete/move/reorder; lost-ack regression executes fresh second trash and leaves page trashed |
| R30-07 uncertain submission evicted and duplicates comment | [0782](../spec/spec-0782-comment-submission-lifecycle-budget.md) | Fixed | OutcomeUnknown and in-flight submissions protected from eviction/expiry; resumable same operation id; over-budget progress preserves prior idempotent snapshot |
| R30-08 store_failure exceeds byte budget | [0782](../spec/spec-0782-comment-submission-lifecycle-budget.md) | Fixed | Progress delta accounting evicts only settled entries and enforces max bytes; over-budget progress rejected while keeping original submission |
| R30-09 restore loses ChildPage markers | [0783](../spec/spec-0783-restore-recomposes-subpage-markers.md) | Fixed | Restore recomposes missing parent/nested markers idempotently; double restore yields exactly one marker per relationship |
| R30-10 remote comment errors stringified/cancellation unused | [0784](../spec/spec-0784-typed-comment-errors.md) | Fixed | Shared typed permanent/retryable `CommentOperationError` through remote worker; permanent errors cancel retained submissions, retryable keep unknown outcome |
| R30-11 benchmark/architecture methodology | [0785](../spec/spec-0785-shared-confirmation-controller.md), [0786](../spec/spec-0786-v2-editor-commit-paths.md), [0787](../spec/spec-0787-persistence-module-split.md), [0788](../spec/spec-0788-expanded-transactional-conformance.md), [0789](../spec/spec-0789-parametrized-failure-matrix.md), [0790](../spec/spec-0790-benchmark-methodology-fixes.md), [0791](../spec/spec-0791-release-incremental-mutation-benchmark.md), [0792](../spec/spec-0792-release-benchmark-results.md), [0793](../spec/spec-0793-external-r30-regressions.md) | Implemented / measured / verified | Shared confirmation controller, v2 editor writes, persistence admission/worker/recovery split, expanded SQLite/PostgreSQL conformance, 4x4 failure matrix, coherent benchmark methodology and recorded default release/revision/10k-mutation results, real Restic and external PostgreSQL/Redis smoke passed |
| R30 ledger | [0794](../spec/spec-0794-r30-ledger-and-adr031.md) | Complete | Requirements, spec index, changelog, current open findings, study guide and ADR-031 updated with honest residual gaps |


## R31 disposition (specs 0795–0818)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R31-01 snapshot queue dependencies | [0795](../spec/spec-0795-snapshot-dependency-ordering.md) | Fixed | One pending structural snapshot via `pending_snapshots`; full-snapshot failure marks later queued writes/collab blocked until coherent baseline recovery |
| R31-02 centralized page edit revisions | [0796](../spec/spec-0796-centralized-page-edit-revision.md) | Fixed | Copy-on-write `edit_revision_baseline` plus `WorkspaceMutationPlan`; CRDT, structural, block/property, import and replacement writes advance page tokens and reject stale PATCH copies |
| R31-03 structural persistence scope | [0797](../spec/spec-0797-structural-full-persistence.md), [0806](../spec/spec-0806-structural-adapter-conformance.md) | Fixed | Explicit `write_structural`/full snapshot persistence for create/delete/duplicate/move/trash/restore/reorder while cluster scope resolves page diffs; shared structural conformance on SQLite and PostgreSQL |
| R31-04 reconciliation order | [0798](../spec/spec-0798-reconciliation-order-merge.md), [0808](../spec/spec-0808-deterministic-property-tests.md) | Fixed | Three-way `merge_order` preserves remote reorders/insertions and reports `order` conflicts; deterministic property tests assert identity/local preservation |
| R31-05 conflict autosave suspension | [0799](../spec/spec-0799-conflict-autosave-suspension.md), [0810](../spec/spec-0810-shared-conflict-resolution-policy.md) | Fixed | `EditorSaveState`/confirmation gate suspends autosave; shared `ConflictPolicy`/`ConflictResolution` drives conventional and E2EE keep-local/keep-remote resolution |
| R31-06 descendant lifecycle supersession | [0800](../spec/spec-0800-descendant-lifecycle-supersession.md) | Fixed | Confirmed subtree trash/restore/delete supersedes all affected pending lifecycle slots while preserving unrelated slots |
| R31-07 attempt/outcome separation | [0801](../spec/spec-0801-attempt-outcome-separation.md) | Fixed | Registry tracks `attempt_in_flight` separately from `outcome_unknown`; retries cannot downgrade prior uncertainty or lose protection |
| R31-08 recovery metadata reserve | [0802](../spec/spec-0802-recovery-metadata-reserve.md) | Fixed | 512-byte recovery metadata reserve keeps upload/comment progress within initial budget and resumes after local file moves |
| R31-09 local comment error classification | [0803](../spec/spec-0803-local-comment-error-classification.md) | Fixed | `LocalRejected` classifies missing-token/encode/missing-file failures; fresh local failures discard, prior unknown stays protected |
| R31-10 non-creating edits above limit | [0804](../spec/spec-0804-v2-non-creating-edits-above-limit.md) | Fixed | Block limit only applies when `additional > 0`; title/favourite/text/remove edits above threshold pass while excess creation stays 403 |
| Shared mutation plan and tests | [0805](../spec/spec-0805-shared-entity-mutation-plan.md), [0807](../spec/spec-0807-heterogeneous-failure-matrix.md), [0808](../spec/spec-0808-deterministic-property-tests.md) | Implemented | Shared entity plan consumed by revision/persistence scope; heterogeneous failure chains and generated reconciliation/persistence properties pass |
| Incremental confirmation and performance | [0809](../spec/spec-0809-incremental-remote-confirmation.md), [0812](../spec/spec-0812-release-remote-save-benchmark.md), [0813](../spec/spec-0813-concurrent-write-contention-benchmark.md) | Implemented / measured | Incremental `/api/v2/workspace/confirmation` with remote cursor/reset fallback; release remote save 10000-page run request 1049 B, confirmation 191430 B vs 10.37 MB workspace, p50 19.757 ms; inclusive SQLite contention 4 threads p50 3.874 ms / p95 51.197 ms |
| Operational capacity and restore integrity | [0811](../spec/spec-0811-operational-capacity-adr.md), [0814](../spec/spec-0814-semantic-restore-integrity.md) | Implemented / fixed | ADR-033 replaces commercial-plan product semantics with deployment capacity; restore verifies digest, tree/trash, markers, uploads and comment attachment references before publish |
| External and platform validation | [0815](../spec/spec-0815-external-r31-regressions.md), [0816](../spec/spec-0816-native-platform-validation.md), [0817](../spec/spec-0817-traceable-artifact-publication.md) | Verified with recorded gaps | External PostgreSQL/Redis/Docker smoke 4+53+1 tests and image `/ready`; physical SM-X230 package clean install/launch/first-frame/logcat; Linux + Android Redis/PostgreSQL node failover incl. desktop shutdown and tablet continuing; traceable package manifest binding tested APK; Windows native unrun |
| R31 ledger | [0818](../spec/spec-0818-r31-ledger-and-storage-reevaluation.md) | Complete | R31 disposition, ADR-031 R31 amendment, study-guide R31 section, final gate regressions fixed and full quality/all-targets/external/Restic/benchmark evidence recorded |


## R32 disposition (specs 0819–0838)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R32-01 incomplete incremental confirmation | [0819](../spec/spec-0819-incremental-confirmation-entity-scope.md), [0820](../spec/spec-0820-confirmation-digest-and-cursor.md) | Fixed | Per-sequence `WorkspaceMutationPlan` scope includes trashed descendants, markers, moves, duplicates; reconstruction recomputes digest, rejects tamper and advances cursor only after verified install; 36-step sequence confirms equality every step |
| R32-02 edit-revision regression on replace | [0821](../spec/spec-0821-server-owned-edit-revisions.md) | Fixed | Server owns monotonic revisions from persisted baseline regardless of incoming token; stale PATCH rejected after replacement; unchanged revisions preserved/new pages normalized |
| R32-03 unrestorable descendant restore | [0822](../spec/spec-0822-ancestor-coherent-restore.md), [0823](../spec/spec-0823-shared-workspace-integrity.md), [0824](../spec/spec-0824-backup-semantic-verification.md) | Fixed | Descendant restore activates required ancestors, preserves sibling trash and markers; shared integrity validator wired to replacement/import/snapshot/restore; backup validates digest/hierarchy before publication |
| R32-04 repeated confirmation cleared conflict | [0825](../spec/spec-0825-persistent-conflict-state.md), [0830](../spec/spec-0830-shared-editing-cycle.md) | Fixed | Conflicts persist across confirmations with base/local/remote/revision context until explicit clear; shared editing/recovery cycle preserves absorbing states |
| R32-05 KeepRemote left deleted page / coarse resolution | [0826](../spec/spec-0826-resource-field-conflict-resolution.md) | Fixed | Pure resolver applies only conflicted fields/blocks/order/entities/deletions, preserves independent edits, verifies postcondition/integrity and reidentifies save-as-copy references |
| R32-06 no conventional conflict UI/accessibility | [0827](../spec/spec-0827-conventional-conflict-ui.md), [0828](../spec/spec-0828-accessible-conflict-resolution.md) | Fixed | Localized panel compares versions, confirms remote discard, supports keep-local/remote/save-copy; AccessKit tree/actions and keyboard shortcuts cover same flow |
| R32-07 PostgreSQL/Tokio panic and logs | [0831](../spec/spec-0831-postgres-tokio-drop-panic.md), [0832](../spec/spec-0832-preserved-node-logs-and-panic-detection.md), [0833](../spec/spec-0833-shared-redis-quota-and-client-failover.md) | Fixed | Backtrace traced to sync Postgres drop in Tokio task; deferred pool disposal + weak webhook worker eliminate panic; numbered run logs and panic detection; shared Redis 10-request quota 6+4/429/reset and real client failover pass |
| R32-08 evidence did not certify packaged bytes | [0834](../spec/spec-0834-artifact-bound-operational-evidence.md) | Fixed | Evidence bundle under commit/APK hash includes runtime/summary/logs/checksums; final package verify reports physical APK and operational Android server matching published bytes |
| Roadmap tests, benchmarks, physical protocol | [0835](../spec/spec-0835-deterministic-sequence-invariants.md), [0836](../spec/spec-0836-confirmation-validation-and-independent-writers.md), [0837](../spec/spec-0837-android-physical-protocol-and-recovery.md) | Implemented / verified | Deterministic sequence invariants memory/SQLite/PostgreSQL; validated confirmation benchmark with phase/p99/fallback and independent SQLite writers; current SM-X230 lifecycle protocol and final Linux+Android quota/recovery rehearsal |
| R32 ledger and publication criteria | [0838](../spec/spec-0838-r32-ledger-and-publication-criteria.md) | Complete | R32 disposition, ADR-031 R32 amendment, study-guide section, final package evidence binding, publication criteria and full final gates recorded |

## R33 disposition (specs 0839–0858)

| Finding | Spec | Status | Evidence |
| --- | --- | --- | --- |
| R33-01 parent/structural admission and integrity | [0839](../spec/spec-0839-page-parent-mutation-admission.md), [0840](../spec/spec-0840-patch-structural-field-admission.md), [0843](../spec/spec-0843-shared-mutation-pipeline.md) | Fixed | Create/move reject trashed or missing parents before mutation; conventional PATCH rejects parent/trashed structural fields and validates page candidate against shared integrity; create/update/move/duplicate use one admission pipeline |
| R33-02 recreated page edit-revision tombstone | [0841](../spec/spec-0841-recreated-page-edit-revision-tombstone.md) | Fixed | Deleted page revisions persist as tombstones; recreated ids start above prior revisions and reject pre-delete PATCH tokens |
| R33-03 durable E2EE conflict-copy recovery | [0845](../spec/spec-0845-durable-e2ee-conflict-copy-pending.md), [0846](../spec/spec-0846-idempotent-conflict-copy-recovery.md) | Fixed | Pending encrypted copy record and original draft survive restart until persisted copy confirmation; cleanup is idempotent without duplicate copy or resurrected conflict |
| R33-04 mutation response normalization and conformance | [0842](../spec/spec-0842-normalized-mutation-responses.md), [0843](../spec/spec-0843-shared-mutation-pipeline.md), [0844](../spec/spec-0844-mutation-response-conformance.md) | Fixed | No-op PATCH keeps revision; create/duplicate/import initialize revision before response/outcome; responses equal GET, keyed replay, SQLite reopen and backup/restore |
| R33-05 successive conflict normalization | [0848](../spec/spec-0848-normalize-successive-conflicts.md) | Fixed | Page/block deletion supersedes prior field/block conflicts; title conflict followed by remote deletion resolves KeepRemote without retaining deleted page |
| R33-06 MLS recipient local draft recovery | [0847](../spec/spec-0847-mls-recipient-local-draft-recovery.md) | Fixed | Per-device private local draft key encrypts/restores conflict drafts and pending copies when workspace content key is unavailable |
| R33-07 evidence validation and atomic run history | [0852](../spec/spec-0852-validate-evidence-results-and-protocol.md), [0853](../spec/spec-0853-atomic-evidence-run-history.md) | Fixed | Bind/verify require protocol v1, passed status and all required checks; failed/incomplete evidence rejected; run staging + atomic rename preserves prior runs |
| R33-08 gate whitespace and evidence sanitization | [0851](../spec/spec-0851-restore-gate-and-sanitize-evidence.md) | Fixed | Raw physical logs removed from current tree; public bundles filter application logs, remove serial/absolute paths and normalize whitespace; committed-range whitespace gate passes |
| R33-09 per-frame private draft reads | [0850](../spec/spec-0850-event-driven-draft-lookup.md) | Fixed | Per-page lookup states, one-shot copy index and cached local key yield zero private reads across stable frames; pending-copy lookup waits for catalog load after restart |
| R33-10 typed conflict projection and copy capability | [0849](../spec/spec-0849-typed-conflict-projection.md) | Fixed | `ConflictTarget` drives accurate local/remote values for all page/workspace/block/property/collection targets; SaveAsCopy enabled only for supported page conflicts |
| Physical Android edit/recovery/conflict validation | [0854](../spec/spec-0854-physical-edit-recovery-conflict.md) | Verified | Automated SM-X230 protocol with disposable server and controllable proxy passed IME edit immediate force-stop, background/resume, offline retry and non-overlapping remote merge on clean R33 package |
| Deterministic adapter matrix | [0855](../spec/spec-0855-deterministic-sequence-matrix.md) | Verified | Shared 36-step runner asserts response-GET/integrity/digest/revision/confirmation invariants on memory, SQLite, HTTP and PostgreSQL |
| E2EE frame/confirmation/subtree benchmarks | [0856](../spec/spec-0856-e2ee-frame-confirmation-subtree-benchmarks.md) | Measured | Release matrix covers encrypted editor frames, accumulated confirmation bytes/timing/equality and large subtree trash/restore/move/delete |
| Maintenance/worker/prolonged outage rehearsal | [0857](../spec/spec-0857-maintenance-worker-prolonged-outage-rehearsal.md) | Verified | PostgreSQL test and Docker two-node rehearsal verify deferred cleanup/publication pruning, expired worker lease generation takeover and 4 s full-cluster outage recovery |
| R33 ledger and final gates | [0858](../spec/spec-0858-r33-ledger-and-final-gates.md) | Complete | R33 disposition, ADR-031 amendment, study-guide section, clean package evidence bundle `evidence/118b1b1a.../9cf2f480.../r33-final/` and post-commit gates recorded |
