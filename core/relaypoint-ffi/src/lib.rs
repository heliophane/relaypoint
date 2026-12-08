use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use relaypoint_core::{
    BufferHistoryPage, BufferHistoryQuery, DispatchResult, EngineCommand, EngineConfig,
    EngineEvent, EngineSnapshot, RawIrcEntry, RelaypointEngine as CoreEngine, RemoteConfig,
    RemoteStatusSnapshot, RemoteTestResult, ServerInspectorSnapshot,
};
use relaypoint_irc::IrcMessage;
use relaypoint_remote::{test_remote_connection, RemoteEngineClient};
use relaypoint_storage::{HistoryQuery, HistorySearchHit};
use serde::Serialize;

enum EngineBackend {
    Local(CoreEngine),
    Remote(RemoteEngineClient),
}

impl EngineBackend {
    fn dispatch(&self, cmd: EngineCommand) -> DispatchResult {
        match self {
            Self::Local(e) => e.dispatch(cmd),
            Self::Remote(r) => r.dispatch(cmd),
        }
    }

    fn drain_events(&self, max_events: usize) -> Vec<EngineEvent> {
        match self {
            Self::Local(e) => e.drain_events(max_events),
            Self::Remote(r) => r.drain_events(max_events),
        }
    }

    fn snapshot(&self) -> EngineSnapshot {
        match self {
            Self::Local(e) => e.snapshot(),
            Self::Remote(r) => r.snapshot(),
        }
    }

    fn server_inspector(&self, server_id: &str) -> Option<ServerInspectorSnapshot> {
        match self {
            Self::Local(e) => e.server_inspector(server_id),
            Self::Remote(r) => r.server_inspector(server_id),
        }
    }

    fn raw_log(&self, server_id: &str, limit: usize) -> Vec<RawIrcEntry> {
        match self {
            Self::Local(e) => e.raw_log(server_id, limit),
            Self::Remote(r) => r.raw_log(server_id, limit),
        }
    }

    fn search_history(&self, query: &HistoryQuery) -> Vec<HistorySearchHit> {
        match self {
            Self::Local(e) => e.search_history(query),
            Self::Remote(r) => r.search_history(query),
        }
    }

    fn load_buffer_history(&self, query: &BufferHistoryQuery) -> BufferHistoryPage {
        match self {
            Self::Local(e) => e.load_buffer_history(query),
            Self::Remote(r) => r.load_buffer_history(query),
        }
    }

    fn remote_status(&self) -> Option<RemoteStatusSnapshot> {
        match self {
            Self::Local(_) => None,
            Self::Remote(r) => Some(r.remote_status()),
        }
    }
}

/// Opaque FFI handle wrapping either a local `RelaypointEngine` or a `RemoteEngineClient`.
pub struct RelaypointEngine {
    inner: EngineBackend,
}

pub type RpWakeCallback = Option<unsafe extern "C" fn(*mut c_void)>;

fn to_c_string_ptr(s: &str) -> *mut c_char {
    let cleaned = if s.contains('\0') {
        s.replace('\0', "")
    } else {
        s.to_string()
    };
    match CString::new(cleaned) {
        Ok(cs) => cs.into_raw(),
        Err(_) => CString::new("{\"error\":\"CString encoding failed\"}")
            .unwrap()
            .into_raw(),
    }
}

fn json_to_c_ptr<T: Serialize>(value: &T) -> *mut c_char {
    match serde_json::to_string(value) {
        Ok(json) => to_c_string_ptr(&json),
        Err(e) => to_c_string_ptr(&format!("{{\"error\":\"serialization error: {e}\"}}")),
    }
}

unsafe fn read_c_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
}

/// Returns the shared core crate version as a heap-allocated C string (free via `rp_string_free`).
#[no_mangle]
pub extern "C" fn rp_version() -> *mut c_char {
    catch_unwind(|| to_c_string_ptr(env!("CARGO_PKG_VERSION"))).unwrap_or(std::ptr::null_mut())
}

/// Frees a string returned by any `rp_*` function.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by this library and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn rp_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = catch_unwind(|| {
            drop(CString::from_raw(ptr));
        });
    }
}

/// Creates a new `RelaypointEngine` instance from `EngineConfig` JSON (local or remote mode).
///
/// # Safety
/// `config_json` must be a valid NUL-terminated UTF-8 string or null.
/// If `wake_cb` is provided, `user_data` must remain valid until `rp_engine_destroy` completes.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_create(
    config_json: *const c_char,
    wake_cb: RpWakeCallback,
    user_data: *mut c_void,
) -> *mut RelaypointEngine {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let cfg = match read_c_str(config_json) {
            Some(raw) if !raw.trim().is_empty() => {
                serde_json::from_str::<EngineConfig>(&raw).unwrap_or_else(|_| EngineConfig {
                    db_path: ":memory:".to_string(),
                    default_nick: "relayuser".to_string(),
                    ..Default::default()
                })
            }
            _ => EngineConfig {
                db_path: ":memory:".to_string(),
                default_nick: "relayuser".to_string(),
                ..Default::default()
            },
        };

        if let Some(remote_cfg) = cfg.remote.clone().filter(|r| !r.url.trim().is_empty()) {
            match RemoteEngineClient::new(remote_cfg, wake_cb, user_data) {
                Ok(client) => Box::into_raw(Box::new(RelaypointEngine {
                    inner: EngineBackend::Remote(client),
                })),
                Err(_) => std::ptr::null_mut(),
            }
        } else {
            match CoreEngine::new(cfg, wake_cb, user_data) {
                Ok(inner) => Box::into_raw(Box::new(RelaypointEngine {
                    inner: EngineBackend::Local(inner),
                })),
                Err(_) => std::ptr::null_mut(),
            }
        }
    }));
    res.unwrap_or(std::ptr::null_mut())
}

/// Destroys a `RelaypointEngine` created by `rp_engine_create`.
///
/// # Safety
/// `engine` must be null or a valid pointer from `rp_engine_create`, called at most once.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_destroy(engine: *mut RelaypointEngine) {
    if !engine.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(Box::from_raw(engine));
        }));
    }
}

/// Dispatches an `EngineCommand` JSON payload and returns `DispatchResult` JSON.
///
/// # Safety
/// `engine` and `command_json` must be valid non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_dispatch(
    engine: *mut RelaypointEngine,
    command_json: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return json_to_c_ptr(&DispatchResult {
                ok: false,
                error: Some("Null engine handle".into()),
                server_id: None,
            });
        }
        let Some(raw) = read_c_str(command_json) else {
            return json_to_c_ptr(&DispatchResult {
                ok: false,
                error: Some("Null command_json".into()),
                server_id: None,
            });
        };
        match serde_json::from_str::<EngineCommand>(&raw) {
            Ok(cmd) => {
                let res = (&*engine).inner.dispatch(cmd);
                json_to_c_ptr(&res)
            }
            Err(e) => json_to_c_ptr(&DispatchResult {
                ok: false,
                error: Some(format!("Invalid command JSON: {e}")),
                server_id: None,
            }),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Drains up to `max_events` queued `EngineEvent`s as a JSON array.
///
/// # Safety
/// `engine` must be a valid pointer from `rp_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_drain_events(
    engine: *mut RelaypointEngine,
    max_events: u32,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return to_c_string_ptr("[]");
        }
        let events = (&*engine).inner.drain_events(max_events.max(1) as usize);
        json_to_c_ptr(&events)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Returns the full `EngineSnapshot` JSON.
///
/// # Safety
/// `engine` must be a valid pointer from `rp_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_snapshot(engine: *mut RelaypointEngine) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return to_c_string_ptr("{\"servers\":[],\"version\":\"0.0.0\"}");
        }
        let snap = (&*engine).inner.snapshot();
        json_to_c_ptr(&snap)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Returns a `ServerInspectorSnapshot` JSON object (or `null` if unknown).
///
/// # Safety
/// `engine` and `server_id` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_server_inspector(
    engine: *mut RelaypointEngine,
    server_id: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return to_c_string_ptr("null");
        }
        let Some(id) = read_c_str(server_id) else {
            return to_c_string_ptr("null");
        };
        let inspector = (&*engine).inner.server_inspector(&id);
        json_to_c_ptr(&inspector)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Returns up to `limit` recent `RawIrcEntry` items for `server_id` as JSON array.
///
/// # Safety
/// `engine` and `server_id` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_raw_log(
    engine: *mut RelaypointEngine,
    server_id: *const c_char,
    limit: u32,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return to_c_string_ptr("[]");
        }
        let Some(id) = read_c_str(server_id) else {
            return to_c_string_ptr("[]");
        };
        let entries = (&*engine).inner.raw_log(&id, limit.max(1) as usize);
        json_to_c_ptr(&entries)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Executes an FTS5 history search and returns `Vec<HistorySearchHit>` as JSON.
///
/// # Safety
/// `engine` and `query_json` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_search_history(
    engine: *mut RelaypointEngine,
    query_json: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return to_c_string_ptr("[]");
        }
        let Some(raw) = read_c_str(query_json) else {
            return to_c_string_ptr("[]");
        };
        let Ok(query) = serde_json::from_str::<HistoryQuery>(&raw) else {
            return to_c_string_ptr("[]");
        };
        let hits = (&*engine).inner.search_history(&query);
        json_to_c_ptr(&hits)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Loads an older page of persisted messages for a buffer (`BufferHistoryQuery` -> `BufferHistoryPage` JSON).
///
/// # Safety
/// `engine` and `query_json` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_load_buffer_history(
    engine: *mut RelaypointEngine,
    query_json: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return json_to_c_ptr(&BufferHistoryPage::default());
        }
        let Some(raw) = read_c_str(query_json) else {
            return json_to_c_ptr(&BufferHistoryPage::default());
        };
        let Ok(query) = serde_json::from_str::<BufferHistoryQuery>(&raw) else {
            return json_to_c_ptr(&BufferHistoryPage::default());
        };
        let page = (&*engine).inner.load_buffer_history(&query);
        json_to_c_ptr(&page)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Returns `RemoteStatusSnapshot` JSON when running in remote mode, or `null` in local mode.
///
/// # Safety
/// `engine` must be a valid pointer from `rp_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn rp_engine_remote_status(engine: *mut RelaypointEngine) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return to_c_string_ptr("null");
        }
        let status = (&*engine).inner.remote_status();
        json_to_c_ptr(&status)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Tests connectivity, auth, RTT, and TLS certificate fingerprint for a `RemoteConfig` JSON payload.
///
/// # Safety
/// `remote_config_json` must be a valid NUL-terminated UTF-8 string or null.
#[no_mangle]
pub unsafe extern "C" fn rp_test_remote_connection(
    remote_config_json: *const c_char,
) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str(remote_config_json) else {
            return json_to_c_ptr(&RemoteTestResult {
                ok: false,
                error: Some("Null remote_config_json".into()),
                daemon_version: None,
                rtt_ms: None,
                tls_verified: None,
                observed_fingerprint: None,
                server_count: None,
            });
        };
        match serde_json::from_str::<RemoteConfig>(&raw) {
            Ok(cfg) => json_to_c_ptr(&test_remote_connection(&cfg)),
            Err(e) => json_to_c_ptr(&RemoteTestResult {
                ok: false,
                error: Some(format!("Invalid RemoteConfig JSON: {e}")),
                daemon_version: None,
                rtt_ms: None,
                tls_verified: None,
                observed_fingerprint: None,
                server_count: None,
            }),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Parses a single IRC/IRCv3 wire line into JSON (`IrcMessage`) or `{"error": ...}`.
///
/// # Safety
/// `raw_line` must be a valid NUL-terminated UTF-8 string or null.
#[no_mangle]
pub unsafe extern "C" fn rp_parse_irc_line(raw_line: *const c_char) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(raw) = read_c_str(raw_line) else {
            return to_c_string_ptr("{\"error\":\"null input\"}");
        };
        match IrcMessage::parse(&raw) {
            Ok(msg) => json_to_c_ptr(&msg),
            Err(e) => to_c_string_ptr(&format!("{{\"error\":\"{e}\"}}")),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}
