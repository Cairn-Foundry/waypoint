// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The credentials of the server, kept apart from the workspace: password hashes, sessions and
//! personal access tokens, the secrets stored only as SHA-256 hashes.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const SESSION_PREFIX: &str = "wps_";
pub const TOKEN_PREFIX: &str = "wpt_";
pub const MIN_PASSWORD: usize = 10;
const SESSION_DAYS: i64 = 30;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS user (
  actor_id      TEXT PRIMARY KEY,
  handle        TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  is_admin      INTEGER NOT NULL DEFAULT 0,
  disabled_at   TEXT,
  created_at    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS session (
  hash       TEXT PRIMARY KEY,
  actor_id   TEXT NOT NULL REFERENCES user(actor_id) ON DELETE CASCADE,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS token (
  id           TEXT PRIMARY KEY,
  actor_id     TEXT NOT NULL REFERENCES user(actor_id) ON DELETE CASCADE,
  name         TEXT NOT NULL,
  hash         TEXT NOT NULL UNIQUE,
  created_at   TEXT NOT NULL,
  last_used_at TEXT,
  revoked_at   TEXT
);
"#;

#[derive(Debug)]
pub struct AuthError(pub String);

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

type Result<T> = std::result::Result<T, AuthError>;

fn db(error: rusqlite::Error) -> AuthError {
    AuthError(format!("auth storage: {error}"))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct User {
    pub actor_id: String,
    pub handle: String,
    pub is_admin: bool,
    pub disabled_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TokenInfo {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

/// How a request proved who it is: a browser cookie needs CSRF checks, a bearer does not.
#[derive(Debug, Clone, PartialEq)]
pub enum Credential {
    Session,
    Token { id: String },
}

fn now() -> String {
    stamp(chrono::Utc::now())
}

/// One text form for every date of this file: expiries are compared as text, so two forms of one instant
/// would not sort as the instants do.
fn stamp(at: chrono::DateTime<chrono::Utc>) -> String {
    at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the system random source is available");
    bytes
}

/// A new secret with its prefix: 32 random bytes, URL-safe.
pub fn new_secret(prefix: &str) -> String {
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(random_bytes::<32>()))
}

pub fn hash_secret(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Compares two strings in a time that does not depend on where they differ.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password_with_salt(password.as_bytes(), &random_bytes::<16>())
        .map(|hash| hash.to_string())
        .map_err(|e| AuthError(e.to_string()))
}

fn verify_password(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|hash| Argon2::default().verify_password(password.as_bytes(), &hash).is_ok())
}

pub fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(AuthError(format!("a password has {MIN_PASSWORD} characters at least")));
    }
    if password.len() > 1024 {
        return Err(AuthError("a password has 1024 bytes at most".into()));
    }
    Ok(())
}

/// The name of a token as it is stored, or why it cannot be one: checked apart from the storage, so a
/// caller tells a wrong name from a failed write.
pub fn check_token_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AuthError("a token needs a name of 80 characters at most".into()));
    }
    Ok(name)
}

pub struct AuthStore {
    conn: Mutex<Connection>,
    /// A hash checked when the handle is unknown, so a wrong handle costs as long as a wrong password.
    decoy: String,
}

fn user_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<User> {
    Ok(User {
        actor_id: row.get(0)?,
        handle: row.get(1)?,
        is_admin: row.get(2)?,
        disabled_at: row.get(3)?,
        created_at: row.get(4)?,
    })
}

const USER_COLUMNS: &str = "actor_id, handle, is_admin, disabled_at, created_at";

impl AuthStore {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).map_err(db)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Self::with(conn)
    }

    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory().map_err(db)?)
    }

    fn with(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(db)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
            .map_err(db)?;
        conn.execute_batch(SCHEMA).map_err(db)?;
        Ok(AuthStore {
            conn: Mutex::new(conn),
            decoy: hash_password("decoy password, never used")?,
        })
    }

    fn conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| AuthError("poisoned auth storage".into()))
    }

    /// Copies the credentials into `dir/auth-<today>.db` once a day, keeping the seven most recent.
    pub fn snapshot_daily(&self, dir: &Path, today: &str) -> Result<()> {
        std::fs::create_dir_all(dir).map_err(|e| AuthError(e.to_string()))?;
        let target = dir.join(format!("auth-{today}.db"));
        if target.exists() {
            return Ok(());
        }
        self.conn()?
            .execute("VACUUM INTO ?1", [target.to_string_lossy()])
            .map_err(db)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600));
        }
        let mut old: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| AuthError(e.to_string()))?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("auth-") && n.ends_with(".db"))
            })
            .collect();
        old.sort();
        let excess = old.len().saturating_sub(waypoint_store_sqlite::backup::KEEP);
        for path in old.into_iter().take(excess) {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    pub fn has_users(&self) -> Result<bool> {
        let count: u32 = self
            .conn()?
            .query_row("SELECT count(*) FROM user", [], |r| r.get(0))
            .map_err(db)?;
        Ok(count > 0)
    }

    pub fn users(&self) -> Result<Vec<User>> {
        let conn = self.conn()?;
        let mut statement = conn
            .prepare(&format!("SELECT {USER_COLUMNS} FROM user ORDER BY handle"))
            .map_err(db)?;
        let rows = statement.query_map([], user_row).map_err(db)?;
        rows.collect::<rusqlite::Result<_>>().map_err(db)
    }

    pub fn user(&self, handle: &str) -> Result<Option<User>> {
        self.conn()?
            .query_row(
                &format!("SELECT {USER_COLUMNS} FROM user WHERE handle = ?1"),
                [handle],
                user_row,
            )
            .optional()
            .map_err(db)
    }

    pub fn add_user(&self, actor_id: &str, handle: &str, password: &str, is_admin: bool) -> Result<User> {
        check_password(password)?;
        let hash = hash_password(password)?;
        self.conn()?
            .execute(
                "INSERT INTO user (actor_id, handle, password_hash, is_admin, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![actor_id, handle, hash, is_admin, now()],
            )
            .map_err(db)?;
        self.user(handle)?
            .ok_or_else(|| AuthError("the user was not written".into()))
    }

    /// A new password signs every session of the user out and revokes their tokens: it is how an
    /// account that leaked is taken back, and a token minted with the old password would outlive it.
    pub fn set_password(&self, handle: &str, password: &str) -> Result<()> {
        check_password(password)?;
        let hash = hash_password(password)?;
        let conn = self.conn()?;
        let changed = conn
            .execute(
                "UPDATE user SET password_hash = ?2 WHERE handle = ?1",
                params![handle, hash],
            )
            .map_err(db)?;
        if changed == 0 {
            return Err(AuthError(format!("no user {handle}")));
        }
        conn.execute(
            "DELETE FROM session WHERE actor_id = (SELECT actor_id FROM user WHERE handle = ?1)",
            [handle],
        )
        .map_err(db)?;
        conn.execute(
            "UPDATE token SET revoked_at = ?2 WHERE revoked_at IS NULL AND actor_id = (SELECT actor_id FROM user WHERE handle = ?1)",
            params![handle, now()],
        )
        .map_err(db)?;
        Ok(())
    }

    /// Disables a user: their sessions end and their tokens are revoked. The actor and its history stay.
    pub fn disable(&self, handle: &str) -> Result<()> {
        let conn = self.conn()?;
        let stamp = now();
        let changed = conn
            .execute(
                "UPDATE user SET disabled_at = ?2 WHERE handle = ?1 AND disabled_at IS NULL",
                params![handle, stamp],
            )
            .map_err(db)?;
        if changed == 0 {
            return Err(AuthError(format!("no active user {handle}")));
        }
        conn.execute(
            "DELETE FROM session WHERE actor_id = (SELECT actor_id FROM user WHERE handle = ?1)",
            [handle],
        )
        .map_err(db)?;
        conn.execute(
            "UPDATE token SET revoked_at = ?2 WHERE revoked_at IS NULL AND actor_id = (SELECT actor_id FROM user WHERE handle = ?1)",
            params![handle, stamp],
        )
        .map_err(db)?;
        Ok(())
    }

    /// The user behind a handle and password, `None` when either is wrong or the user is disabled.
    pub fn verify(&self, handle: &str, password: &str) -> Result<Option<User>> {
        let stored: Option<(String, Option<String>)> = self
            .conn()?
            .query_row(
                "SELECT password_hash, disabled_at FROM user WHERE handle = ?1",
                [handle],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)?;
        let Some((hash, disabled)) = stored else {
            verify_password(password, &self.decoy);
            return Ok(None);
        };
        if !verify_password(password, &hash) || disabled.is_some() {
            return Ok(None);
        }
        self.user(handle)
    }

    pub fn create_session(&self, actor_id: &str) -> Result<String> {
        let secret = new_secret(SESSION_PREFIX);
        let created = chrono::Utc::now();
        let expires = created + chrono::Duration::days(SESSION_DAYS);
        let conn = self.conn()?;
        conn.execute("DELETE FROM session WHERE expires_at < ?1", [now()])
            .map_err(db)?;
        conn.execute(
            "INSERT INTO session (hash, actor_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![hash_secret(&secret), actor_id, stamp(created), stamp(expires)],
        )
        .map_err(db)?;
        Ok(secret)
    }

    pub fn delete_session(&self, secret: &str) -> Result<()> {
        self.conn()?
            .execute("DELETE FROM session WHERE hash = ?1", [hash_secret(secret)])
            .map_err(db)?;
        Ok(())
    }

    /// The active user a session or token secret belongs to.
    pub fn resolve(&self, secret: &str) -> Result<Option<(User, Credential)>> {
        let hash = hash_secret(secret);
        let conn = self.conn()?;
        let found: Option<(String, String, Option<String>)> = if secret.starts_with(SESSION_PREFIX) {
            conn.query_row(
                "SELECT hash, actor_id, NULL FROM session WHERE hash = ?1 AND expires_at > ?2",
                params![hash, now()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db)?
        } else if secret.starts_with(TOKEN_PREFIX) {
            conn.query_row(
                "SELECT hash, actor_id, id FROM token WHERE hash = ?1 AND revoked_at IS NULL",
                [&hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db)?
        } else {
            None
        };
        let Some((stored, actor_id, token_id)) = found else {
            return Ok(None);
        };
        if !constant_time_eq(&stored, &hash) {
            return Ok(None);
        }
        let user: Option<User> = conn
            .query_row(
                &format!("SELECT {USER_COLUMNS} FROM user WHERE actor_id = ?1 AND disabled_at IS NULL"),
                [&actor_id],
                user_row,
            )
            .optional()
            .map_err(db)?;
        let Some(user) = user else {
            return Ok(None);
        };
        let credential = match token_id {
            Some(id) => {
                conn.execute("UPDATE token SET last_used_at = ?2 WHERE id = ?1", params![id, now()])
                    .map_err(db)?;
                Credential::Token { id }
            }
            None => Credential::Session,
        };
        Ok(Some((user, credential)))
    }

    /// A new personal access token; the secret is returned once and never stored.
    pub fn create_token(&self, actor_id: &str, name: &str) -> Result<(TokenInfo, String)> {
        let name = check_token_name(name)?;
        let secret = new_secret(TOKEN_PREFIX);
        let info = TokenInfo {
            id: URL_SAFE_NO_PAD.encode(random_bytes::<12>()),
            name: name.to_owned(),
            created_at: now(),
            last_used_at: None,
        };
        self.conn()?
            .execute(
                "INSERT INTO token (id, actor_id, name, hash, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![info.id, actor_id, info.name, hash_secret(&secret), info.created_at],
            )
            .map_err(db)?;
        Ok((info, secret))
    }

    pub fn tokens(&self, actor_id: &str) -> Result<Vec<TokenInfo>> {
        let conn = self.conn()?;
        let mut statement = conn
            .prepare(
                "SELECT id, name, created_at, last_used_at FROM token WHERE actor_id = ?1 AND revoked_at IS NULL ORDER BY created_at",
            )
            .map_err(db)?;
        let rows = statement
            .query_map([actor_id], |r| {
                Ok(TokenInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    created_at: r.get(2)?,
                    last_used_at: r.get(3)?,
                })
            })
            .map_err(db)?;
        rows.collect::<rusqlite::Result<_>>().map_err(db)
    }

    /// Revokes a token of `actor_id`; false when it has no such active token.
    pub fn revoke_token(&self, actor_id: &str, id: &str) -> Result<bool> {
        let changed = self
            .conn()?
            .execute(
                "UPDATE token SET revoked_at = ?3 WHERE id = ?1 AND actor_id = ?2 AND revoked_at IS NULL",
                params![id, actor_id, now()],
            )
            .map_err(db)?;
        Ok(changed == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expired_session_opens_nothing_and_is_cleared() {
        let auth = AuthStore::in_memory().expect("auth");
        auth.add_user("a1", "sam", "a long enough secret", false).expect("user");
        let session = auth.create_session("a1").expect("session");
        let past = stamp(chrono::Utc::now() - chrono::Duration::seconds(1));
        auth.conn()
            .expect("conn")
            .execute("UPDATE session SET expires_at = ?1", [&past])
            .expect("expire");
        assert!(auth.resolve(&session).expect("resolve").is_none());
        auth.create_session("a1").expect("another");
        let left: i64 = auth
            .conn()
            .expect("conn")
            .query_row("SELECT count(*) FROM session", [], |r| r.get(0))
            .expect("count");
        assert_eq!(left, 1, "a new session clears the expired ones");
    }

    #[test]
    fn passwords_sessions_and_tokens() {
        let auth = AuthStore::in_memory().expect("auth");
        assert!(auth.add_user("a1", "sam", "short", false).is_err());
        auth.add_user("a1", "sam", "a long enough secret", true).expect("user");
        assert!(auth.verify("sam", "a long enough secret").expect("verify").is_some());
        assert!(auth.verify("sam", "wrong password!!").expect("verify").is_none());
        assert!(auth.verify("nobody", "a long enough secret").expect("verify").is_none());
        let session = auth.create_session("a1").expect("session");
        assert!(session.starts_with(SESSION_PREFIX));
        assert_eq!(
            auth.resolve(&session).expect("resolve").map(|(_, c)| c),
            Some(Credential::Session)
        );
        let (info, secret) = auth.create_token("a1", "laptop").expect("token");
        assert!(secret.starts_with(TOKEN_PREFIX));
        assert!(matches!(
            auth.resolve(&secret).expect("resolve"),
            Some((_, Credential::Token { .. }))
        ));
        assert!(auth.tokens("a1").expect("list")[0].last_used_at.is_some());
        assert!(auth.revoke_token("a1", &info.id).expect("revoke"));
        assert!(auth.resolve(&secret).expect("resolve").is_none());
        let (_, kept) = auth.create_token("a1", "demo-agent").expect("token");
        auth.set_password("sam", "another long secret").expect("passwd");
        assert!(
            auth.resolve(&session).expect("resolve").is_none(),
            "a new password ends the sessions"
        );
        assert!(
            auth.resolve(&kept).expect("resolve").is_none(),
            "a new password revokes the tokens minted before it"
        );
        let session = auth.create_session("a1").expect("session");
        auth.disable("sam").expect("disable");
        assert!(auth.resolve(&session).expect("resolve").is_none());
        assert!(auth.verify("sam", "another long secret").expect("verify").is_none());
    }

    /// A member created before an upgrade of the hashing crate signs in after it: this hash was
    /// written by argon2 0.5 for an invented password.
    #[test]
    fn a_password_hashed_by_an_earlier_version_still_verifies() {
        let stored =
            "$argon2id$v=19$m=19456,t=2,p=1$ZGVtby1zYWx0LTE2Ynl0ZQ$dOHdYKF39akdZtHVAFTOYyHwVXuA4fcZuJRoRacAJZU";
        assert!(verify_password("demo-password-123", stored));
        assert!(!verify_password("not-the-password", stored));
        let fresh = hash_password("demo-password-123").expect("hash");
        assert!(fresh.starts_with("$argon2id$"), "{fresh}");
        assert!(verify_password("demo-password-123", &fresh));
    }

    #[test]
    fn compares_in_constant_time() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "ab"));
    }
}
