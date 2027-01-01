# Spec 0831: Fix PostgreSQL/Tokio drop panic

## Purpose and scope

Close R32-07 root cause. Obtain the real panic backtrace (the synchronous
`postgres::Client::drop` calls its internal runtime `block_on`), then make the
PostgreSQL connection pool dispose connections on a dedicated standard thread
when released inside a Tokio runtime. Also make the webhook worker hold a weak
server reference so runtime shutdown cannot drop the last server/pool on a
Tokio worker thread.

## Evidence used

- R32 Linux node log panic `Cannot start a runtime from within a runtime`.
- Reproduced with `RUST_BACKTRACE=1`; stack ends in
  `Pool<postgres::Client>::drop` from `spawn_webhook_worker` task shutdown.
- New opt-in regression in `tests/postgres_store.rs`.

## Acceptance criteria

- **Given** a PostgreSQL pool/store dropped inside `runtime.block_on`, **then**
  no panic occurs and connections are disposed outside the runtime.
- **Given** the server runtime shuts down with webhook worker active, **then**
  the worker does not hold a strong `Arc<Mutex<WorkspaceServer>>`.
- **Given** normal pool checkout/invalid connection replacement, **then**
  invalid synchronous clients are also disposed safely.

## Test scenarios

- `tests/postgres_store.rs::postgres_pool_drops_safely_inside_tokio_runtime`
- Existing PostgreSQL adapter/multi-node suites and server startup smoke.

## Plan and task list

1. Add a red test dropping a Postgres pool inside Tokio runtime.
2. Add deferred runtime drop mode to `Pool<T>` and enable it for Postgres;
   ensure idle, invalid, checked-out and pool-drop paths use it.
3. Hold webhook server weakly and verify regression, then commit.

## Verification

- Red regression reproduced `Cannot start a runtime from within a runtime` and
  failed the opt-in PostgreSQL test.
- Green with disposable PostgreSQL: regression passed; pool drops deferred to
  `ion-pool-drop` standard thread. Panic stack identified exact server task
  lifecycle and webhook worker was changed to weak references.
