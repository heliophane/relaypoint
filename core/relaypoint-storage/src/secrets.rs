use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::rngs::OsRng;
use rand::RngCore;

use crate::StorageError;

/// Canonical account key for storing a server's SASL / NickServ password.
pub fn sasl_secret_account(server_id: &str) -> String {
    format!("relaypoint:{server_id}:sasl")
}

/// Canonical account key for storing a server connection `PASS` credential.
pub fn server_pass_secret_account(server_id: &str) -> String {
    format!("relaypoint:{server_id}:server_pass")
}

/// Pluggable credential vault interface (macOS Keychain, Windows Credential Manager, encrypted file vault, or in-memory).
pub trait SecretStore: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn get_secret(&self, account_key: &str) -> Result<Option<String>, StorageError>;
    fn set_secret(&self, account_key: &str, secret: &str) -> Result<(), StorageError>;
    fn delete_secret(&self, account_key: &str) -> Result<(), StorageError>;
}

/// Opens the appropriate `SecretStore` for the current platform and storage mode.
/// Ephemeral (`:memory:`) DBs and mock servers should pass `use_os_vault = false`.
pub fn open_secret_store(use_os_vault: bool) -> Arc<dyn SecretStore> {
    open_secret_store_for_path(use_os_vault, "")
}

/// Opens the appropriate `SecretStore`, anchoring Linux's encrypted file vault alongside `db_path`.
pub fn open_secret_store_for_path(use_os_vault: bool, db_path: &str) -> Arc<dyn SecretStore> {
    if !use_os_vault || db_path == ":memory:" {
        return Arc::new(MemorySecretStore::new());
    }

    #[cfg(target_os = "macos")]
    {
        let _ = db_path;
        Arc::new(MacosKeychainStore)
    }

    #[cfg(target_os = "windows")]
    {
        let _ = db_path;
        Arc::new(WindowsCredentialStore)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let dir = std::env::var_os("RELAYPOINT_SECRETS_DIR")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| {
                let p = Path::new(db_path);
                match p.parent() {
                    Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
                    _ => PathBuf::from("."),
                }
            });
        Arc::new(FileSecretStore::new(dir))
    }
}

/// Encrypted on-disk secret store (`ChaCha20-Poly1305`) for Linux/headless daemons.
#[derive(Debug)]
pub struct FileSecretStore {
    vault_path: PathBuf,
    master_key_override: Option<PathBuf>,
    io_lock: Mutex<()>,
}

impl FileSecretStore {
    const MAGIC: &'static [u8; 6] = b"RPSEC1";
    const NONCE_LEN: usize = 12;

    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            vault_path: dir.as_ref().join("secrets.enc"),
            master_key_override: None,
            io_lock: Mutex::new(()),
        }
    }

    pub fn with_master_key_path(dir: impl AsRef<Path>, master_key_path: impl AsRef<Path>) -> Self {
        Self {
            vault_path: dir.as_ref().join("secrets.enc"),
            master_key_override: Some(master_key_path.as_ref().to_path_buf()),
            io_lock: Mutex::new(()),
        }
    }

    fn vault_dir(&self) -> &Path {
        self.vault_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    fn resolve_master_key_path(&self) -> PathBuf {
        if let Some(ref explicit) = self.master_key_override {
            return explicit.clone();
        }
        if let Some(env_path) = std::env::var_os("RELAYPOINT_MASTER_KEY_FILE") {
            let p = PathBuf::from(env_path);
            if !p.as_os_str().is_empty() {
                return p;
            }
        }
        if let Some(cred_dir) = std::env::var_os("CREDENTIALS_DIRECTORY") {
            let candidate = PathBuf::from(cred_dir).join("master.key");
            if candidate.exists() {
                return candidate;
            }
        }
        self.vault_dir().join("master.key")
    }

    fn load_or_create_key(&self, create_if_missing: bool) -> Result<Option<[u8; 32]>, StorageError> {
        let key_path = self.resolve_master_key_path();
        if key_path.exists() {
            let bytes = fs::read(&key_path)
                .map_err(|e| StorageError::Secret(format!("failed reading master key {}: {e}", key_path.display())))?;
            return parse_master_key(&bytes).map(Some);
        }
        if !create_if_missing {
            return Ok(None);
        }
        if let Some(parent) = key_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| StorageError::Secret(format!("failed creating key dir {}: {e}", parent.display())))?;
            }
        }
        let mut raw_key = [0u8; 32];
        OsRng.fill_bytes(&mut raw_key);
        let hex_line = format!("{}\n", hex::encode(raw_key));
        write_private_atomic(&key_path, hex_line.as_bytes())?;
        Ok(Some(raw_key))
    }

    fn load_entries(&self) -> Result<HashMap<String, String>, StorageError> {
        if !self.vault_path.exists() {
            return Ok(HashMap::new());
        }
        let key_bytes = self
            .load_or_create_key(false)?
            .ok_or_else(|| StorageError::Secret("missing master key for existing encrypted secret vault".into()))?;
        let data = fs::read(&self.vault_path)
            .map_err(|e| StorageError::Secret(format!("failed reading secret vault: {e}")))?;
        if data.len() < Self::MAGIC.len() + Self::NONCE_LEN + 16 || &data[..6] != Self::MAGIC {
            return Err(StorageError::Secret("corrupt or unsupported encrypted secret vault header".into()));
        }
        let nonce_slice = &data[6..6 + Self::NONCE_LEN];
        let ciphertext = &data[6 + Self::NONCE_LEN..];
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&key_bytes));
        let plaintext = cipher
            .decrypt(Nonce::from_slice(nonce_slice), ciphertext)
            .map_err(|_| StorageError::Secret("failed decrypting secret vault (wrong key or tampered file)".into()))?;
        let map: HashMap<String, String> = serde_json::from_slice(&plaintext)?;
        Ok(map)
    }

    fn save_entries(&self, entries: &HashMap<String, String>) -> Result<(), StorageError> {
        fs::create_dir_all(self.vault_dir())
            .map_err(|e| StorageError::Secret(format!("failed creating vault dir: {e}")))?;
        let key_bytes = self
            .load_or_create_key(true)?
            .ok_or_else(|| StorageError::Secret("failed provisioning master key".into()))?;
        let plaintext = serde_json::to_vec(entries)?;
        let mut nonce_bytes = [0u8; Self::NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&key_bytes));
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_slice())
            .map_err(|e| StorageError::Secret(format!("secret encryption failed: {e}")))?;

        let mut payload = Vec::with_capacity(Self::MAGIC.len() + Self::NONCE_LEN + ciphertext.len());
        payload.extend_from_slice(Self::MAGIC);
        payload.extend_from_slice(&nonce_bytes);
        payload.extend_from_slice(&ciphertext);
        write_private_atomic(&self.vault_path, &payload)
    }
}

impl SecretStore for FileSecretStore {
    fn backend_name(&self) -> &'static str {
        "Encrypted File Vault"
    }

    fn get_secret(&self, account_key: &str) -> Result<Option<String>, StorageError> {
        let _guard = self.io_lock.lock().map_err(|_| StorageError::Poisoned)?;
        let entries = self.load_entries()?;
        Ok(entries.get(account_key).cloned())
    }

    fn set_secret(&self, account_key: &str, secret: &str) -> Result<(), StorageError> {
        let _guard = self.io_lock.lock().map_err(|_| StorageError::Poisoned)?;
        let mut entries = self.load_entries()?;
        entries.insert(account_key.to_string(), secret.to_string());
        self.save_entries(&entries)
    }

    fn delete_secret(&self, account_key: &str) -> Result<(), StorageError> {
        let _guard = self.io_lock.lock().map_err(|_| StorageError::Poisoned)?;
        if !self.vault_path.exists() {
            return Ok(());
        }
        let mut entries = self.load_entries()?;
        if entries.remove(account_key).is_some() {
            self.save_entries(&entries)?;
        }
        Ok(())
    }
}

fn parse_master_key(raw: &[u8]) -> Result<[u8; 32], StorageError> {
    if raw.len() == 32 {
        let mut out = [0u8; 32];
        out.copy_from_slice(raw);
        return Ok(out);
    }
    let text = std::str::from_utf8(raw)
        .map_err(|_| StorageError::Secret("master key must be 32 raw bytes or 64 hex chars".into()))?
        .trim();
    let decoded = hex::decode(text)
        .map_err(|e| StorageError::Secret(format!("invalid hex master key: {e}")))?;
    if decoded.len() != 32 {
        return Err(StorageError::Secret(format!(
            "master key must decode to 32 bytes, got {}",
            decoded.len()
        )));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&decoded);
    Ok(out)
}

fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("vault");
    let mut rand_suffix = [0u8; 6];
    OsRng.fill_bytes(&mut rand_suffix);
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}", hex::encode(rand_suffix)));

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(&tmp_path)
        .map_err(|e| StorageError::Secret(format!("failed creating temp vault file: {e}")))?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(StorageError::Secret(format!("failed writing vault file: {e}")));
    }
    drop(file);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        StorageError::Secret(format!("failed committing vault file {}: {e}", path.display()))
    })
}

/// Ephemeral in-memory credential store used by tests, `:memory:` DBs, and mock loopback servers.
#[derive(Debug, Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn backend_name(&self) -> &'static str {
        "MemorySecretStore"
    }

    fn get_secret(&self, account_key: &str) -> Result<Option<String>, StorageError> {
        let guard = self.entries.lock().map_err(|_| StorageError::Poisoned)?;
        Ok(guard.get(account_key).cloned())
    }

    fn set_secret(&self, account_key: &str, secret: &str) -> Result<(), StorageError> {
        let mut guard = self.entries.lock().map_err(|_| StorageError::Poisoned)?;
        guard.insert(account_key.to_string(), secret.to_string());
        Ok(())
    }

    fn delete_secret(&self, account_key: &str) -> Result<(), StorageError> {
        let mut guard = self.entries.lock().map_err(|_| StorageError::Poisoned)?;
        guard.remove(account_key);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
#[derive(Debug, Default)]
pub struct MacosKeychainStore;

#[cfg(target_os = "macos")]
impl MacosKeychainStore {
    const SERVICE: &'static str = "com.relaypoint.irc.credentials";
    const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;
}

#[cfg(target_os = "macos")]
impl SecretStore for MacosKeychainStore {
    fn backend_name(&self) -> &'static str {
        "macOS Keychain"
    }

    fn get_secret(&self, account_key: &str) -> Result<Option<String>, StorageError> {
        match security_framework::passwords::get_generic_password(Self::SERVICE, account_key) {
            Ok(bytes) => {
                let s = String::from_utf8(bytes)
                    .map_err(|e| StorageError::Secret(format!("non-UTF-8 keychain secret: {e}")))?;
                Ok(Some(s))
            }
            Err(err) if err.code() == Self::ERR_SEC_ITEM_NOT_FOUND => Ok(None),
            Err(err) => Err(StorageError::Secret(format!(
                "keychain read failed ({}): {err}",
                err.code()
            ))),
        }
    }

    fn set_secret(&self, account_key: &str, secret: &str) -> Result<(), StorageError> {
        security_framework::passwords::set_generic_password(
            Self::SERVICE,
            account_key,
            secret.as_bytes(),
        )
        .map_err(|err| StorageError::Secret(format!("keychain write failed ({}): {err}", err.code())))
    }

    fn delete_secret(&self, account_key: &str) -> Result<(), StorageError> {
        match security_framework::passwords::delete_generic_password(Self::SERVICE, account_key) {
            Ok(()) => Ok(()),
            Err(err) if err.code() == Self::ERR_SEC_ITEM_NOT_FOUND => Ok(()),
            Err(err) => Err(StorageError::Secret(format!(
                "keychain delete failed ({}): {err}",
                err.code()
            ))),
        }
    }
}

#[cfg(target_os = "windows")]
#[derive(Debug, Default)]
pub struct WindowsCredentialStore;

#[cfg(target_os = "windows")]
impl WindowsCredentialStore {
    const TARGET_PREFIX: &'static str = "Relaypoint/";

    fn target_name_utf16(account_key: &str) -> Vec<u16> {
        let mut wide: Vec<u16> = format!("{}{account_key}", Self::TARGET_PREFIX)
            .encode_utf16()
            .collect();
        wide.push(0);
        wide
    }
}

#[cfg(target_os = "windows")]
mod win32_cred {
    use std::ffi::c_void;

    pub const CRED_TYPE_GENERIC: u32 = 1;
    pub const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
    pub const ERROR_NOT_FOUND: u32 = 1168;

    #[repr(C)]
    pub struct FILETIME {
        pub dw_low_date_time: u32,
        pub dw_high_date_time: u32,
    }

    #[repr(C)]
    pub struct CREDENTIALW {
        pub flags: u32,
        pub cred_type: u32,
        pub target_name: *mut u16,
        pub comment: *mut u16,
        pub last_written: FILETIME,
        pub credential_blob_size: u32,
        pub credential_blob: *mut u8,
        pub persist: u32,
        pub attribute_count: u32,
        pub attributes: *mut c_void,
        pub target_alias: *mut u16,
        pub user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        pub fn CredWriteW(credential: *mut CREDENTIALW, flags: u32) -> i32;
        pub fn CredReadW(
            target_name: *const u16,
            cred_type: u32,
            flags: u32,
            credential: *mut *mut CREDENTIALW,
        ) -> i32;
        pub fn CredDeleteW(target_name: *const u16, cred_type: u32, flags: u32) -> i32;
        pub fn CredFree(buffer: *mut c_void);
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLastError() -> u32;
    }
}

#[cfg(target_os = "windows")]
impl SecretStore for WindowsCredentialStore {
    fn backend_name(&self) -> &'static str {
        "Windows Credential Manager"
    }

    fn get_secret(&self, account_key: &str) -> Result<Option<String>, StorageError> {
        let target = Self::target_name_utf16(account_key);
        let mut cred_ptr: *mut win32_cred::CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `target` is null-terminated UTF-16 and `cred_ptr` receives a buffer freed via `CredFree`.
        let ok = unsafe {
            win32_cred::CredReadW(
                target.as_ptr(),
                win32_cred::CRED_TYPE_GENERIC,
                0,
                &mut cred_ptr,
            )
        };
        if ok == 0 {
            let err = unsafe { win32_cred::GetLastError() };
            if err == win32_cred::ERROR_NOT_FOUND {
                return Ok(None);
            }
            return Err(StorageError::Secret(format!("CredReadW failed ({err})")));
        }

        // SAFETY: `cred_ptr` is non-null on success and stays valid until `CredFree`.
        let result = unsafe {
            let cred = &*cred_ptr;
            if cred.credential_blob.is_null() || cred.credential_blob_size == 0 {
                Ok(Some(String::new()))
            } else {
                let bytes = std::slice::from_raw_parts(
                    cred.credential_blob,
                    cred.credential_blob_size as usize,
                );
                String::from_utf8(bytes.to_vec())
                    .map(Some)
                    .map_err(|e| StorageError::Secret(format!("non-UTF-8 credential blob: {e}")))
            }
        };
        unsafe { win32_cred::CredFree(cred_ptr.cast()) };
        result
    }

    fn set_secret(&self, account_key: &str, secret: &str) -> Result<(), StorageError> {
        let mut target = Self::target_name_utf16(account_key);
        let mut user: Vec<u16> = account_key.encode_utf16().chain(std::iter::once(0)).collect();
        let mut blob = secret.as_bytes().to_vec();
        let mut cred = win32_cred::CREDENTIALW {
            flags: 0,
            cred_type: win32_cred::CRED_TYPE_GENERIC,
            target_name: target.as_mut_ptr(),
            comment: std::ptr::null_mut(),
            last_written: win32_cred::FILETIME {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            },
            credential_blob_size: blob.len() as u32,
            credential_blob: blob.as_mut_ptr(),
            persist: win32_cred::CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: std::ptr::null_mut(),
            target_alias: std::ptr::null_mut(),
            user_name: user.as_mut_ptr(),
        };
        // SAFETY: All pointers point into stack Vecs alive for the duration of `CredWriteW`.
        let ok = unsafe { win32_cred::CredWriteW(&mut cred, 0) };
        if ok == 0 {
            let err = unsafe { win32_cred::GetLastError() };
            return Err(StorageError::Secret(format!("CredWriteW failed ({err})")));
        }
        Ok(())
    }

    fn delete_secret(&self, account_key: &str) -> Result<(), StorageError> {
        let target = Self::target_name_utf16(account_key);
        // SAFETY: `target` is null-terminated UTF-16.
        let ok = unsafe { win32_cred::CredDeleteW(target.as_ptr(), win32_cred::CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let err = unsafe { win32_cred::GetLastError() };
            if err != win32_cred::ERROR_NOT_FOUND {
                return Err(StorageError::Secret(format!("CredDeleteW failed ({err})")));
            }
        }
        Ok(())
    }
}
