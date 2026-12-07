use std::num::NonZeroU32;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::message::IrcMessage;

type HmacSha256 = Hmac<Sha256>;

/// Server authentication strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AuthMethod {
    None,
    Sasl,
    #[default]
    SaslOrNickServ,
    NickServ,
}

impl AuthMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Sasl => "sasl",
            Self::SaslOrNickServ => "saslOrNickServ",
            Self::NickServ => "nickServ",
        }
    }

    pub fn from_stored(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" => Self::None,
            "sasl" => Self::Sasl,
            "nickserv" | "nick_serv" => Self::NickServ,
            _ => Self::SaslOrNickServ,
        }
    }

    pub fn uses_sasl(self) -> bool {
        matches!(self, Self::Sasl | Self::SaslOrNickServ)
    }

    pub fn allows_nickserv(self) -> bool {
        matches!(self, Self::SaslOrNickServ | Self::NickServ)
    }
}

/// Supported SASL authentication mechanisms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SaslMechanism {
    #[default]
    Auto,
    Plain,
    External,
    ScramSha256,
}

impl SaslMechanism {
    pub fn wire_name(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Plain => Some("PLAIN"),
            Self::External => Some("EXTERNAL"),
            Self::ScramSha256 => Some("SCRAM-SHA-256"),
        }
    }
}

/// Credentials configured for a server connection.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SaslCredentials {
    pub mechanism: SaslMechanism,
    pub username: String,
    pub password: String,
    pub authzid: Option<String>,
}

impl SaslCredentials {
    pub fn is_configured(&self, has_client_cert: bool) -> bool {
        match self.mechanism {
            SaslMechanism::External => has_client_cert,
            SaslMechanism::Plain | SaslMechanism::ScramSha256 => {
                !self.username.is_empty() && !self.password.is_empty()
            }
            SaslMechanism::Auto => {
                has_client_cert || (!self.username.is_empty() && !self.password.is_empty())
            }
        }
    }
}

/// Outcome produced by the SASL state machine on each incoming IRC message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaslStep {
    None,
    Send(Vec<IrcMessage>),
    Succeeded(String),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActiveMechanism {
    Plain,
    External,
    ScramSha256(ScramState),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ScramPhase {
    AwaitingInitialPlus,
    AwaitingServerFirst,
    AwaitingServerFinal,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ScramState {
    phase: ScramPhase,
    client_nonce: String,
    client_first_bare: String,
    salted_password: Option<[u8; 32]>,
    auth_message: Option<String>,
    expected_server_signature: Option<[u8; 32]>,
}

/// Stateful SASL handshake coordinator supporting `PLAIN`, `EXTERNAL`, and `SCRAM-SHA-256`.
#[derive(Debug, Clone)]
pub struct SaslSession {
    creds: SaslCredentials,
    active: ActiveMechanism,
    incoming_chunks: String,
    finished: bool,
    pending_scram_904_skip: bool,
}

impl SaslSession {
    /// Chooses an appropriate mechanism and initiates `AUTHENTICATE <MECH>`.
    pub fn start(
        creds: SaslCredentials,
        available_mechs: &[String],
        has_client_cert: bool,
    ) -> Result<(Self, IrcMessage), String> {
        let selected = select_mechanism(&creds, available_mechs, has_client_cert)?;
        let mech_wire = match selected {
            ActiveMechanism::Plain => "PLAIN",
            ActiveMechanism::External => "EXTERNAL",
            ActiveMechanism::ScramSha256(_) => "SCRAM-SHA-256",
        };
        let session = Self {
            creds,
            active: selected,
            incoming_chunks: String::new(),
            finished: false,
            pending_scram_904_skip: false,
        };
        Ok((session, IrcMessage::authenticate(mech_wire)))
    }

    /// Creates a `SCRAM-SHA-256` session with a caller-provided deterministic nonce (used in tests).
    pub fn start_scram_with_nonce(
        creds: SaslCredentials,
        client_nonce: String,
    ) -> (Self, IrcMessage) {
        let escaped_user = scram_escape_username(&creds.username);
        let client_first_bare = format!("n={escaped_user},r={client_nonce}");
        let session = Self {
            creds,
            active: ActiveMechanism::ScramSha256(ScramState {
                phase: ScramPhase::AwaitingInitialPlus,
                client_nonce,
                client_first_bare,
                salted_password: None,
                auth_message: None,
                expected_server_signature: None,
            }),
            incoming_chunks: String::new(),
            finished: false,
            pending_scram_904_skip: false,
        };
        (session, IrcMessage::authenticate("SCRAM-SHA-256"))
    }

    pub fn mechanism_name(&self) -> &'static str {
        match self.active {
            ActiveMechanism::Plain => "PLAIN",
            ActiveMechanism::External => "EXTERNAL",
            ActiveMechanism::ScramSha256(_) => "SCRAM-SHA-256",
        }
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Advances the SASL exchange on `AUTHENTICATE` or numerics `900`-`908`.
    pub fn handle_message(&mut self, msg: &IrcMessage) -> SaslStep {
        if self.finished {
            return SaslStep::None;
        }

        match msg.command.as_str() {
            "AUTHENTICATE" => {
                self.pending_scram_904_skip = false;
                let chunk = msg.param(0).unwrap_or("");
                self.handle_authenticate_chunk(chunk)
            }
            // 903 RPL_SASLSUCCESS, 900 RPL_LOGGEDIN
            "903" => {
                self.finished = true;
                self.pending_scram_904_skip = false;
                SaslStep::Succeeded(format!("SASL {} succeeded", self.mechanism_name()))
            }
            // 904 ERR_SASLFAIL, 905 ERR_SASLTOOLONG, 906 ERR_SASLABORTED, 907 ERR_SASLALREADY
            "904" => {
                if self.pending_scram_904_skip {
                    self.pending_scram_904_skip = false;
                    return SaslStep::None;
                }
                if self.can_fallback_scram_to_plain(None) {
                    return self.switch_to_plain(false);
                }
                self.finished = true;
                let detail = msg
                    .trailing()
                    .unwrap_or("SASL authentication failed")
                    .to_string();
                SaslStep::Failed(detail)
            }
            "905" | "906" => {
                self.finished = true;
                self.pending_scram_904_skip = false;
                let detail = msg
                    .trailing()
                    .unwrap_or("SASL authentication failed")
                    .to_string();
                SaslStep::Failed(detail)
            }
            "907" => {
                self.finished = true;
                self.pending_scram_904_skip = false;
                SaslStep::Succeeded("Already authenticated".to_string())
            }
            "908" => {
                // RPL_SASLMECHS: server lists supported mechanisms after rejection
                let advertised = (msg.params.len() >= 3).then(|| msg.param(1)).flatten();
                if self.can_fallback_scram_to_plain(advertised) {
                    return self.switch_to_plain(true);
                }
                self.finished = true;
                let detail = msg
                    .trailing()
                    .unwrap_or("Unsupported SASL mechanism")
                    .to_string();
                SaslStep::Failed(detail)
            }
            _ => SaslStep::None,
        }
    }

    fn can_fallback_scram_to_plain(&self, advertised_mechs: Option<&str>) -> bool {
        if self.creds.mechanism != SaslMechanism::Auto
            || self.creds.username.is_empty()
            || self.creds.password.is_empty()
        {
            return false;
        }
        let is_scram_prechallenge = matches!(
            self.active,
            ActiveMechanism::ScramSha256(ref st) if st.phase == ScramPhase::AwaitingInitialPlus
        );
        if !is_scram_prechallenge {
            return false;
        }
        match advertised_mechs {
            Some(list) if !list.trim().is_empty() => list
                .split([',', ' '])
                .any(|m| m.trim().eq_ignore_ascii_case("PLAIN")),
            _ => true,
        }
    }

    fn switch_to_plain(&mut self, skip_trailing_904: bool) -> SaslStep {
        self.active = ActiveMechanism::Plain;
        self.incoming_chunks.clear();
        self.pending_scram_904_skip = skip_trailing_904;
        SaslStep::Send(vec![IrcMessage::authenticate("PLAIN")])
    }

    fn handle_authenticate_chunk(&mut self, chunk: &str) -> SaslStep {
        if chunk == "+" {
            let buffered = std::mem::take(&mut self.incoming_chunks);
            return self.process_challenge(&buffered);
        }

        self.incoming_chunks.push_str(chunk);
        if chunk.len() < 400 {
            let buffered = std::mem::take(&mut self.incoming_chunks);
            return self.process_challenge(&buffered);
        }

        // Wait for remaining 400-byte chunks.
        SaslStep::None
    }

    fn process_challenge(&mut self, b64_challenge: &str) -> SaslStep {
        match &mut self.active {
            ActiveMechanism::Plain => {
                let authzid = self.creds.authzid.as_deref().unwrap_or("");
                let mut raw = Vec::new();
                raw.extend_from_slice(authzid.as_bytes());
                raw.push(0);
                raw.extend_from_slice(self.creds.username.as_bytes());
                raw.push(0);
                raw.extend_from_slice(self.creds.password.as_bytes());
                SaslStep::Send(encode_authenticate_chunks(&raw))
            }
            ActiveMechanism::External => {
                if let Some(authzid) = self.creds.authzid.as_deref().filter(|s| !s.is_empty()) {
                    SaslStep::Send(encode_authenticate_chunks(authzid.as_bytes()))
                } else {
                    SaslStep::Send(vec![IrcMessage::authenticate("+")])
                }
            }
            ActiveMechanism::ScramSha256(state) => {
                let password = self.creds.password.clone();
                let authzid = self.creds.authzid.clone();
                handle_scram_challenge(state, &password, authzid.as_deref(), b64_challenge)
            }
        }
    }
}

fn select_mechanism(
    creds: &SaslCredentials,
    available_mechs: &[String],
    has_client_cert: bool,
) -> Result<ActiveMechanism, String> {
    let server_supports = |name: &str| -> bool {
        available_mechs.is_empty()
            || available_mechs
                .iter()
                .any(|m| m.eq_ignore_ascii_case(name))
    };

    let chosen = match creds.mechanism {
        SaslMechanism::External => {
            if !has_client_cert {
                return Err("SASL EXTERNAL requires a client TLS certificate".to_string());
            }
            if !server_supports("EXTERNAL") {
                return Err("Server does not advertise SASL EXTERNAL".to_string());
            }
            ActiveMechanism::External
        }
        SaslMechanism::Plain => {
            if !server_supports("PLAIN") {
                return Err("Server does not advertise SASL PLAIN".to_string());
            }
            ActiveMechanism::Plain
        }
        SaslMechanism::ScramSha256 => {
            if !server_supports("SCRAM-SHA-256") {
                return Err("Server does not advertise SASL SCRAM-SHA-256".to_string());
            }
            ActiveMechanism::ScramSha256(new_scram_state(&creds.username))
        }
        SaslMechanism::Auto => {
            if has_client_cert && server_supports("EXTERNAL") {
                ActiveMechanism::External
            } else if !creds.username.is_empty()
                && !creds.password.is_empty()
                && server_supports("SCRAM-SHA-256")
            {
                ActiveMechanism::ScramSha256(new_scram_state(&creds.username))
            } else if !creds.username.is_empty()
                && !creds.password.is_empty()
                && server_supports("PLAIN")
            {
                ActiveMechanism::Plain
            } else {
                return Err(format!(
                    "No mutually supported SASL mechanism (server advertised: {:?})",
                    available_mechs
                ));
            }
        }
    };

    Ok(chosen)
}

fn new_scram_state(username: &str) -> ScramState {
    let mut nonce_bytes = [0u8; 18];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let client_nonce = B64.encode(nonce_bytes);
    let escaped = scram_escape_username(username);
    ScramState {
        phase: ScramPhase::AwaitingInitialPlus,
        client_nonce: client_nonce.clone(),
        client_first_bare: format!("n={escaped},r={client_nonce}"),
        salted_password: None,
        auth_message: None,
        expected_server_signature: None,
    }
}

fn handle_scram_challenge(
    state: &mut ScramState,
    password: &str,
    authzid: Option<&str>,
    b64_challenge: &str,
) -> SaslStep {
    match state.phase {
        ScramPhase::AwaitingInitialPlus => {
            let gs2_header = match authzid.filter(|a| !a.is_empty()) {
                Some(a) => format!("n,a={},", scram_escape_username(a)),
                None => "n,,".to_string(),
            };
            let client_first = format!("{gs2_header}{}", state.client_first_bare);
            state.phase = ScramPhase::AwaitingServerFirst;
            SaslStep::Send(encode_authenticate_chunks(client_first.as_bytes()))
        }
        ScramPhase::AwaitingServerFirst => {
            let decoded_bytes = match B64.decode(b64_challenge) {
                Ok(b) => b,
                Err(e) => return SaslStep::Failed(format!("Invalid base64 server-first: {e}")),
            };
            let server_first = match String::from_utf8(decoded_bytes) {
                Ok(s) => s,
                Err(e) => return SaslStep::Failed(format!("Invalid UTF-8 server-first: {e}")),
            };

            let mut combined_nonce = None;
            let mut salt_b64 = None;
            let mut iterations = None;
            for part in server_first.split(',') {
                if let Some(v) = part.strip_prefix("r=") {
                    combined_nonce = Some(v.to_string());
                } else if let Some(v) = part.strip_prefix("s=") {
                    salt_b64 = Some(v.to_string());
                } else if let Some(v) = part.strip_prefix("i=") {
                    iterations = v.parse::<u32>().ok();
                }
            }

            let (Some(nonce), Some(salt_b64), Some(iter)) = (combined_nonce, salt_b64, iterations)
            else {
                return SaslStep::Failed("Malformed SCRAM server-first-message".to_string());
            };

            if !nonce.starts_with(&state.client_nonce) || nonce.len() <= state.client_nonce.len() {
                return SaslStep::Failed("SCRAM server nonce does not extend client nonce".to_string());
            }
            let Some(nz_iter) = NonZeroU32::new(iter) else {
                return SaslStep::Failed("SCRAM iteration count must be positive".to_string());
            };
            let salt = match B64.decode(&salt_b64) {
                Ok(s) => s,
                Err(e) => return SaslStep::Failed(format!("Invalid SCRAM salt base64: {e}")),
            };

            // SaltedPassword := Hi(Normalize(password), salt, i)
            let mut salted_password = [0u8; 32];
            pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, nz_iter.get(), &mut salted_password);

            let gs2_header = match authzid.filter(|a| !a.is_empty()) {
                Some(a) => format!("n,a={},", scram_escape_username(a)),
                None => "n,,".to_string(),
            };
            let channel_binding = B64.encode(gs2_header.as_bytes());
            let client_final_without_proof = format!("c={channel_binding},r={nonce}");
            let auth_message = format!(
                "{},{},{}",
                state.client_first_bare, server_first, client_final_without_proof
            );

            // ClientKey := HMAC(SaltedPassword, "Client Key")
            let client_key = hmac_sha256(&salted_password, b"Client Key");
            // StoredKey := H(ClientKey)
            let stored_key: [u8; 32] = Sha256::digest(client_key).into();
            // ClientSignature := HMAC(StoredKey, AuthMessage)
            let client_sig = hmac_sha256(&stored_key, auth_message.as_bytes());
            // ClientProof := ClientKey XOR ClientSignature
            let mut client_proof = [0u8; 32];
            for i in 0..32 {
                client_proof[i] = client_key[i] ^ client_sig[i];
            }

            // ServerKey := HMAC(SaltedPassword, "Server Key")
            let server_key = hmac_sha256(&salted_password, b"Server Key");
            // ServerSignature := HMAC(ServerKey, AuthMessage)
            let expected_server_sig = hmac_sha256(&server_key, auth_message.as_bytes());

            state.salted_password = Some(salted_password);
            state.auth_message = Some(auth_message);
            state.expected_server_signature = Some(expected_server_sig);
            state.phase = ScramPhase::AwaitingServerFinal;

            let client_final = format!(
                "{client_final_without_proof},p={}",
                B64.encode(client_proof)
            );
            SaslStep::Send(encode_authenticate_chunks(client_final.as_bytes()))
        }
        ScramPhase::AwaitingServerFinal => {
            let decoded_bytes = match B64.decode(b64_challenge) {
                Ok(b) => b,
                Err(e) => return SaslStep::Failed(format!("Invalid base64 server-final: {e}")),
            };
            let server_final = match String::from_utf8(decoded_bytes) {
                Ok(s) => s,
                Err(e) => return SaslStep::Failed(format!("Invalid UTF-8 server-final: {e}")),
            };

            if let Some(err) = server_final.strip_prefix("e=") {
                return SaslStep::Failed(format!("SCRAM server error: {err}"));
            }
            let Some(verifier_b64) = server_final.strip_prefix("v=") else {
                return SaslStep::Failed("Malformed SCRAM server-final-message".to_string());
            };
            let verifier = match B64.decode(verifier_b64) {
                Ok(v) => v,
                Err(e) => return SaslStep::Failed(format!("Invalid SCRAM verifier base64: {e}")),
            };
            let Some(expected) = state.expected_server_signature else {
                return SaslStep::Failed("Missing expected SCRAM server signature".to_string());
            };
            if verifier.as_slice() != expected {
                return SaslStep::Failed("SCRAM server signature verification failed".to_string());
            }

            state.phase = ScramPhase::Done;
            // Per IRCv3 SASL spec, client sends `AUTHENTICATE +` to acknowledge empty response.
            SaslStep::Send(vec![IrcMessage::authenticate("+")])
        }
        ScramPhase::Done => SaslStep::None,
    }
}

/// Computes `HMAC-SHA256(key, data)` for SCRAM key derivation & verification.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(key).expect("HMAC accepts any key size");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

/// Escapes `=` and `,` in SASL/SCRAM authcid/authzid names per RFC 5802.
pub fn scram_escape_username(raw: &str) -> String {
    raw.replace('=', "=3D").replace(',', "=2C")
}

/// Base64-encodes `raw` and chunks into 400-byte `AUTHENTICATE` lines per IRCv3 SASL spec.
/// When the encoded payload is empty or an exact multiple of 400 bytes, appends `AUTHENTICATE +`.
pub fn encode_authenticate_chunks(raw: &[u8]) -> Vec<IrcMessage> {
    if raw.is_empty() {
        return vec![IrcMessage::authenticate("+")];
    }
    let b64 = B64.encode(raw);
    let bytes = b64.as_bytes();
    let mut msgs = Vec::new();
    for chunk in bytes.chunks(400) {
        let s = std::str::from_utf8(chunk).expect("base64 is valid ASCII");
        msgs.push(IrcMessage::authenticate(s));
    }
    if bytes.len().is_multiple_of(400) {
        msgs.push(IrcMessage::authenticate("+"));
    }
    msgs
}
