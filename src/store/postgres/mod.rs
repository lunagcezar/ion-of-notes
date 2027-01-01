//! PostgreSQL adapters for workspace, collaboration and auth (spec-137).
//!
//! Enabled with `--features postgres`; selected at startup through
//! `ION_OF_NOTES_POSTGRES_URL`. Modules separate ordered migrations, snapshots,
//! atomic initialization, row-scoped workspace persistence, collaboration
//! history, cluster documents/fencing and auth.

mod authentication;
mod cluster_documents;
mod collaboration;
mod fencing;
mod initialization;
mod migrations;
mod snapshots;
mod workspace;

use crate::collab::CollabState;
use crate::model::Workspace;
use crate::store::{CollabStore, WorkspaceStore};
use migrations::apply_postgres_migrations;
use postgres::{Client, NoTls};
use std::io;
use std::sync::Arc;
use std::time::Duration;
/// PostgreSQL implementation of the persistence and auth ports.
#[derive(Clone)]
pub struct PostgresStore {
    pool: Arc<crate::store::pool::Pool<Client>>,
}

impl PostgresStore {
    /// Connect and ensure the schema. Uses `ION_OF_NOTES_POSTGRES_POOL_SIZE`
    /// (default 8) and a 5 s acquire timeout for pooled connections.
    pub fn open(url: &str) -> io::Result<Self> {
        let max = std::env::var("ION_OF_NOTES_POSTGRES_POOL_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| (1..=64).contains(value))
            .unwrap_or(8);
        let url = url.to_string();
        let factory_url = url.clone();
        let pool = crate::store::pool::Pool::with_deadline_factory(
            max,
            Duration::from_secs(5),
            move |remaining| {
                let budget = remaining
                    .min(Duration::from_secs(5))
                    .max(Duration::from_millis(1));
                let mut config = factory_url
                    .parse::<postgres::Config>()
                    .map_err(io::Error::other)?;
                config.application_name("ion-of-notes");
                let configured = config
                    .get_connect_timeout()
                    .copied()
                    .unwrap_or(Duration::from_secs(5));
                let connect_timeout = configured.min(budget).max(Duration::from_millis(1));
                config.connect_timeout(connect_timeout);
                let configured_tcp = config
                    .get_tcp_user_timeout()
                    .copied()
                    .unwrap_or(Duration::from_secs(5));
                let tcp_timeout = configured_tcp.min(budget).max(Duration::from_millis(1));
                config.tcp_user_timeout(tcp_timeout);
                config.connect(NoTls).map_err(io::Error::other)
            },
            |client| !client.is_closed(),
        );
        pool.defer_runtime_drops();
        {
            let mut client = pool.checkout()?;
            apply_postgres_migrations(&mut client)?;
        }
        let _ = url;
        Ok(Self { pool })
    }

    /// Shared connection pool for cluster coordination adapters.
    pub(crate) fn pool(&self) -> Arc<crate::store::pool::Pool<Client>> {
        Arc::clone(&self.pool)
    }

    /// Shared coordination adapters backed by the same PostgreSQL pool.
    #[cfg(feature = "postgres")]
    pub fn shared_adapters(&self) -> crate::cluster::PostgresSharedAdapters {
        crate::cluster::PostgresSharedAdapters::from_store(self)
    }
}

impl WorkspaceStore for PostgresStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        self.persist_workspace(workspace)
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        self.load_workspace()
    }
}

impl CollabStore for PostgresStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        self.persist_collab(state)
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        self.load_collab()
    }
}
