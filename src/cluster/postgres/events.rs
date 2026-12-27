//! Durable ordered cluster event log, publication identities and subscriptions.

use super::PostgresSharedAdapters;
use super::database_time::{db_now_ms, from_i64, to_i64};
use crate::cluster::events::{
    ClusterEvent, ClusterEventBus, ClusterPublication, ClusterSubscriptionEvent, EventEnvelope,
    EventPage,
};
use postgres::IsolationLevel;
use std::io;
use tokio::sync::broadcast;

impl PostgresSharedAdapters {
    fn publish_envelope(
        &self,
        workspace_id: &str,
        event: &ClusterEvent,
        publication_id: Option<&str>,
    ) -> io::Result<u64> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        Self::advisory_lock(&mut transaction, workspace_id)?;
        if let Some(id) = publication_id {
            if let Some(row) = transaction
                .query_opt(
                    "SELECT seq FROM cluster_event_publications
                     WHERE workspace_id = $1 AND publication_id = $2",
                    &[&workspace_id, &id],
                )
                .map_err(io::Error::other)?
            {
                let seq = from_i64(row.get(0));
                transaction.commit().map_err(io::Error::other)?;
                return Ok(seq);
            }
            // A schema-v7 node can still publish after this node applied
            // schema v8/v9. Recover the retained event's original sequence
            // and record its identity instead of attempting a duplicate insert
            // that would violate cluster_events(workspace_id, publication_id)
            // (spec 485).
            if let Some(row) = transaction
                .query_opt(
                    "SELECT seq FROM cluster_events
                     WHERE workspace_id = $1 AND publication_id = $2",
                    &[&workspace_id, &id],
                )
                .map_err(io::Error::other)?
            {
                let seq = from_i64(row.get(0));
                transaction
                    .execute(
                        "INSERT INTO cluster_event_publications
                            (workspace_id, publication_id, seq, recorded_at_ms)
                         VALUES ($1, $2, $3,
                            (extract(epoch FROM clock_timestamp()) * 1000)::bigint)
                         ON CONFLICT (workspace_id, publication_id) DO NOTHING",
                        &[&workspace_id, &id, &to_i64(seq)],
                    )
                    .map_err(io::Error::other)?;
                transaction.commit().map_err(io::Error::other)?;
                return Ok(seq);
            }
        }
        let seq = from_i64(
            transaction
                .query_one(
                    "INSERT INTO cluster_event_sequences (workspace_id, last_seq)
                     VALUES ($1, 1)
                     ON CONFLICT (workspace_id) DO UPDATE SET
                         last_seq = cluster_event_sequences.last_seq + 1
                     RETURNING last_seq",
                    &[&workspace_id],
                )
                .map_err(io::Error::other)?
                .get(0),
        );
        let json = serde_json::to_string(event).map_err(io::Error::other)?;
        if let Some(id) = publication_id {
            transaction
                .execute(
                    "INSERT INTO cluster_event_publications
                        (workspace_id, publication_id, seq, recorded_at_ms)
                     VALUES ($1, $2, $3,
                        (extract(epoch FROM clock_timestamp()) * 1000)::bigint)",
                    &[&workspace_id, &id, &to_i64(seq)],
                )
                .map_err(io::Error::other)?;
        }
        transaction
            .execute(
                "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
                 VALUES ($1, $2, $3, $4)",
                &[&workspace_id, &to_i64(seq), &publication_id, &json],
            )
            .map_err(io::Error::other)?;
        let cutoff = to_i64(seq).saturating_sub(self.event_capacity as i64);
        transaction
            .execute(
                "DELETE FROM cluster_events WHERE workspace_id = $1 AND seq <= $2",
                &[&workspace_id, &cutoff],
            )
            .map_err(io::Error::other)?;
        let now_ms = db_now_ms(&mut transaction)?;
        let retention_cutoff = now_ms.saturating_sub(self.publication_retention_ms);
        transaction
            .execute(
                "DELETE FROM cluster_event_publications p
                 WHERE p.workspace_id = $1
                   AND p.recorded_at_ms < $2
                   AND NOT EXISTS (
                       SELECT 1 FROM cluster_publications c
                       WHERE c.workspace_id = p.workspace_id
                         AND c.publication_id = p.publication_id
                   )",
                &[&workspace_id, &to_i64(retention_cutoff)],
            )
            .map_err(io::Error::other)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(seq)
    }
}

impl ClusterEventBus for PostgresSharedAdapters {
    fn publish(&self, workspace_id: &str, event: ClusterEvent) -> io::Result<u64> {
        self.publish_envelope(workspace_id, &event, None)
    }

    fn publish_record(&self, workspace_id: &str, record: &ClusterPublication) -> io::Result<u64> {
        self.publish_envelope(workspace_id, &record.event, Some(&record.id))
    }

    fn resume(&self, workspace_id: &str, since: u64, limit: usize) -> io::Result<EventPage> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let latest = transaction
            .query_opt(
                "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .map(|row| from_i64(row.get(0)))
            .unwrap_or(0);
        let min_seq = transaction
            .query_one(
                "SELECT MIN(seq) FROM cluster_events WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .get::<_, Option<i64>>(0)
            .map(from_i64);
        let reset_required =
            since > latest || min_seq.is_some_and(|earliest| since.saturating_add(1) < earliest);
        let events = if reset_required {
            Vec::new()
        } else {
            let limit = i64::try_from(limit.max(1)).unwrap_or(i64::MAX);
            let rows = transaction
                .query(
                    "SELECT seq, publication_id, event_json
                     FROM cluster_events
                     WHERE workspace_id = $1 AND seq > $2
                     ORDER BY seq LIMIT $3",
                    &[&workspace_id, &to_i64(since), &limit],
                )
                .map_err(io::Error::other)?;
            let mut events = Vec::with_capacity(rows.len());
            for row in rows {
                let seq = from_i64(row.get(0));
                let publication_id: Option<String> = row.get(1);
                let json: String = row.get(2);
                let event: ClusterEvent = serde_json::from_str(&json)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                events.push(EventEnvelope {
                    seq,
                    workspace_id: workspace_id.to_string(),
                    publication_id,
                    event,
                });
            }
            events
        };
        transaction.commit().map_err(io::Error::other)?;
        let earliest_seq = min_seq.unwrap_or_else(|| latest.saturating_add(1));
        Ok(EventPage {
            events,
            earliest_seq,
            latest_seq: latest,
            reset_required,
        })
    }

    fn latest_seq(&self, workspace_id: &str) -> io::Result<u64> {
        let mut client = self.pool.checkout()?;
        Ok(client
            .query_opt(
                "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .map(|row| from_i64(row.get(0)))
            .unwrap_or(0))
    }

    fn subscribe(
        &self,
        workspace_id: &str,
    ) -> io::Result<broadcast::Receiver<ClusterSubscriptionEvent>> {
        let last = self.latest_seq(workspace_id).unwrap_or(0);
        self.spawn_subscription(workspace_id, last)
    }
}
