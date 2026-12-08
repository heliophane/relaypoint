use std::fs::{self, OpenOptions};
use std::io::{BufReader, Write};
use std::path::Path;
use std::sync::Arc;

use relaypoint_core::sha256_fingerprint_colon;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;
use url::Url;

/// Normalizes user-entered remote endpoint strings (`ws://`, `wss://`, `http://`, `https://`, or `host:port`)
/// into a canonical WebSocket URL ending with `/v1/ws` when no explicit path is provided.
pub fn normalize_remote_ws_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Remote URL cannot be empty".into());
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("wss://{trimmed}")
    };
    let mut url = Url::parse(&with_scheme).map_err(|e| format!("Invalid remote URL: {e}"))?;
    match url.scheme() {
        "ws" | "wss" => {}
        "http" => {
            let _ = url.set_scheme("ws");
        }
        "https" => {
            let _ = url.set_scheme("wss");
        }
        other => {
            return Err(format!("Unsupported URL scheme '{other}' (expected ws:// or wss://)"));
        }
    }
    if url.host_str().is_none() {
        return Err("Remote URL must include a host".into());
    }
    if url.path().is_empty() || url.path() == "/" {
        url.set_path("/v1/ws");
    }
    Ok(url)
}

/// Builds a `tokio_rustls::TlsAcceptor` from PEM cert & key files and returns the leaf SHA-256 fingerprint.
pub fn build_server_tls_acceptor(
    cert_path: &Path,
    key_path: &Path,
) -> Result<(TlsAcceptor, String), String> {
    let cert_file = fs::File::open(cert_path)
        .map_err(|e| format!("Failed opening TLS cert '{}': {e}", cert_path.display()))?;
    let mut cert_reader = BufReader::new(cert_file);
    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_reader)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed parsing TLS cert '{}': {e}", cert_path.display()))?;
    let leaf = certs
        .first()
        .ok_or_else(|| format!("No certificates found in '{}'", cert_path.display()))?;
    let fingerprint = sha256_fingerprint_colon(leaf.as_ref());

    let key_file = fs::File::open(key_path)
        .map_err(|e| format!("Failed opening TLS key '{}': {e}", key_path.display()))?;
    let mut key_reader = BufReader::new(key_file);
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut key_reader)
        .map_err(|e| format!("Failed parsing TLS key '{}': {e}", key_path.display()))?
        .ok_or_else(|| format!("No private key found in '{}'", key_path.display()))?;

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let server_cfg = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS protocol config error: {e}"))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("Invalid TLS cert/key pair: {e}"))?;

    Ok((TlsAcceptor::from(Arc::new(server_cfg)), fingerprint))
}

/// Generates a self-signed X.509 certificate & private key for `sans` and writes PEM files (key mode `0600`).
/// Returns the uppercase colon-separated SHA-256 certificate fingerprint.
pub fn generate_self_signed_cert(
    sans: &[String],
    cert_path: &Path,
    key_path: &Path,
) -> Result<String, String> {
    if let Some(parent) = cert_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed creating cert dir: {e}"))?;
        }
    }
    if let Some(parent) = key_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed creating key dir: {e}"))?;
        }
    }

    let effective_sans = if sans.is_empty() {
        vec!["localhost".to_string(), "127.0.0.1".to_string()]
    } else {
        sans.to_vec()
    };
    let certified = rcgen::generate_simple_self_signed(effective_sans)
        .map_err(|e| format!("Failed generating self-signed certificate: {e}"))?;
    let fp = sha256_fingerprint_colon(certified.cert.der().as_ref());

    fs::write(cert_path, certified.cert.pem())
        .map_err(|e| format!("Failed writing cert '{}': {e}", cert_path.display()))?;

    let key_pem = certified.key_pair.serialize_pem();
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(key_path)
        .map_err(|e| format!("Failed writing key '{}': {e}", key_path.display()))?;
    f.write_all(key_pem.as_bytes())
        .map_err(|e| format!("Failed writing key bytes: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(key_path, fs::Permissions::from_mode(0o600));
    }

    Ok(fp)
}
