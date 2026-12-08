use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use relaypoint_irc::{AuthMethod, SaslMechanism};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod secrets;
pub use secrets::{
    open_secret_store, sasl_secret_account, server_pass_secret_account, MemorySecretStore,
    SecretStore,
};

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("secret store error: {0}")]
    Secret(String),
    #[error("storage mutex poisoned")]
    Poisoned,
}

/// Persistent server configuration stored in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredServerConfig {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub verify_tls: bool,
    pub cert_fingerprint_sha256: Option<String>,
    pub client_cert_path: Option<String>,
    pub client_key_path: Option<String>,
    pub nick: String,
    pub alt_nick: String,
    pub username: String,
    pub realname: String,
    #[serde(default)]
    pub auth_method: AuthMethod,
    pub sasl_mechanism: SaslMechanism,
    pub sasl_username: String,
    #[serde(default)]
    pub sasl_password: String,
    #[serde(default)]
    pub sasl_password_ref: Option<String>,
    #[serde(default)]
    pub server_password_ref: Option<String>,
    #[serde(default = "default_nickserv_service")]
    pub nickserv_service: String,
    pub auto_connect: bool,
    pub auto_join: Vec<String>,
    pub is_mock: bool,
}

fn default_nickserv_service() -> String {
    "NickServ".to_string()
}

/// Per-channel persistent user settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredChannelSettings {
    pub server_id: String,
    pub channel_name: String,
    pub auto_join: bool,
    pub muted: bool,
    pub highlight_words: Vec<String>,
    pub last_read_ts: i64,
}

/// Persistent message record for SQLite + FTS5 history.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredMessage {
    pub id: String,
    pub server_id: String,
    pub buffer_name: String,
    pub msgid: Option<String>,
    pub reply_to_msgid: Option<String>,
    pub timestamp_ms: i64,
    pub kind: String,
    pub sender_nick: String,
    pub sender_user: Option<String>,
    pub sender_host: Option<String>,
    pub sender_account: Option<String>,
    pub sender_prefixes: String,
    pub content: String,
    pub tags: BTreeMap<String, Option<String>>,
    pub is_highlight: bool,
    pub is_echo: bool,
    pub redacted: bool,
    pub redacted_reason: Option<String>,
}

/// Reaction row aggregated per message.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredReaction {
    pub target_msgid: String,
    pub sender_nick: String,
    pub emoji: String,
    pub timestamp_ms: i64,
}

/// Search parameters for local FTS5 history search.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    pub query: String,
    pub server_id: Option<String>,
    pub buffer_name: Option<String>,
    pub limit: Option<u32>,
}

/// Single search result returned from SQLite history.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySearchHit {
    pub id: String,
    pub server_id: String,
    pub buffer_name: String,
    pub msgid: Option<String>,
    pub timestamp_ms: i64,
    pub kind: String,
    pub sender_nick: String,
    pub content: String,
}

/// Thread-safe SQLite storage layer with WAL mode and FTS5 message search.
pub struct Storage {
    conn: Mutex<Connection>,
}

impl Storage {
    /// Opens (or creates) a SQLite database at `path` and runs schema migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path_ref = path.as_ref();
        if path_ref == Path::new(":memory:") {
            return Self::open_in_memory();
        }
        if let Some(parent) = path_ref.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(path_ref)?;
        Self::init_conn(conn)
    }

    /// Opens an in-memory SQLite database (useful for tests & ephemeral sessions).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        Self::init_conn(conn)
    }

    fn init_conn(conn: Connection) -> Result<Self, StorageError> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            ",
        )?;
        let storage = Self {
            conn: Mutex::new(conn),
        };
        storage.migrate()?;
        Ok(storage)
    }

    fn migrate(&self) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS servers (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                host TEXT NOT NULL,
                port INTEGER NOT NULL,
                use_tls INTEGER NOT NULL,
                verify_tls INTEGER NOT NULL,
                cert_fingerprint_sha256 TEXT,
                client_cert_path TEXT,
                client_key_path TEXT,
                nick TEXT NOT NULL,
                alt_nick TEXT NOT NULL,
                username TEXT NOT NULL,
                realname TEXT NOT NULL,
                sasl_mechanism TEXT NOT NULL,
                sasl_username TEXT NOT NULL,
                sasl_password TEXT NOT NULL,
                auto_connect INTEGER NOT NULL,
                auto_join_json TEXT NOT NULL,
                is_mock INTEGER NOT NULL DEFAULT 0,
                auth_method TEXT NOT NULL DEFAULT 'saslOrNickServ',
                sasl_password_ref TEXT,
                server_password_ref TEXT,
                nickserv_service TEXT NOT NULL DEFAULT 'NickServ',
                created_at_ms INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
            );

            CREATE TABLE IF NOT EXISTS kv_preferences (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS channel_settings (
                server_id TEXT NOT NULL,
                channel_name TEXT NOT NULL,
                auto_join INTEGER NOT NULL DEFAULT 1,
                muted INTEGER NOT NULL DEFAULT 0,
                highlight_words_json TEXT NOT NULL DEFAULT '[]',
                last_read_ts INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (server_id, channel_name),
                FOREIGN KEY (server_id) REFERENCES servers(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS messages (
                rowid_pk INTEGER PRIMARY KEY AUTOINCREMENT,
                id TEXT NOT NULL UNIQUE,
                server_id TEXT NOT NULL,
                buffer_name TEXT NOT NULL,
                msgid TEXT,
                reply_to_msgid TEXT,
                timestamp_ms INTEGER NOT NULL,
                kind TEXT NOT NULL,
                sender_nick TEXT NOT NULL,
                sender_user TEXT,
                sender_host TEXT,
                sender_account TEXT,
                sender_prefixes TEXT NOT NULL DEFAULT '',
                content TEXT NOT NULL,
                tags_json TEXT NOT NULL DEFAULT '{}',
                is_highlight INTEGER NOT NULL DEFAULT 0,
                is_echo INTEGER NOT NULL DEFAULT 0,
                redacted INTEGER NOT NULL DEFAULT 0,
                redacted_reason TEXT,
                FOREIGN KEY (server_id) REFERENCES servers(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_messages_buffer_ts
                ON messages(server_id, buffer_name, timestamp_ms DESC);
            CREATE INDEX IF NOT EXISTS idx_messages_msgid
                ON messages(server_id, msgid);

            CREATE TABLE IF NOT EXISTS message_reactions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                server_id TEXT NOT NULL,
                target_msgid TEXT NOT NULL,
                sender_nick TEXT NOT NULL,
                emoji TEXT NOT NULL,
                timestamp_ms INTEGER NOT NULL,
                UNIQUE (server_id, target_msgid, sender_nick, emoji),
                FOREIGN KEY (server_id) REFERENCES servers(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_reactions_target
                ON message_reactions(server_id, target_msgid);

            CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                content,
                sender_nick,
                buffer_name,
                content='messages',
                content_rowid='rowid_pk'
            );

            CREATE TRIGGER IF NOT EXISTS messages_ai AFTER INSERT ON messages BEGIN
                INSERT INTO messages_fts(rowid, content, sender_nick, buffer_name)
                VALUES (new.rowid_pk, new.content, new.sender_nick, new.buffer_name);
            END;

            CREATE TRIGGER IF NOT EXISTS messages_ad AFTER DELETE ON messages BEGIN
                INSERT INTO messages_fts(messages_fts, rowid, content, sender_nick, buffer_name)
                VALUES ('delete', old.rowid_pk, old.content, old.sender_nick, old.buffer_name);
            END;

            CREATE TRIGGER IF NOT EXISTS messages_au AFTER UPDATE ON messages BEGIN
                INSERT INTO messages_fts(messages_fts, rowid, content, sender_nick, buffer_name)
                VALUES ('delete', old.rowid_pk, old.content, old.sender_nick, old.buffer_name);
                INSERT INTO messages_fts(rowid, content, sender_nick, buffer_name)
                VALUES (new.rowid_pk, new.content, new.sender_nick, new.buffer_name);
            END;
            "#,
        )?;

        ensure_server_columns(&conn)?;
        Ok(())
    }

    /// Lists all configured servers ordered by creation time.
    pub fn list_servers(&self) -> Result<Vec<StoredServerConfig>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, name, host, port, use_tls, verify_tls, cert_fingerprint_sha256,
                    client_cert_path, client_key_path, nick, alt_nick, username, realname,
                    sasl_mechanism, sasl_username, sasl_password, auto_connect, auto_join_json, is_mock,
                    auth_method, sasl_password_ref, server_password_ref, nickserv_service
             FROM servers
             ORDER BY created_at_ms ASC, name ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            let mech_raw: String = row.get(13)?;
            let auto_join_json: String = row.get(17)?;
            let auth_raw: String = row.get(19)?;
            let mech = serde_json::from_str::<SaslMechanism>(&format!("\"{mech_raw}\""))
                .unwrap_or(SaslMechanism::Auto);
            let auto_join = serde_json::from_str::<Vec<String>>(&auto_join_json).unwrap_or_default();
            let nickserv_service: String = row.get(22)?;

            Ok(StoredServerConfig {
                id: row.get(0)?,
                name: row.get(1)?,
                host: row.get(2)?,
                port: row.get::<_, i64>(3)? as u16,
                use_tls: row.get::<_, i64>(4)? != 0,
                verify_tls: row.get::<_, i64>(5)? != 0,
                cert_fingerprint_sha256: row.get(6)?,
                client_cert_path: row.get(7)?,
                client_key_path: row.get(8)?,
                nick: row.get(9)?,
                alt_nick: row.get(10)?,
                username: row.get(11)?,
                realname: row.get(12)?,
                auth_method: AuthMethod::from_stored(&auth_raw),
                sasl_mechanism: mech,
                sasl_username: row.get(14)?,
                sasl_password: row.get(15)?,
                sasl_password_ref: row.get(20)?,
                server_password_ref: row.get(21)?,
                nickserv_service: if nickserv_service.trim().is_empty() {
                    default_nickserv_service()
                } else {
                    nickserv_service
                },
                auto_connect: row.get::<_, i64>(16)? != 0,
                auto_join,
                is_mock: row.get::<_, i64>(18)? != 0,
            })
        })?;

        let mut servers = Vec::new();
        for item in rows {
            servers.push(item?);
        }
        Ok(servers)
    }

    /// Inserts or updates a server configuration.
    pub fn upsert_server(&self, cfg: &StoredServerConfig) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let mech_json = serde_json::to_string(&cfg.sasl_mechanism)?;
        let mech_str = mech_json.trim_matches('"');
        let auto_join_json = serde_json::to_string(&cfg.auto_join)?;
        let auth_str = cfg.auth_method.as_str();
        let nickserv = if cfg.nickserv_service.trim().is_empty() {
            "NickServ"
        } else {
            cfg.nickserv_service.trim()
        };

        conn.execute(
            "INSERT INTO servers (
                id, name, host, port, use_tls, verify_tls, cert_fingerprint_sha256,
                client_cert_path, client_key_path, nick, alt_nick, username, realname,
                sasl_mechanism, sasl_username, sasl_password, auto_connect, auto_join_json, is_mock,
                auth_method, sasl_password_ref, server_password_ref, nickserv_service
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                host = excluded.host,
                port = excluded.port,
                use_tls = excluded.use_tls,
                verify_tls = excluded.verify_tls,
                cert_fingerprint_sha256 = excluded.cert_fingerprint_sha256,
                client_cert_path = excluded.client_cert_path,
                client_key_path = excluded.client_key_path,
                nick = excluded.nick,
                alt_nick = excluded.alt_nick,
                username = excluded.username,
                realname = excluded.realname,
                sasl_mechanism = excluded.sasl_mechanism,
                sasl_username = excluded.sasl_username,
                sasl_password = excluded.sasl_password,
                auto_connect = excluded.auto_connect,
                auto_join_json = excluded.auto_join_json,
                is_mock = excluded.is_mock,
                auth_method = excluded.auth_method,
                sasl_password_ref = excluded.sasl_password_ref,
                server_password_ref = excluded.server_password_ref,
                nickserv_service = excluded.nickserv_service",
            params![
                cfg.id,
                cfg.name,
                cfg.host,
                i64::from(cfg.port),
                i64::from(cfg.use_tls),
                i64::from(cfg.verify_tls),
                cfg.cert_fingerprint_sha256,
                cfg.client_cert_path,
                cfg.client_key_path,
                cfg.nick,
                cfg.alt_nick,
                cfg.username,
                cfg.realname,
                mech_str,
                cfg.sasl_username,
                cfg.sasl_password,
                i64::from(cfg.auto_connect),
                auto_join_json,
                i64::from(cfg.is_mock),
                auth_str,
                cfg.sasl_password_ref,
                cfg.server_password_ref,
                nickserv,
            ],
        )?;
        Ok(())
    }

    /// Scrubs any legacy plaintext `sasl_password` from SQLite after migrating it to the OS vault.
    pub fn scrub_legacy_sasl_password(
        &self,
        server_id: &str,
        ref_key: &str,
    ) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        conn.execute(
            "UPDATE servers SET sasl_password = '', sasl_password_ref = ?1 WHERE id = ?2",
            params![ref_key, server_id],
        )?;
        Ok(())
    }

    /// Reads a persisted JSON/string preference by key.
    pub fn get_preference(&self, key: &str) -> Result<Option<String>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let val = conn
            .query_row(
                "SELECT value FROM kv_preferences WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    /// Persists a JSON/string preference value under `key`.
    pub fn set_preference(&self, key: &str, value: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        conn.execute(
            "INSERT INTO kv_preferences (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Removes a server and cascades to its messages and settings.
    pub fn delete_server(&self, server_id: &str) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        conn.execute("DELETE FROM servers WHERE id = ?1", params![server_id])?;
        Ok(())
    }

    /// Upserts per-channel settings (auto-join, mute, highlights, read marker).
    pub fn upsert_channel_settings(&self, settings: &StoredChannelSettings) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let words_json = serde_json::to_string(&settings.highlight_words)?;
        conn.execute(
            "INSERT INTO channel_settings (server_id, channel_name, auto_join, muted, highlight_words_json, last_read_ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(server_id, channel_name) DO UPDATE SET
                auto_join = excluded.auto_join,
                muted = excluded.muted,
                highlight_words_json = excluded.highlight_words_json,
                last_read_ts = MAX(channel_settings.last_read_ts, excluded.last_read_ts)",
            params![
                settings.server_id,
                settings.channel_name,
                i64::from(settings.auto_join),
                i64::from(settings.muted),
                words_json,
                settings.last_read_ts,
            ],
        )?;
        Ok(())
    }

    /// Inserts a batch of messages within a single SQLite transaction for burst efficiency.
    pub fn insert_messages_batch(&self, messages: &[StoredMessage]) -> Result<(), StorageError> {
        if messages.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO messages (
                    id, server_id, buffer_name, msgid, reply_to_msgid, timestamp_ms, kind,
                    sender_nick, sender_user, sender_host, sender_account, sender_prefixes,
                    content, tags_json, is_highlight, is_echo, redacted, redacted_reason
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            )?;
            for msg in messages {
                let tags_json = serde_json::to_string(&msg.tags)?;
                stmt.execute(params![
                    msg.id,
                    msg.server_id,
                    msg.buffer_name,
                    msg.msgid,
                    msg.reply_to_msgid,
                    msg.timestamp_ms,
                    msg.kind,
                    msg.sender_nick,
                    msg.sender_user,
                    msg.sender_host,
                    msg.sender_account,
                    msg.sender_prefixes,
                    msg.content,
                    tags_json,
                    i64::from(msg.is_highlight),
                    i64::from(msg.is_echo),
                    i64::from(msg.redacted),
                    msg.redacted_reason,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Loads the most recent messages for a buffer in chronological ascending order.
    pub fn load_recent_messages(
        &self,
        server_id: &str,
        buffer_name: &str,
        limit: usize,
        before_ts_ms: Option<i64>,
    ) -> Result<Vec<StoredMessage>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let limit_i64 = limit.min(5000) as i64;
        let sql = match before_ts_ms {
            Some(_) => {
                "SELECT id, server_id, buffer_name, msgid, reply_to_msgid, timestamp_ms, kind,
                        sender_nick, sender_user, sender_host, sender_account, sender_prefixes,
                        content, tags_json, is_highlight, is_echo, redacted, redacted_reason
                 FROM messages
                 WHERE server_id = ?1 AND buffer_name = ?2 AND timestamp_ms < ?3
                 ORDER BY timestamp_ms DESC, rowid_pk DESC
                 LIMIT ?4"
            }
            None => {
                "SELECT id, server_id, buffer_name, msgid, reply_to_msgid, timestamp_ms, kind,
                        sender_nick, sender_user, sender_host, sender_account, sender_prefixes,
                        content, tags_json, is_highlight, is_echo, redacted, redacted_reason
                 FROM messages
                 WHERE server_id = ?1 AND buffer_name = ?2
                 ORDER BY timestamp_ms DESC, rowid_pk DESC
                 LIMIT ?3"
            }
        };

        let mut stmt = conn.prepare(sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<StoredMessage> {
            let tags_json: String = row.get(13)?;
            let tags = serde_json::from_str(&tags_json).unwrap_or_default();
            Ok(StoredMessage {
                id: row.get(0)?,
                server_id: row.get(1)?,
                buffer_name: row.get(2)?,
                msgid: row.get(3)?,
                reply_to_msgid: row.get(4)?,
                timestamp_ms: row.get(5)?,
                kind: row.get(6)?,
                sender_nick: row.get(7)?,
                sender_user: row.get(8)?,
                sender_host: row.get(9)?,
                sender_account: row.get(10)?,
                sender_prefixes: row.get(11)?,
                content: row.get(12)?,
                tags,
                is_highlight: row.get::<_, i64>(14)? != 0,
                is_echo: row.get::<_, i64>(15)? != 0,
                redacted: row.get::<_, i64>(16)? != 0,
                redacted_reason: row.get(17)?,
            })
        };

        let mut list = Vec::new();
        if let Some(before) = before_ts_ms {
            let rows = stmt.query_map(params![server_id, buffer_name, before, limit_i64], map_row)?;
            for item in rows {
                list.push(item?);
            }
        } else {
            let rows = stmt.query_map(params![server_id, buffer_name, limit_i64], map_row)?;
            for item in rows {
                list.push(item?);
            }
        }

        list.reverse();
        Ok(list)
    }

    /// Looks up a single message by `msgid` for reply preview enrichment.
    pub fn find_by_msgid(
        &self,
        server_id: &str,
        msgid: &str,
    ) -> Result<Option<(String, String)>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let res = conn
            .query_row(
                "SELECT sender_nick, content FROM messages WHERE server_id = ?1 AND msgid = ?2 LIMIT 1",
                params![server_id, msgid],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        Ok(res)
    }

    /// Marks a message as redacted (IRCv3 `draft/message-redaction`) and updates content for FTS.
    pub fn redact_message(
        &self,
        server_id: &str,
        msgid: &str,
        reason: Option<&str>,
    ) -> Result<usize, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let updated = conn.execute(
            "UPDATE messages
             SET redacted = 1,
                 redacted_reason = ?3,
                 content = '[message redacted]'
             WHERE server_id = ?1 AND msgid = ?2",
            params![server_id, msgid, reason],
        )?;
        Ok(updated)
    }

    /// Adds a reaction (`+draft/react`) idempotently for `(server_id, target_msgid, sender_nick, emoji)`.
    pub fn add_reaction(
        &self,
        server_id: &str,
        target_msgid: &str,
        sender_nick: &str,
        emoji: &str,
        timestamp_ms: i64,
    ) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        conn.execute(
            "INSERT OR IGNORE INTO message_reactions (server_id, target_msgid, sender_nick, emoji, timestamp_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![server_id, target_msgid, sender_nick, emoji, timestamp_ms],
        )?;
        Ok(())
    }

    /// Loads reactions grouped by `target_msgid` for a list of msgids on a server.
    pub fn load_reactions_for_msgids(
        &self,
        server_id: &str,
        msgids: &[String],
    ) -> Result<HashMap<String, Vec<StoredReaction>>, StorageError> {
        let mut grouped: HashMap<String, Vec<StoredReaction>> = HashMap::new();
        if msgids.is_empty() {
            return Ok(grouped);
        }
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let mut stmt = conn.prepare_cached(
            "SELECT target_msgid, sender_nick, emoji, timestamp_ms
             FROM message_reactions
             WHERE server_id = ?1 AND target_msgid = ?2
             ORDER BY id ASC",
        )?;

        for msgid in msgids {
            let rows = stmt.query_map(params![server_id, msgid], |row| {
                Ok(StoredReaction {
                    target_msgid: row.get(0)?,
                    sender_nick: row.get(1)?,
                    emoji: row.get(2)?,
                    timestamp_ms: row.get(3)?,
                })
            })?;
            for item in rows {
                let reaction = item?;
                grouped
                    .entry(reaction.target_msgid.clone())
                    .or_default()
                    .push(reaction);
            }
        }
        Ok(grouped)
    }

    /// Lists distinct buffer names stored for a given server.
    pub fn list_server_buffers(&self, server_id: &str) -> Result<Vec<String>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;
        let mut stmt = conn.prepare(
            "SELECT DISTINCT buffer_name FROM messages WHERE server_id = ?1 ORDER BY buffer_name ASC",
        )?;
        let rows = stmt.query_map(params![server_id], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    /// Searches message history using SQLite FTS5, safely escaping IRC special characters (`#`, `-`, `:`, etc.).
    pub fn search_messages(&self, query: &HistoryQuery) -> Result<Vec<HistorySearchHit>, StorageError> {
        let trimmed = query.query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let limit = query.limit.unwrap_or(100).clamp(1, 500) as i64;
        let fts_expr = build_safe_fts_query(trimmed);
        let conn = self.conn.lock().map_err(|_| StorageError::Poisoned)?;

        if let Some(fts_query) = fts_expr {
            let sql = "SELECT m.id, m.server_id, m.buffer_name, m.msgid, m.timestamp_ms, m.kind, m.sender_nick, m.content
                       FROM messages_fts f
                       JOIN messages m ON m.rowid_pk = f.rowid
                       WHERE messages_fts MATCH ?1
                         AND (?2 IS NULL OR m.server_id = ?2)
                         AND (?3 IS NULL OR m.buffer_name = ?3)
                       ORDER BY m.timestamp_ms DESC
                       LIMIT ?4";
            if let Ok(mut stmt) = conn.prepare(sql) {
                let rows_res = stmt.query_map(
                    params![fts_query, query.server_id, query.buffer_name, limit],
                    map_search_hit,
                );
                if let Ok(rows) = rows_res {
                    let mut hits = Vec::new();
                    for r in rows {
                        hits.push(r?);
                    }
                    if !hits.is_empty() {
                        return Ok(hits);
                    }
                }
            }
        }

        // Fallback to case-insensitive LIKE for punctuation-only or partial substring searches.
        let like_pattern = format!("%{}%", escape_like(trimmed));
        let mut stmt = conn.prepare(
            "SELECT id, server_id, buffer_name, msgid, timestamp_ms, kind, sender_nick, content
             FROM messages
             WHERE (content LIKE ?1 ESCAPE '\\' OR sender_nick LIKE ?1 ESCAPE '\\' OR buffer_name LIKE ?1 ESCAPE '\\')
               AND (?2 IS NULL OR server_id = ?2)
               AND (?3 IS NULL OR buffer_name = ?3)
             ORDER BY timestamp_ms DESC
             LIMIT ?4",
        )?;
        let rows = stmt.query_map(
            params![like_pattern, query.server_id, query.buffer_name, limit],
            map_search_hit,
        )?;
        let mut hits = Vec::new();
        for r in rows {
            hits.push(r?);
        }
        Ok(hits)
    }
}

fn map_search_hit(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistorySearchHit> {
    Ok(HistorySearchHit {
        id: row.get(0)?,
        server_id: row.get(1)?,
        buffer_name: row.get(2)?,
        msgid: row.get(3)?,
        timestamp_ms: row.get(4)?,
        kind: row.get(5)?,
        sender_nick: row.get(6)?,
        content: row.get(7)?,
    })
}

/// Converts arbitrary user query text into a safe FTS5 query by wrapping each whitespace
/// token in double quotes with escaped internal quotes, joining with `AND`.
fn build_safe_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter_map(|tok| {
            let cleaned = tok.replace('"', "\"\"");
            let has_alnum = cleaned.chars().any(|c| c.is_alphanumeric());
            if has_alnum {
                Some(format!("\"{cleaned}\""))
            } else {
                None
            }
        })
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

fn ensure_server_columns(conn: &Connection) -> Result<(), StorageError> {
    let mut stmt = conn.prepare("PRAGMA table_info(servers)")?;
    let existing: HashSet<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<HashSet<_>, _>>()?;

    let additions = [
        (
            "auth_method",
            "ALTER TABLE servers ADD COLUMN auth_method TEXT NOT NULL DEFAULT 'saslOrNickServ'",
        ),
        (
            "sasl_password_ref",
            "ALTER TABLE servers ADD COLUMN sasl_password_ref TEXT",
        ),
        (
            "server_password_ref",
            "ALTER TABLE servers ADD COLUMN server_password_ref TEXT",
        ),
        (
            "nickserv_service",
            "ALTER TABLE servers ADD COLUMN nickserv_service TEXT NOT NULL DEFAULT 'NickServ'",
        ),
    ];

    for (col, ddl) in additions {
        if !existing.contains(col) {
            conn.execute_batch(ddl)?;
        }
    }
    Ok(())
}

fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
