//! PostgreSQL account, session and email-token store adapter.

use super::PostgresStore;
use crate::auth::{Account, ApiToken, AuthStore, EmailToken, EmailTokenPurpose, Session};
use std::io;

fn ensure_api_tokens(client: &mut postgres::Client) -> io::Result<()> {
    client
        .batch_execute(
            "CREATE TABLE IF NOT EXISTS api_tokens (
                id TEXT PRIMARY KEY,
                member_id TEXT NOT NULL,
                name TEXT NOT NULL,
                token_hash TEXT NOT NULL UNIQUE,
                scopes_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                expires_at TEXT
            );
            CREATE INDEX IF NOT EXISTS api_tokens_member ON api_tokens(member_id);
            CREATE INDEX IF NOT EXISTS api_tokens_hash ON api_tokens(token_hash);",
        )
        .map_err(io::Error::other)
}

impl AuthStore for PostgresStore {
    fn member_sessions(&self, member_id: &str) -> io::Result<Vec<Session>> {
        let mut client = self.pool.checkout()?;
        Ok(client
            .query(
                "SELECT token_hash, created_at, expires_at FROM sessions WHERE member_id = $1",
                &[&member_id],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| Session {
                token_hash: row.get(0),
                member_id: member_id.to_string(),
                created_at: row.get(1),
                expires_at: row.get(2),
            })
            .collect())
    }

    fn delete_account(&self, member_id: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        transaction
            .execute("DELETE FROM sessions WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        let _ = transaction.batch_execute(
            "CREATE TABLE IF NOT EXISTS api_tokens (
                id TEXT PRIMARY KEY,
                member_id TEXT NOT NULL,
                name TEXT NOT NULL,
                token_hash TEXT NOT NULL UNIQUE,
                scopes_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                expires_at TEXT
            )",
        );
        transaction
            .execute("DELETE FROM api_tokens WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        transaction
            .execute("DELETE FROM accounts WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn find_account(&self, email: &str) -> io::Result<Option<Account>> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT id, member_id, email, password_hash, created_at
                 FROM accounts WHERE email = $1",
                &[&email],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| Account {
            id: row.get(0),
            member_id: row.get(1),
            email: row.get(2),
            password_hash: row.get(3),
            created_at: row.get(4),
        }))
    }

    fn upsert_account(&self, account: &Account) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO accounts (id, member_id, email, password_hash, created_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (id) DO UPDATE SET
                     member_id = EXCLUDED.member_id,
                     email = EXCLUDED.email,
                     password_hash = EXCLUDED.password_hash,
                     created_at = EXCLUDED.created_at",
                &[
                    &account.id,
                    &account.member_id,
                    &account.email,
                    &account.password_hash,
                    &account.created_at,
                ],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn save_session(&self, session: &Session) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO sessions (token_hash, member_id, created_at, expires_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (token_hash) DO UPDATE SET
                     member_id = EXCLUDED.member_id,
                     created_at = EXCLUDED.created_at,
                     expires_at = EXCLUDED.expires_at",
                &[
                    &session.token_hash,
                    &session.member_id,
                    &session.created_at,
                    &session.expires_at,
                ],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn find_session(&self, token_hash: &str) -> io::Result<Option<Session>> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT token_hash, member_id, created_at, expires_at
                 FROM sessions WHERE token_hash = $1",
                &[&token_hash],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| Session {
            token_hash: row.get(0),
            member_id: row.get(1),
            created_at: row.get(2),
            expires_at: row.get(3),
        }))
    }

    fn delete_session(&self, token_hash: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute("DELETE FROM sessions WHERE token_hash = $1", &[&token_hash])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn delete_member_sessions(&self, member_id: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute("DELETE FROM sessions WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn prune_sessions(&self, now: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute("DELETE FROM sessions WHERE expires_at < $1", &[&now])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn save_api_token(&self, token: &ApiToken) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        ensure_api_tokens(&mut client)?;
        let scopes = serde_json::to_string(&token.scopes).map_err(io::Error::other)?;
        client
            .execute(
                "INSERT INTO api_tokens
                    (id, member_id, name, token_hash, scopes_json, created_at, expires_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (id) DO UPDATE SET
                    member_id = EXCLUDED.member_id,
                    name = EXCLUDED.name,
                    token_hash = EXCLUDED.token_hash,
                    scopes_json = EXCLUDED.scopes_json,
                    created_at = EXCLUDED.created_at,
                    expires_at = EXCLUDED.expires_at",
                &[
                    &token.id,
                    &token.member_id,
                    &token.name,
                    &token.token_hash,
                    &scopes,
                    &token.created_at,
                    &token.expires_at,
                ],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn find_api_token(&self, token_hash: &str) -> io::Result<Option<ApiToken>> {
        let mut client = self.pool.checkout()?;
        ensure_api_tokens(&mut client)?;
        let row = client
            .query_opt(
                "SELECT id, member_id, name, token_hash, scopes_json, created_at, expires_at
                 FROM api_tokens WHERE token_hash = $1",
                &[&token_hash],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| ApiToken {
            id: row.get(0),
            member_id: row.get(1),
            name: row.get(2),
            token_hash: row.get(3),
            scopes: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(4))
                .unwrap_or_default(),
            created_at: row.get(5),
            expires_at: row.get(6),
        }))
    }

    fn list_api_tokens(&self, member_id: &str) -> io::Result<Vec<ApiToken>> {
        let mut client = self.pool.checkout()?;
        ensure_api_tokens(&mut client)?;
        Ok(client
            .query(
                "SELECT id, member_id, name, token_hash, scopes_json, created_at, expires_at
                 FROM api_tokens WHERE member_id = $1 ORDER BY created_at, id",
                &[&member_id],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| ApiToken {
                id: row.get(0),
                member_id: row.get(1),
                name: row.get(2),
                token_hash: row.get(3),
                scopes: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(4))
                    .unwrap_or_default(),
                created_at: row.get(5),
                expires_at: row.get(6),
            })
            .collect())
    }

    fn delete_api_token(&self, member_id: &str, token_id: &str) -> io::Result<bool> {
        let mut client = self.pool.checkout()?;
        ensure_api_tokens(&mut client)?;
        let changed = client
            .execute(
                "DELETE FROM api_tokens WHERE member_id = $1 AND id = $2",
                &[&member_id, &token_id],
            )
            .map_err(io::Error::other)?;
        Ok(changed > 0)
    }

    fn delete_member_api_tokens(&self, member_id: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        ensure_api_tokens(&mut client)?;
        client
            .execute("DELETE FROM api_tokens WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn save_email_token(&self, token: &EmailToken) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO email_tokens
                    (token_hash, email, purpose, created_at, expires_at, consumed_at)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (token_hash) DO UPDATE SET
                    email = EXCLUDED.email,
                    purpose = EXCLUDED.purpose,
                    created_at = EXCLUDED.created_at,
                    expires_at = EXCLUDED.expires_at,
                    consumed_at = EXCLUDED.consumed_at",
                &[
                    &token.token_hash,
                    &token.email,
                    &token.purpose.as_str(),
                    &token.created_at,
                    &token.expires_at,
                    &token.consumed_at,
                ],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn consume_email_token(
        &self,
        token_hash: &str,
        purpose: EmailTokenPurpose,
        now: &str,
    ) -> io::Result<Option<EmailToken>> {
        let mut client = self.pool.checkout()?;
        let changed = client
            .execute(
                "UPDATE email_tokens SET consumed_at = $1
                 WHERE token_hash = $2 AND purpose = $3
                   AND consumed_at IS NULL AND expires_at > $1",
                &[&now, &token_hash, &purpose.as_str()],
            )
            .map_err(io::Error::other)?;
        if changed == 0 {
            return Ok(None);
        }
        let row = client
            .query_opt(
                "SELECT token_hash, email, purpose, created_at, expires_at, consumed_at
                 FROM email_tokens WHERE token_hash = $1",
                &[&token_hash],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| {
            let purpose_text: String = row.get(2);
            EmailToken {
                token_hash: row.get(0),
                email: row.get(1),
                purpose: EmailTokenPurpose::parse(&purpose_text)
                    .unwrap_or(EmailTokenPurpose::VerifyEmail),
                created_at: row.get(3),
                expires_at: row.get(4),
                consumed_at: row.get(5),
            }
        }))
    }

    fn prune_email_tokens(&self, now: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "DELETE FROM email_tokens WHERE expires_at <= $1 OR consumed_at IS NOT NULL",
                &[&now],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn email_verified(&self, email: &str) -> io::Result<bool> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM email_verified WHERE lower(email) = lower($1))",
                &[&email],
            )
            .map_err(io::Error::other)?;
        Ok(row.get::<_, bool>(0))
    }

    fn set_email_verified(&self, email: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO email_verified (email) VALUES (lower($1))
                 ON CONFLICT (email) DO NOTHING",
                &[&email],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }
}
