use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicUsize, Ordering};

use relaypoint_core::{DispatchResult, EngineSnapshot};
use relaypoint_ffi::{
    rp_engine_create, rp_engine_destroy, rp_engine_dispatch, rp_engine_drain_events,
    rp_engine_raw_log, rp_engine_search_history, rp_engine_server_inspector, rp_engine_snapshot,
    rp_parse_irc_line, rp_string_free, rp_version,
};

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

        assert!(wake_ptr.as_ref().unwrap().load(Ordering::SeqCst) > 0);

        rp_engine_destroy(engine);
        drop(Box::from_raw(wake_ptr));
    }
}
