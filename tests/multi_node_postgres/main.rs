//! PostgreSQL shared coordination adapters and multi-node server integration
//! (spec 472). The tests are opt-in: set `ION_OF_NOTES_POSTGRES_TEST_URL` to a
//! disposable database and run with `--test-threads=1`. Scenarios are grouped
//! by responsibility under `tests/multi_node_postgres/` (spec 550).

#![cfg(feature = "postgres")]

#[path = "../common/mod.rs"]
mod common;
mod coordination;
mod migrations;
mod ownership;
mod persistence;
mod retention;
mod support;
