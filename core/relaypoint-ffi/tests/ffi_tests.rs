use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use relaypoint_core::{
    BufferHistoryPage, ConnectionPhase, DispatchResult, EngineConfig, EngineSnapshot,
    RelaypointEngine as CoreEngine, RemoteConnectionState, RemoteStatusSnapshot, RemoteTestResult,
};
use relaypoint_ffi::{
    rp_engine_create, rp_engine_destroy, rp_engine_dispatch, rp_engine_drain_events,
    rp_engine_load_buffer_history, rp_engine_raw_log, rp_engine_remote_status,
    rp_engine_search_history, rp_engine_server_inspector, rp_engine_snapshot, rp_parse_irc_line,
    rp_string_free, rp_test_remote_connection, rp_version,
};
use relaypoint_remote::{generate_auth_token, hash_auth_token, spawn_remote_server, RemoteServerConfig};

unsafe extern "C" fn test_wake_cb(user_data: *mut c_void) {
    let counter = &*(user_data as *const AtomicUsize);
    counter.fetch_add(1, Ordering::SeqCst);
}

unsafe fn take_and_free(ptr: *mut std::ffi::c_char) -> String {
    assert!(!ptr.is_null());
    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    rp_string_free(ptr);
    s
}

#[test]
fn ffi_c_abi_roundtrip() {
    unsafe {
        let ver = take_and_free(rp_version());
        assert_eq!(ver, "0.1.0");

        let line = CString::new("@time=2026-12-07T12:00:00Z;msgid=m1 :alice!a@h PRIVMSG #test :hi").unwrap();
        let parsed_json = take_and_free(rp_parse_irc_line(line.as_ptr()));
        assert!(parsed_json.contains("\"command\":\"PRIVMSG\""));
        assert!(parsed_json.contains("\"msgid\":\"m1\""));

        let wake_count = Box::new(AtomicUsize::new(0));
        let wake_ptr = Box::into_raw(wake_count);

        let cfg = CString::new(r#"{"dbPath":":memory:","defaultNick":"ffitest"}"#).unwrap();
        let engine = rp_engine_create(cfg.as_ptr(), Some(test_wake_cb), wake_ptr as *mut c_void);
        assert!(!engine.is_null());

        std::thread::sleep(std::time::Duration::from_millis(250));

        let snap_json = take_and_free(rp_engine_snapshot(engine));
        let snap: EngineSnapshot = serde_json::from_str(&snap_json).expect("valid snapshot json");
        assert!(snap.servers.iter().any(|s| s.config.id == "loopback-lab"));

        let cmd_str = serde_json::json!({
            "type": "sendUserInput",
            "serverId": "loopback-lab",
            "bufferName": "#relaypoint",
            "input": "ping echo-bot"
        })
        .to_string();
        let cmd_c = CString::new(cmd_str).unwrap();
        let res_json = take_and_free(rp_engine_dispatch(engine, cmd_c.as_ptr()));
        let res: DispatchResult = serde_json::from_str(&res_json).unwrap();
        assert!(res.ok);

        std::thread::sleep(std::time::Duration::from_millis(150));

        let events_json = take_and_free(rp_engine_drain_events(engine, 512));
        assert!(events_json.starts_with('['));

        let srv_c = CString::new("loopback-lab").unwrap();
        let insp_json = take_and_free(rp_engine_server_inspector(engine, srv_c.as_ptr()));
        assert!(insp_json.contains("RelaypointLab"));

        let raw_json = take_and_free(rp_engine_raw_log(engine, srv_c.as_ptr(), 100));
        assert!(raw_json.starts_with('['));

        let search_c = CString::new(r#"{"query":"Relaypoint"}"#).unwrap();
        let search_json = take_and_free(rp_engine_search_history(engine, search_c.as_ptr()));
        assert!(search_json.starts_with('['));

        // Local mode returns null remote status
        let local_remote_status = take_and_free(rp_engine_remote_status(engine));
        assert_eq!(local_remote_status, "null");

        let hist_c = CString::new(
            r##"{"serverId":"loopback-lab","bufferName":"#relaypoint","limit":10}"##,
        )
        .unwrap();
        let hist_json = take_and_free(rp_engine_load_buffer_history(engine, hist_c.as_ptr()));
        let page: BufferHistoryPage = serde_json::from_str(&hist_json).unwrap();
        assert_eq!(page.server_id, "loopback-lab");

        assert!(wake_ptr.as_ref().unwrap().load(Ordering::SeqCst) > 0);

        rp_engine_destroy(engine);
        drop(Box::from_raw(wake_ptr));
    }
}

#[test]
fn ffi_remote_engine_roundtrip() {
    let daemon_engine = Arc::new(
        CoreEngine::new(
            EngineConfig {
                db_path: ":memory:".to_string(),
                default_nick: "ffidaemon".to_string(),
                skip_default_seed: false,
                disable_os_vault: true,
                remote: None,
            },
            None,
            std::ptr::null_mut(),
        )
        .unwrap(),
    );

    let wait_start = Instant::now();
    while wait_start.elapsed() < Duration::from_secs(5) {
        let _ = daemon_engine.drain_events(128);
        if daemon_engine
            .snapshot()
            .servers
            .iter()
            .any(|s| s.config.id == "loopback-lab" && s.phase == ConnectionPhase::Connected)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let token = generate_auth_token();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt
        .block_on(spawn_remote_server(
            daemon_engine.clone(),
            RemoteServerConfig {
                listen_addr: "127.0.0.1:0".into(),
                auth_token_hash: hash_auth_token(&token),
                ..Default::default()
            },
        ))
        .unwrap();
    let url = format!("ws://{}/v1/ws", handle.local_addr);

    unsafe {
        let test_cfg = serde_json::json!({
            "url": url,
            "authToken": token,
            "verifyTls": false,
            "allowInsecureWs": false
        })
        .to_string();
        let test_c = CString::new(test_cfg).unwrap();
        let test_json = take_and_free(rp_test_remote_connection(test_c.as_ptr()));
        let test_res: RemoteTestResult = serde_json::from_str(&test_json).unwrap();
        assert!(test_res.ok, "rp_test_remote_connection failed: {:?}", test_res.error);

        let wake_count = Box::new(AtomicUsize::new(0));
        let wake_ptr = Box::into_raw(wake_count);
        let eng_cfg = serde_json::json!({
            "dbPath": ":memory:",
            "defaultNick": "ffidaemon",
            "remote": {
                "url": url,
                "authToken": token,
                "verifyTls": false,
                "clientName": "FFIRemoteTest"
            }
        })
        .to_string();
        let eng_c = CString::new(eng_cfg).unwrap();
        let engine = rp_engine_create(eng_c.as_ptr(), Some(test_wake_cb), wake_ptr as *mut c_void);
        assert!(!engine.is_null());

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut connected = false;
        while Instant::now() < deadline {
            let _ = take_and_free(rp_engine_drain_events(engine, 256));
            let st_json = take_and_free(rp_engine_remote_status(engine));
            if let Ok(st) = serde_json::from_str::<RemoteStatusSnapshot>(&st_json) {
                if st.state == RemoteConnectionState::Connected
                    && !serde_json::from_str::<EngineSnapshot>(&take_and_free(rp_engine_snapshot(
                        engine,
                    )))
                    .unwrap()
                    .servers
                    .is_empty()
                {
                    connected = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(connected, "Remote FFI engine should connect and hydrate");
        assert!(wake_ptr.as_ref().unwrap().load(Ordering::SeqCst) > 0);

        rp_engine_destroy(engine);
        drop(Box::from_raw(wake_ptr));
    }

    rt.block_on(handle.shutdown());
    daemon_engine.shutdown();
}
