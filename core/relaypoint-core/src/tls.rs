use std::fs::File;
use std::io::BufReader;
use std::sync::{Arc, Mutex};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as RustlsError, RootCertStore, SignatureScheme};
use sha2::{Digest, Sha256};
use tokio_rustls::TlsConnector;

use crate::models::{ServerConfig, TlsInspectorInfo};

#[allow(deprecated)]
fn default_provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Formats a DER-encoded X.509 certificate SHA-256 fingerprint as uppercase colon-separated hex (`AA:BB:...`).
pub fn sha256_fingerprint_colon(der: &[u8]) -> String {
    let digest = Sha256::digest(der);
    let mut out = String::with_capacity(digest.len() * 3);
    for (i, b) in digest.iter().enumerate() {
        if i > 0 {
            out.push(':');
        }
        use std::fmt::Write;
        let _ = write!(out, "{b:02X}");
    }
    out
}

/// Normalizes a SHA-256 hex fingerprint (strips `:`, `-`, whitespace and uppercases).
pub fn normalize_fingerprint(fp: &str) -> String {
    fp.chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Verifies server certificates using WebPKI roots and/or pinned SHA-256 certificate fingerprints,
/// recording the observed leaf certificate SHA-256 into `TlsInspectorInfo`.
#[derive(Debug)]
pub struct FingerprintAwareVerifier {
    webpki: Option<Arc<WebPkiServerVerifier>>,
    verify_chain: bool,
    pinned_fingerprint_normalized: Option<String>,
    pinned_fingerprint_display: Option<String>,
    observed: Arc<Mutex<TlsInspectorInfo>>,
}

impl FingerprintAwareVerifier {
    pub fn new(
        roots: Arc<RootCertStore>,
        verify_chain: bool,
        pinned_fingerprint: Option<String>,
        observed: Arc<Mutex<TlsInspectorInfo>>,
    ) -> Result<Self, String> {
        let provider = Arc::new(default_provider());
        let webpki = if verify_chain {
            Some(
                WebPkiServerVerifier::builder_with_provider(roots, provider)
                    .build()
                    .map_err(|e| format!("Failed to build WebPKI verifier: {e}"))?,
            )
        } else {
            None
        };

        let cleaned = pinned_fingerprint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| (normalize_fingerprint(s), s.to_string()));

        Ok(Self {
            webpki,
            verify_chain,
            pinned_fingerprint_normalized: cleaned.as_ref().map(|c| c.0.clone()),
            pinned_fingerprint_display: cleaned.map(|c| c.1),
            observed,
        })
    }
}

impl ServerCertVerifier for FingerprintAwareVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        let actual_colon = sha256_fingerprint_colon(end_entity.as_ref());
        let actual_norm = normalize_fingerprint(&actual_colon);

        let pin_match = self
            .pinned_fingerprint_normalized
            .as_ref()
            .map(|expected| expected == &actual_norm);

        {
            if let Ok(mut info) = self.observed.lock() {
                info.enabled = true;
                info.observed_fingerprint = Some(actual_colon.clone());
                info.pinned_fingerprint = self.pinned_fingerprint_display.clone();
                info.fingerprint_matched = pin_match;
            }
        }

        if let Some(matched) = pin_match {
            if !matched {
                if let Ok(mut info) = self.observed.lock() {
                    info.verified = false;
                    info.note = Some("Pinned SHA-256 certificate fingerprint mismatch".to_string());
                }
                return Err(RustlsError::General(format!(
                    "TLS certificate fingerprint mismatch (observed {actual_colon})"
                )));
            }
            // Pinned fingerprint matches explicitly; if verify_chain is also enabled, check chain too unless self-signed pinning was requested.
            if self.verify_chain {
                if let Some(webpki) = &self.webpki {
                    // If chain verification fails on a self-signed cert when pinned, keep clear diagnostic;
                    // if user wants self-signed pin without CA verification they disable verify_tls.
                    webpki.verify_server_cert(
                        end_entity,
                        intermediates,
                        server_name,
                        ocsp_response,
                        now,
                    )?;
                }
            }
            if let Ok(mut info) = self.observed.lock() {
                info.verified = true;
                info.note = Some(if self.verify_chain {
                    "Chain & pinned SHA-256 fingerprint verified".to_string()
                } else {
                    "Pinned SHA-256 fingerprint verified".to_string()
                });
            }
            return Ok(ServerCertVerified::assertion());
        }

        if self.verify_chain {
            let webpki = self
                .webpki
                .as_ref()
                .ok_or_else(|| RustlsError::General("Missing WebPKI verifier".into()))?;
            let res = webpki.verify_server_cert(
                end_entity,
                intermediates,
                server_name,
                ocsp_response,
                now,
            );
            if let Ok(mut info) = self.observed.lock() {
                match &res {
                    Ok(_) => {
                        info.verified = true;
                        info.note = Some("OS/WebPKI certificate chain verified".to_string());
                    }
                    Err(err) => {
                        info.verified = false;
                        info.note = Some(format!("Certificate verification failed: {err}"));
                    }
                }
            }
            res
        } else {
            if let Ok(mut info) = self.observed.lock() {
                info.verified = false;
                info.note = Some("TLS verification disabled (unverified certificate)".to_string());
            }
            Ok(ServerCertVerified::assertion())
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        let provider = default_provider();
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        let provider = default_provider();
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Builds a `tokio_rustls::TlsConnector` configured with native + WebPKI roots, optional client cert,
/// and SHA-256 fingerprint verification/inspection.
pub fn build_tls_connector(
    config: &ServerConfig,
    observed_tls: Arc<Mutex<TlsInspectorInfo>>,
) -> Result<TlsConnector, String> {
    build_tls_connector_with_options(
        config.verify_tls,
        config.cert_fingerprint_sha256.clone(),
        config.client_cert_path.as_deref(),
        config.client_key_path.as_deref(),
        observed_tls,
    )
}

/// Builds a `tokio_rustls::TlsConnector` for non-IRC TLS clients (such as remote daemon connections).
pub fn build_custom_tls_connector(
    verify_tls: bool,
    cert_fingerprint_sha256: Option<String>,
    observed_tls: Arc<Mutex<TlsInspectorInfo>>,
) -> Result<TlsConnector, String> {
    build_tls_connector_with_options(verify_tls, cert_fingerprint_sha256, None, None, observed_tls)
}

fn build_tls_connector_with_options(
    verify_tls: bool,
    cert_fingerprint_sha256: Option<String>,
    client_cert_path: Option<&str>,
    client_key_path: Option<&str>,
    observed_tls: Arc<Mutex<TlsInspectorInfo>>,
) -> Result<TlsConnector, String> {
    let mut root_store = RootCertStore::empty();

    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = root_store.add(cert);
    }
    if root_store.is_empty() {
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }

    let verifier = Arc::new(FingerprintAwareVerifier::new(
        Arc::new(root_store),
        verify_tls,
        cert_fingerprint_sha256,
        observed_tls.clone(),
    )?);

    let builder = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS protocol version config error: {e}"))?
        .dangerous()
        .with_custom_certificate_verifier(verifier);

    let client_config = match (
        client_cert_path.filter(|s| !s.trim().is_empty()),
        client_key_path.filter(|s| !s.trim().is_empty()),
    ) {
        (Some(cert_path), Some(key_path)) => {
            let certs = load_certs_pem(cert_path)?;
            let key = load_private_key_pem(key_path)?;
            if let Ok(mut info) = observed_tls.lock() {
                info.client_cert_loaded = true;
            }
            builder
                .with_client_auth_cert(certs, key)
                .map_err(|e| format!("Failed to configure client TLS cert: {e}"))?
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err("Both client certificate path and key path are required for client TLS auth".into());
        }
        (None, None) => builder.with_no_client_auth(),
    };

    Ok(TlsConnector::from(Arc::new(client_config)))
}

fn load_certs_pem(path: &str) -> Result<Vec<CertificateDer<'static>>, String> {
    let file = File::open(path).map_err(|e| format!("Unable to open client cert '{path}': {e}"))?;
    let mut reader = BufReader::new(file);
    let certs: Result<Vec<_>, _> = rustls_pemfile::certs(&mut reader).collect();
    let certs = certs.map_err(|e| format!("Failed parsing PEM certs in '{path}': {e}"))?;
    if certs.is_empty() {
        return Err(format!("No certificates found in '{path}'"));
    }
    Ok(certs)
}

fn load_private_key_pem(path: &str) -> Result<PrivateKeyDer<'static>, String> {
    let file = File::open(path).map_err(|e| format!("Unable to open client key '{path}': {e}"))?;
    let mut reader = BufReader::new(file);
    rustls_pemfile::private_key(&mut reader)
        .map_err(|e| format!("Failed parsing private key '{path}': {e}"))?
        .ok_or_else(|| format!("No private key found in '{path}'"))
}
