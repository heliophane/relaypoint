use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use relaypoint_remote::{generate_auth_token, hash_auth_token, RemoteServerConfig};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DaemonConfig {
    pub listen_addr: String,
    pub data_dir: PathBuf,
    pub db_path: Option<PathBuf>,
    pub default_nick: String,
    pub skip_default_seed: bool,
    pub auth_token_hash: String,
    pub tls_cert_path: Option<PathBuf>,
    pub tls_key_path: Option<PathBuf>,
    pub auto_away_enabled: bool,
    pub auto_away_message: String,
    pub auto_away_delay_secs: u64,
    pub snapshot_messages_per_buffer: usize,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            listen_addr: "127.0.0.1:7654".to_string(),
            data_dir: PathBuf::from("/var/lib/relaypoint"),
            db_path: None,
            default_nick: "relayuser".to_string(),
            skip_default_seed: false,
            auth_token_hash: String::new(),
            tls_cert_path: None,
            tls_key_path: None,
            auto_away_enabled: false,
            auto_away_message: "Away (no Relaypoint clients attached)".to_string(),
            auto_away_delay_secs: 60,
            snapshot_messages_per_buffer: 200,
        }
    }
}

impl DaemonConfig {
    pub fn resolved_db_path(&self) -> PathBuf {
        self.db_path
            .clone()
            .unwrap_or_else(|| self.data_dir.join("relaypoint.db"))
    }

    pub fn to_remote_server_config(&self) -> RemoteServerConfig {
        RemoteServerConfig {
            listen_addr: self.listen_addr.clone(),
            auth_token_hash: self.auth_token_hash.clone(),
            tls_cert_path: self.tls_cert_path.clone(),
            tls_key_path: self.tls_key_path.clone(),
            auto_away_enabled: self.auto_away_enabled,
            auto_away_message: self.auto_away_message.clone(),
            auto_away_delay_secs: self.auto_away_delay_secs,
            snapshot_messages_per_buffer: self.snapshot_messages_per_buffer,
        }
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed reading config '{}': {e}", path.display()))?;
        toml::from_str::<DaemonConfig>(&raw)
            .map_err(|e| format!("Failed parsing config '{}': {e}", path.display()))
    }

    pub fn save_private(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!("Failed creating config dir '{}': {e}", parent.display())
                })?;
            }
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| format!("Failed serializing daemon config: {e}"))?;

        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts
            .open(path)
            .map_err(|e| format!("Failed writing config '{}': {e}", path.display()))?;
        f.write_all(body.as_bytes())
            .map_err(|e| format!("Failed writing config bytes: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn apply_env_overrides(&mut self) {
        if let Ok(v) = std::env::var("RELAYPOINT_LISTEN") {
            if !v.trim().is_empty() {
                self.listen_addr = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_DATA_DIR") {
            if !v.trim().is_empty() {
                self.data_dir = PathBuf::from(v.trim());
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_DB_PATH") {
            if !v.trim().is_empty() {
                self.db_path = Some(PathBuf::from(v.trim()));
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_DEFAULT_NICK") {
            if !v.trim().is_empty() {
                self.default_nick = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_SKIP_DEFAULT_SEED") {
            if let Some(b) = parse_env_bool(&v) {
                self.skip_default_seed = b;
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_AUTH_TOKEN_HASH") {
            if !v.trim().is_empty() {
                self.auth_token_hash = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_AUTH_TOKEN") {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                self.auth_token_hash = hash_auth_token(trimmed);
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_TLS_CERT") {
            if !v.trim().is_empty() {
                self.tls_cert_path = Some(PathBuf::from(v.trim()));
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_TLS_KEY") {
            if !v.trim().is_empty() {
                self.tls_key_path = Some(PathBuf::from(v.trim()));
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_AUTO_AWAY") {
            if let Some(b) = parse_env_bool(&v) {
                self.auto_away_enabled = b;
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_AUTO_AWAY_MESSAGE") {
            if !v.trim().is_empty() {
                self.auto_away_message = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("RELAYPOINT_AUTO_AWAY_DELAY_SECS") {
            if let Ok(secs) = v.trim().parse::<u64>() {
                self.auto_away_delay_secs = secs;
            }
        }
    }

    pub fn provision_token(&mut self) -> String {
        let token = generate_auth_token();
        self.auth_token_hash = hash_auth_token(&token);
        token
    }
}

fn parse_env_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}
