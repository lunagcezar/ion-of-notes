# Spec 557 - Periodic background cluster maintenance with resumable progress

## Purpose and scope

Close the startup/caller-driven maintenance residual from specs 545-547.
Startup maintenance and explicit admin calls pruned expired publication
identities and recovered deferred ownership cleanup, but a long-running server
had no periodic background runner. Add a bounded resumable maintenance adapter
contract, attach it to PostgreSQL servers, and run it periodically from the web
router without holding the shared server mutex.

## Acceptance criteria

- `cluster::ClusterMaintenance` defines
  `run_cluster_maintenance(after_workspace: Option<&str>) ->
  io::Result<ClusterMaintenanceReport>`; the report carries
  `deferred_cleanups_resolved`, `publications_deleted`, `next_cursor` and
  `has_more`.
- `PostgresSharedAdapters` implements `ClusterMaintenance`: one slice resolves
  durable/in-memory deferred ownership cleanups and runs budgeted publication
  pruning from the supplied workspace cursor with a 5-second slice time budget,
  returning resumable progress.
- `WorkspaceServer` can attach a maintenance adapter with
  `attach_cluster_maintenance` (default interval from
  `ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS`, default 60 s) or
  `attach_cluster_maintenance_with_interval`, exposes
  `cluster_maintenance`/interval accessors and a direct
  `run_cluster_maintenance` entry point. PostgreSQL server composition attaches
  the shared adapters for both single-node PostgreSQL and clustered servers.
- `router_with_server` spawns a Tokio background task when maintenance is
  attached. Each tick briefly clones the maintenance handle from the server
  under the lock, releases the lock, runs one slice on the blocking pool, logs
  errors for retry and persists `next_cursor` across ticks while `has_more` is
  true, resetting when a sweep completes. Task lifetime follows a weak server
  reference.
- Regression
  `tests/web.rs::cluster_maintenance_runs_periodically_and_resumes_cursor`
  proves the router spawns the periodic task, passes no cursor on the first
  slice and resumes with the returned cursor on the next slice.
- Regression
  `tests/multi_node_postgres/ownership.rs::postgres_cluster_maintenance_recovers_deferred_and_prunes_publications`
  proves one adapter slice clears exact durable deferred workspace ownership,
  prunes expired publication identities, protects pending identities and
  records recovery metrics.

## Design

`src/cluster/mod.rs` owns the trait/report; `src/cluster/postgres/mod.rs`
implements it; `src/server.rs`/`src/server/cluster.rs` store and expose the
adapter; `src/app.rs` attaches it; `src/server/web/mod.rs` runs the resumable
background loop. Existing startup sweep and explicit methods remain available.

## Verification

Both regressions pass, along with fmt, clippy in default/core and
postgres,redis matrices, and the full test/docs gates.

## Residual limitations

Maintenance runs per server process at a configurable interval; a deployment
that disables the router background task can still invoke the direct API or
rely on startup/maintenance call sites.
