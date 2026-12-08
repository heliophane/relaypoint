mod config;

use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, ExitCode};
use std::sync::Arc;

use clap::{Parser, Subcommand};
use config::DaemonConfig;
use relaypoint_core::{EngineConfig, RelaypointEngine};
use relaypoint_remote::{check_remote_health, generate_self_signed_cert, spawn_remote_server};
use relaypoint_storage::Storage;
use tracing::{error, info};

#[derive(Parser)]
#[command(
    name = "relaypointd",
    version,
    about = "Relaypoint headless IRCv3 session & persistent history daemon"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize daemon config, bearer token, and optional self-signed TLS cert
    Init {
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long, default_value = "/var/lib/relaypoint")]
        data_dir: PathBuf,
        #[arg(long)]
        listen: Option<String>,
        #[arg(long)]
        default_nick: Option<String>,
        /// Detect local Tailscale IPv4 (`tailscale ip -4`) and bind directly to it on port 7654
        #[arg(long)]
        tailscale: bool,
        /// Generate a self-signed TLS certificate (`cert.pem` + `key.pem`) inside data_dir
        #[arg(long)]
        self_signed_tls: bool,
        /// Enable auto-AWAY when all desktop clients detach
        #[arg(long)]
        auto_away: bool,
        /// Overwrite existing config file
        #[arg(long)]
        force: bool,
    },
    /// Run the headless IRCv3 + remote WebSocket daemon
    Run {
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Generate a new bearer auth token and update the stored hash
    Token {
        #[command(subcommand)]
        action: TokenAction,
    },
    /// Import servers, preferences, channel settings, and message history from a desktop relaypoint.db
    ImportDb {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
        /// Optional explicit destination database path (overrides config)
        #[arg(long)]
        dest_db: Option<PathBuf>,
        /// Replace existing daemon database contents instead of merging
        #[arg(long)]
        replace: bool,
    },
    /// Query the daemon /v1/health endpoint
    Status {
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum TokenAction {
    /// Replace auth_token_hash with a newly generated bearer token
    Rotate {
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

fn resolve_config_path(explicit: Option<PathBuf>) -> PathBuf {
    explicit
        .or_else(|| {
            std::env::var_os("RELAYPOINT_CONFIG")
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
        })
        .unwrap_or_else(|| PathBuf::from("/etc/relaypoint/config.toml"))
}

fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let cli = Cli::parse();
    let res = match cli.command {
        Commands::Init {
            config,
            data_dir,
            listen,
            default_nick,
            tailscale,
            self_signed_tls,
            auto_away,
            force,
        } => cmd_init(
            &resolve_config_path(config),
            &data_dir,
            listen,
            default_nick,
            tailscale,
            self_signed_tls,
            auto_away,
            force,
        ),
        Commands::Run { config } => cmd_run(&resolve_config_path(config)),
        Commands::Token { action } => match action {
            TokenAction::Rotate { config } => cmd_token_rotate(&resolve_config_path(config)),
        },
        Commands::ImportDb {
            source,
            config,
            dest_db,
            replace,
        } => cmd_import_db(
            &source,
            &resolve_config_path(config),
            dest_db.as_deref(),
            replace,
        ),
        Commands::Status { config } => cmd_status(&resolve_config_path(config)),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            error!("{err}");
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cmd_init(
    config_path: &Path,
    data_dir: &Path,
    listen: Option<String>,
    default_nick: Option<String>,
    tailscale: bool,
    self_signed_tls: bool,
    auto_away: bool,
    force: bool,
) -> Result<(), String> {
    if config_path.exists() && !force {
        return Err(format!(
            "Config '{}' already exists (pass --force to overwrite)",
            config_path.display()
        ));
    }

    std::fs::create_dir_all(data_dir).map_err(|e| {
        format!(
            "Failed creating data dir '{}': {e}",
            data_dir.display()
        )
    })?;

    let detected_ts_ip = if tailscale {
        detect_tailscale_ipv4()
    } else {
        None
    };

    let listen_addr = if let Some(explicit) = listen {
        explicit
    } else if let Some(ref ts_ip) = detected_ts_ip {
        format!("{ts_ip}:7654")
    } else {
        "127.0.0.1:7654".to_string()
    };

    let mut cfg = DaemonConfig {
        listen_addr,
        data_dir: data_dir.to_path_buf(),
        auto_away_enabled: auto_away,
        ..Default::default()
    };
    if let Some(nick) = default_nick {
        cfg.default_nick = nick;
    }

    let mut cert_fp = None;
    if self_signed_tls {
        let cert_path = data_dir.join("cert.pem");
        let key_path = data_dir.join("key.pem");
        let mut sans = vec!["localhost".to_string(), "127.0.0.1".to_string()];
        if let Some(ip) = detected_ts_ip.as_ref() {
            sans.push(ip.clone());
        }
        if let Some(host_only) = cfg.listen_addr.split(':').next() {
            if !host_only.is_empty() && !sans.iter().any(|s| s == host_only) {
                sans.push(host_only.to_string());
            }
        }
        let fp = generate_self_signed_cert(&sans, &cert_path, &key_path)?;
        cfg.tls_cert_path = Some(cert_path);
        cfg.tls_key_path = Some(key_path);
        cert_fp = Some(fp);
    }

    let token = cfg.provision_token();
    cfg.save_private(config_path)?;

    let scheme = if cert_fp.is_some() { "wss" } else { "ws" };
    println!("Initialized Relaypoint daemon config at {}", config_path.display());
    println!("Data directory:  {}", cfg.data_dir.display());
    println!("Listen address:  {}", cfg.listen_addr);
    println!("Client URL:      {scheme}://{}/v1/ws", cfg.listen_addr);
    println!("Bearer Token:    {token}");
    println!("(Save this token now — only its PBKDF2 hash is stored in config.toml)");
    if let Some(fp) = cert_fp {
        println!("TLS SHA-256 Pin: {fp}");
    }
    if tailscale && detected_ts_ip.is_none() {
        println!("Note: `tailscale ip -4` was unavailable; defaulted listen_addr to 127.0.0.1:7654 (ideal for `tailscale serve`).");
    }
    Ok(())
}

fn cmd_token_rotate(config_path: &Path) -> Result<(), String> {
    let mut cfg = DaemonConfig::load_from_path(config_path)?;
    let token = cfg.provision_token();
    cfg.save_private(config_path)?;
    println!("Rotated bearer token in {}", config_path.display());
    println!("New Bearer Token: {token}");
    println!("Restart relaypointd for the new token to take effect.");
    Ok(())
}

fn cmd_import_db(
    source_path: &Path,
    config_path: &Path,
    dest_db_override: Option<&Path>,
    replace: bool,
) -> Result<(), String> {
    if !source_path.exists() {
        return Err(format!(
            "Source database '{}' does not exist",
            source_path.display()
        ));
    }

    let mut cfg = if config_path.exists() {
        DaemonConfig::load_from_path(config_path)?
    } else {
        DaemonConfig::default()
    };
    cfg.apply_env_overrides();
    let dest_path = dest_db_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| cfg.resolved_db_path());

    let dst = Storage::open(&dest_path)
        .map_err(|e| format!("Failed opening destination DB '{}': {e}", dest_path.display()))?;
    let report = dst
        .import_from_db(source_path, replace)
        .map_err(|e| format!("Database import failed: {e}"))?;

    println!("Imported {} -> {}", source_path.display(), dest_path.display());
    println!("  Servers imported:          {}", report.servers_imported);
    println!("  Messages imported:         {}", report.messages_imported);
    println!("  Reactions imported:        {}", report.reactions_imported);
    println!(
        "  Channel settings imported: {}",
        report.channel_settings_imported
    );
    println!("  Preferences imported:      {}", report.preferences_imported);
    if !report.servers_needing_credentials.is_empty() {
        println!();
        println!("Note: The following servers stored SASL/PASS credentials in your desktop OS keychain,");
        println!("which is not inside relaypoint.db. Re-enter those passwords once in the client UI:");
        for srv in report.servers_needing_credentials {
            println!("  - {srv}");
        }
    }
    Ok(())
}

fn cmd_run(config_path: &Path) -> Result<(), String> {
    let mut cfg = if config_path.exists() {
        DaemonConfig::load_from_path(config_path)?
    } else {
        let mut defaults = DaemonConfig::default();
        defaults.apply_env_overrides();
        if defaults.auth_token_hash.is_empty() {
            let target_cfg_path = if let Some(parent) = config_path.parent() {
                if std::fs::create_dir_all(parent).is_ok() {
                    config_path.to_path_buf()
                } else {
                    defaults.data_dir.join("config.toml")
                }
            } else {
                defaults.data_dir.join("config.toml")
            };
            std::fs::create_dir_all(&defaults.data_dir).map_err(|e| {
                format!(
                    "Failed creating data dir '{}': {e}",
                    defaults.data_dir.display()
                )
            })?;
            let token = defaults.provision_token();
            defaults.save_private(&target_cfg_path)?;
            println!("============================================================");
            println!("Relaypoint Daemon first-run initialization complete.");
            println!("Config saved to: {}", target_cfg_path.display());
            println!("Generated Bearer Token: {token}");
            println!("============================================================");
        }
        defaults
    };

    cfg.apply_env_overrides();
    if cfg.auth_token_hash.trim().is_empty() {
        return Err(
            "No auth_token_hash configured. Run `relaypointd init` or set RELAYPOINT_AUTH_TOKEN."
                .into(),
        );
    }

    std::fs::create_dir_all(&cfg.data_dir).map_err(|e| {
        format!(
            "Failed creating data dir '{}': {e}",
            cfg.data_dir.display()
        )
    })?;
    let db_path = cfg.resolved_db_path();
    let db_str = db_path.to_string_lossy().to_string();

    if std::env::var_os("RELAYPOINT_SECRETS_DIR").is_none() {
        std::env::set_var("RELAYPOINT_SECRETS_DIR", &cfg.data_dir);
    }

    let engine = Arc::new(
        RelaypointEngine::new(
            EngineConfig {
                db_path: db_str.clone(),
                default_nick: cfg.default_nick.clone(),
                skip_default_seed: cfg.skip_default_seed,
                disable_os_vault: false,
                remote: None,
            },
            None,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("Failed initializing RelaypointEngine: {e}"))?,
    );

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Failed creating daemon Tokio runtime: {e}"))?;

    let remote_cfg = cfg.to_remote_server_config();
    let engine_srv = engine.clone();
    rt.block_on(async move {
        let handle = spawn_remote_server(engine_srv, remote_cfg).await?;
        info!(
            listen = %handle.local_addr,
            db = %db_str,
            auto_away = cfg.auto_away_enabled,
            "relaypointd ready"
        );
        if let Some(fp) = &handle.tls_fingerprint {
            info!(tls_fingerprint = %fp, "Daemon TLS certificate SHA-256 fingerprint");
        }

        wait_for_shutdown_signal().await;
        info!("Shutdown signal received; draining WebSocket clients and flushing SQLite...");
        handle.shutdown().await;
        Ok::<(), String>(())
    })?;

    engine.shutdown();
    info!("relaypointd stopped cleanly");
    Ok(())
}

fn cmd_status(config_path: &Path) -> Result<(), String> {
    let mut cfg = if config_path.exists() {
        DaemonConfig::load_from_path(config_path)?
    } else {
        DaemonConfig::default()
    };
    cfg.apply_env_overrides();

    let connect_host = normalize_status_host(&cfg.listen_addr);
    let use_tls = cfg.tls_cert_path.is_some() && cfg.tls_key_path.is_some();
    let body = check_remote_health(&connect_host, use_tls)?;
    println!("{body}");
    Ok(())
}

fn normalize_status_host(listen_addr: &str) -> String {
    if let Some(port) = listen_addr.strip_prefix("0.0.0.0:") {
        return format!("127.0.0.1:{port}");
    }
    if let Some(port) = listen_addr.strip_prefix("[::]:") {
        return format!("[::1]:{port}");
    }
    listen_addr.to_string()
}

fn detect_tailscale_ipv4() -> Option<String> {
    let out = StdCommand::new("tailscale").args(["ip", "-4"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).ok();
        let ctrl_c = tokio::signal::ctrl_c();
        if let Some(ref mut term) = sigterm {
            tokio::select! {
                _ = ctrl_c => {},
                _ = term.recv() => {},
            }
        } else {
            let _ = ctrl_c.await;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
