//! Workspace-scoped PostgreSQL content object storage.

use super::super::ContentStore;
use super::super::content::{validate_id, validate_workspace_id};
use super::PostgresSharedAdapters;
use super::database_time::from_i64;
use std::io;

impl ContentStore for PostgresSharedAdapters {
    fn health(&self) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .query("SELECT last_seq FROM cluster_event_sequences LIMIT 0", &[])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn put(&self, workspace_id: &str, upload_id: &str, bytes: &[u8]) -> io::Result<()> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO cluster_content_objects (workspace_id, upload_id, bytes)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (workspace_id, upload_id) DO UPDATE SET bytes = EXCLUDED.bytes",
                &[&workspace_id, &upload_id, &bytes],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn get(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<Vec<u8>>> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT bytes FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| row.get(0)))
    }

    fn len(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<u64>> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT COALESCE(size_bytes, octet_length(bytes)::bigint)
                 FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| from_i64(row.get(0))))
    }

    fn delete(&self, workspace_id: &str, upload_id: &str) -> io::Result<()> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "DELETE FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn list(&self, workspace_id: &str) -> io::Result<Vec<String>> {
        validate_workspace_id(workspace_id)?;
        let mut client = self.pool.checkout()?;
        let rows = client
            .query(
                "SELECT upload_id FROM cluster_content_objects
                 WHERE workspace_id = $1 ORDER BY upload_id",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?;
        Ok(rows.into_iter().map(|row| row.get(0)).collect())
    }

    fn read_range(
        &self,
        workspace_id: &str,
        upload_id: &str,
        offset: u64,
        len: usize,
    ) -> io::Result<Option<Vec<u8>>> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        let start = i32::try_from(offset.saturating_add(1)).unwrap_or(i32::MAX);
        let count = i32::try_from(len).unwrap_or(i32::MAX);
        let row = client
            .query_opt(
                "SELECT substring(bytes from $3::integer for $4::integer)
                 FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id, &start, &count],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| row.get(0)))
    }
}
