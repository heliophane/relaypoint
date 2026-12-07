use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::StorageError;

/// Canonical account key for storing a server's SASL / NickServ password.
pub fn sasl_secret_account(server_id: &str) -> String {
    format!("relaypoint:{server_id}:sasl")
}

/// Canonical account key for storing a server connection `PASS` credential.
pub fn server_pass_secret_account(server_id: &str) -> String {
    format!("relaypoint:{server_id}:server_pass")
}

/// Pluggable credential vault interface (macOS Keychain, Windows Credential Manager, or in-memory).
pub trait SecretStore: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn get_secret(&self, account_key: &str) -> Result<Option<String>, StorageError>;
    fn set_secret(&self, account_key: &str, secret: &str) -> Result<(), StorageError>;
    fn delete_secret(&self, account_key: &str) -> Result<(), StorageError>;
}

/// Opens the appropriate `SecretStore` for the current platform and storage mode.
/// Ephemeral (`:memory:`) DBs and mock servers should pass `use_os_vault = false`.
pub fn open_secret_store(use_os_vault: bool) -> Arc<dyn SecretStore> {
    if !use_os_vault {
        return Arc::new(MemorySecretStore::new());
    }

    #[cfg(target_os = "macos")]
    {
        Arc::new(MacosKeychainStore)
    }

    #[cfg(target_os = "windows")]
    {
        Arc::new(WindowsCredentialStore)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Arc::new(MemorySecretStore::new())
    }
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
