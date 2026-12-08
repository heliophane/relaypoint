# Relaypoint Architecture

## Overview & Monorepo Design

Relaypoint isolates all IRC/IRCv3 protocol parsing, TLS transport, SASL/NickServ authentication, credential-vault integration, SQLite persistence, and remote session sync inside a shared Rust workspace (`core/`), exposing a thin, panic-safe C ABI (`core/relaypoint-ffi`) consumed natively by **macOS** (Swift 6 / AppKit + SwiftUI) and **Windows** (WinUI 3 / .NET 8 `[LibraryImport]`).

Keeping the desktop clients, core crates, and headless daemon (`relaypoint-daemon`) in a single monorepo prevents protocol drift: `EngineCommand`, `EngineEvent`, `EngineSnapshot`, `RemoteQuery`, `ClientFrame`, and `ServerFrame` are shared Rust definitions, and client↔daemon integration runs end-to-end under `cargo test --workspace`.

```text
+------------------------------------------+      +----------------------------------------+
| macOS Native UI (Swift 6)                |      | Windows Native UI (WinUI 3 / .NET 8)   |
|  - RelaypointStore (@MainActor)          |      |  - MainViewModel (DispatcherQueue)     |
|  - SwiftUI SplitView/Inspector +         |      |  - MicaBackdrop + 3-column XAML        |
|    AppKit TextKit 1 NSTextView transcript|      |  - Windows Credential Manager (Rust)   |
|  - SessionProfileStore (Local / Remote)  |      |                                        |
+--------------------+---------------------+      +-------------------+--------------------+
                     |         C ABI (relaypoint.h, 14 exports)       |
                     +-----------------------+------------------------+
                                             |
                              +--------------v--------------+
                              | core/relaypoint-ffi         |
                              | (extern "C", catch_unwind)  |
                              | EngineBackend:              |
                              |  - Local(RelaypointEngine)  |
                              |  - Remote(RemoteEngineClient)
                              +-------+--------------+------+
                                      |              |
           Local (default)            |              | Remote (optional, Tailscale / TLS)
                                      |              v
                                      |   +-------------------------+
                                      |   | core/relaypoint-remote  |
                                      |   | - RemoteEngineClient    |
                                      |   |   (wss:// or TS ws://)  |
                                      |   +------------+------------+
                                      |                |
                                      |                v
                                      |   +-------------------------+
                                      |   | core/relaypoint-daemon  |
                                      |   | (relaypointd binary)    |
                                      |   | - spawn_remote_server   |
                                      |   +------------+------------+
                                      |                |
                                      +--------+-------+
                                               |
                              +----------------v----------------+
                              | core/relaypoint-core            |
                              | - Tokio Multi-Server Loop       |
                              | - TLS + SHA-256 Pinning         |
                              | - In-Process Loopback Lab       |
                              | - Outbox + Replay Ring + Bus    |
                              | - Batched SQLite Writer         |
                              +--------+---------------+--------+
                                       |               |
                      +----------------v--+         +--v--------------------+
                      | relaypoint-irc    |         | relaypoint-storage    |
                      | - IRCv3 Tags      |         | - SQLite WAL + FTS5   |
                      | - CAP 302 / SASL  |         | - Keyset Pagination   |
                      | - ISUPPORT / Batch|         | - SecretStore Vaults  |
                      +-------------------+         +-----------------------+
```

## C ABI Contract (`core/relaypoint-ffi`)

[`core/relaypoint-ffi/src/lib.rs`](../core/relaypoint-ffi/src/lib.rs) wraps `EngineBackend::{Local(CoreEngine), Remote(RemoteEngineClient)}` behind 14 `extern "C"` functions wrapped in `catch_unwind` ([`relaypoint.h`](../core/relaypoint-ffi/include/relaypoint.h), synced to [`macos/Sources/CRelaypoint/include/relaypoint.h`](../macos/Sources/CRelaypoint/include/relaypoint.h) by [`scripts/build-macos.sh`](../scripts/build-macos.sh) and mirrored in [`NativeMethods.cs`](../windows/Relaypoint.Core/Interop/NativeMethods.cs)):

- Lifecycle & versioning: `rp_version`, `rp_string_free`, `rp_engine_create`, `rp_engine_destroy`
- Command & event loop: `rp_engine_dispatch`, `rp_engine_drain_events`
- State & logs: `rp_engine_snapshot`, `rp_engine_server_inspector`, `rp_engine_raw_log`
- History & search: `rp_engine_search_history`, `rp_engine_load_buffer_history`
- Remote diagnostics & utilities: `rp_engine_remote_status`, `rp_test_remote_connection`, `rp_parse_irc_line`

All structured inputs and outputs are UTF-8 camelCase JSON strings freed via `rp_string_free`. Passing `remote: Some(RemoteConfig)` in `EngineConfig` transparently selects `RemoteEngineClient`; omitting `remote` (or passing `null`) runs `RelaypointEngine` locally in-process. `EngineConfig.disableOsVault` (or `RELAYPOINT_DISABLE_KEYCHAIN`) forces `MemorySecretStore` for automated tests and ephemeral sessions.

## Threading, Event Loop & Persistence

1. **Non-blocking I/O Workers:** Each IRC server connection runs as an independent Tokio task inside [`RelaypointEngine`](../core/relaypoint-core/src/engine.rs). Incoming wire lines are parsed immediately via `IrcMessage::parse_bytes` (UTF-8 with Latin-1 fallback), with 30 s keepalive `PING`/`PONG` RTT measurement, 900 ms inspector snapshots, and exponential reconnect backoff ([`connection.rs`](../core/relaypoint-core/src/connection.rs)).
2. **Coalesced FFI Outbox & Batched UI Drain:** Both local `RelaypointEngine` and `RemoteEngineClient` push `EngineEvent`s into a bounded `16,384`-entry `VecDeque` outbox. Transitioning from empty→non-empty (or every 256th queued event) invokes `RpWakeCallback(user_data)`. Platform UIs drain up to `512` events per tick (`rp_engine_drain_events`), yielding back to the run loop between ticks during 500–1,000+ message bursts. The macOS store retains up to `2,000` messages per buffer and `4,000` raw wire entries per server in memory.
3. **Multi-Subscriber Event Bus & Replay Ring:** `RelaypointEngine` fans out events over a `tokio::sync::broadcast` channel (`4,096` capacity) alongside a monotonic-`seq` replay ring buffer (`EVENT_RING_CAP = 8,192`). `RawLine` and `NotificationTriggered` events are excluded from the replay ring (`seq = 0`) so reconnecting remote clients never flood Tailscale with wire logs or replay stale desktop notifications.
4. **Off-Socket Batched SQLite Writer & Shutdown Barrier:** Socket tasks never block on disk I/O. `DbWriteOp` writes (`Message`, `Redact`, `Reaction`, `MarkRead`, `EnsureUnreadBaseline`, `Flush`) flow over an unbounded `mpsc` channel to a dedicated SQLite writer task that commits batches of up to `128` messages or every `60 ms` in WAL mode (`PRAGMA journal_mode = WAL`, `synchronous = NORMAL`, `foreign_keys = ON`, `busy_timeout = 5000`). `RelaypointEngine::shutdown()` sends a flush barrier so pending messages commit cleanly before `relaypointd` exits.
5. **Multi-Client Unread Tracking & Scrollback Pagination:** [`Storage`](../core/relaypoint-storage/src/lib.rs) tracks active buffers per attached client (`client_active_buffers` — when all clients detach, no buffer suppresses unread counters), persists monotonic `last_read_ts` values in `channel_settings`, recomputes unread/mention counts on startup, hydrates `reply_preview_nick` / `reply_preview_text` for loaded replies, supports `(before_ts_ms, before_id)` keyset cursor pagination (`load_recent_messages_before` / `has_messages_before_cursor`), and supports migrating an existing local `relaypoint.db` via `Storage::import_from_db`.

## Remote Session Protocol (`core/relaypoint-remote`)

[`core/relaypoint-remote`](../core/relaypoint-remote/src/lib.rs) powers `relaypointd` (`spawn_remote_server`) and `RemoteEngineClient` using protocol version `1` over HTTP/1.1 WebSockets:

- **Endpoints:** `GET /v1/health` returns JSON daemon health (`ok`, `version`, `protocolVersion`, `connectedClients`, `serverCount`); `GET /v1/ws` upgrades to the bidirectional JSON frame stream.
- **Authentication:** `Authorization: Bearer <token>` is verified on HTTP upgrade in constant time against a salted PBKDF2-HMAC-SHA256 hash (`100,000` iterations, `pbkdf2-sha256$<iters>$<salt_hex>$<dk_hex>`); unauthorized upgrades receive HTTP `401`.
- **Frames ([`protocol.rs`](../core/relaypoint-remote/src/protocol.rs)):**
  - `ClientFrame`: `Hello` (`protocolVersion`, `clientName`, `resumeSessionId`, `resumeSeq`, `subscribeRawLog`, `snapshotMessagesPerBuffer`), `Command`, `Query` (`Snapshot`, `ServerInspector`, `RawLog`, `SearchHistory`, `BufferHistory`), `SetActiveBuffer`, `SetRawLogSubscription`, and `Ping`.
  - `ServerFrame`: `HelloOk` (`sessionId`, `currentSeq`, `resumed`, optional `snapshot`, `daemonInfo`), `HelloErr`, `Event { seq, event }`, `CommandResult`, `QueryResult`, and `Pong`.
- **Sync, Bandwidth & Auto-Away:** Short disconnects resume seamlessly from `resumeSeq` via missed delta events; expired sessions fall back to a bounded `EngineSnapshot` (default `200` messages per buffer + `hasMoreHistory`) with older pages fetched on demand via `BufferHistory`. Raw IRC wire logs (`RawLine`) only stream when a client enables `SetRawLogSubscription` (e.g., when DevTools is open). `RemoteEngineClient` connects asynchronously with exponential backoff and `15 s` keepalive pings (`10 s` pong timeout) for laptop sleep/wake resilience. When configured, `relaypointd` sets `AWAY` on IRC after `auto_away_delay_secs` with zero attached clients while preserving manual `/away` states.
- **Tailscale-Friendly TLS Policy:** `wss://` supports WebPKI/OS trust roots or explicit SHA-256 certificate fingerprint pinning via `FingerprintAwareVerifier`. Plain `ws://` is automatically allowed for loopback (`127.0.0.1`, `::1`, `localhost`) and Tailscale CGNAT/ULA/MagicDNS destinations (`100.64.0.0/10`, `fd7a:115c:a1e0::/48`, `*.ts.net`), and blocked on other hosts unless `allowInsecureWs` is explicitly enabled.

## Security, Authentication & Credential Vaults

- **IRC TLS & Pinning ([`tls.rs`](../core/relaypoint-core/src/tls.rs)):** Uses `rustls` (`ring`) with `rustls-native-certs` + `webpki-roots` fallback, optional PEM client certificates (`SASL EXTERNAL`), and `FingerprintAwareVerifier` for uppercase colon-separated SHA-256 leaf fingerprint inspection and pinning.
- **Authentication Strategies & SASL ([`sasl.rs`](../core/relaypoint-irc/src/sasl.rs)):** Supports `AuthMethod` (`none`, `sasl`, `saslOrNickServ`, `nickServ`) and `SaslMechanism` (`auto`, `scramSha256`, `plain`, `external`). In `Auto`, `SaslSession` prefers `SCRAM-SHA-256` (with RFC 5802/7677 server-signature verification) and falls back to `PLAIN` upon `908` (`RPL_SASLMECHS`) or pre-challenge `904` (`ERR_SASLFAIL`). Blank `saslUsername` falls back to the active nick; registration `PASS` and post-`001` `PRIVMSG <nickserv_service> :IDENTIFY` fallback are supported when configured.
- **OS & Daemon Credential Storage ([`secrets.rs`](../core/relaypoint-storage/src/secrets.rs)):** SQLite stores only credential key references (`sasl_password_ref`, `server_password_ref`), never plaintext passwords (legacy plaintext `sasl_password` columns are scrubbed into the vault on startup):
  - **macOS:** `MacosKeychainStore` (`Security.framework`, service `com.relaypoint.irc.credentials`); [`SessionProfileStore`](../macos/Sources/RelaypointCore/SessionProfileStore.swift) stores the remote daemon bearer token separately under `com.relaypoint.irc.remote`.
  - **Windows:** `WindowsCredentialStore` (`advapi32.dll` generic credentials prefixed `Relaypoint/`).
  - **Linux / `relaypointd`:** `FileSecretStore` (`ChaCha20-Poly1305` `secrets.enc` with atomic `0600` writes and a 32-byte `master.key` resolved via `RELAYPOINT_MASTER_KEY_FILE`, systemd `$CREDENTIALS_DIRECTORY/master.key`, or `<secrets_dir>/master.key`).
  - **Tests / Mock / `:memory:`:** `MemorySecretStore`.
  - `ServerConfig::redacted()` strips secrets from snapshots/events, and outgoing `PASS`, `AUTHENTICATE` (`PLAIN`), and `NickServ IDENTIFY` wire lines are masked in `RawIrcEntry`.

## IRCv3 Extensions & Native macOS Client Notes

- **Negotiated `CAP LS 302` Extensions (`DEFAULT_REQUESTED_CAPS` in [`cap.rs`](../core/relaypoint-irc/src/cap.rs)):** `sasl`, `message-tags`, `server-time`, `cap-notify`, `batch`, `chghost`, `setname`, `away-notify`, `account-notify`, `multi-prefix`, `echo-message`, `labeled-response`, `standard-replies`, `extended-join`, `invite-notify`, `account-tag`, `draft/chathistory`, and `draft/message-redaction`, alongside `+reply` and `+draft/react` message tags (`+typing` tag parsing is included in [`tags.rs`](../core/relaypoint-irc/src/tags.rs)).
- **macOS Hybrid SwiftUI + AppKit UI:** [`MainWindowView.swift`](../macos/Sources/RelaypointApp/Views/MainWindowView.swift) pairs SwiftUI `NavigationSplitView` + `.inspector` Liquid Glass chrome (`.ultraThinMaterial` fallback on macOS 14–15, [`LiquidGlassStyle.swift`](../macos/Sources/RelaypointApp/Design/LiquidGlassStyle.swift)) with an AppKit TextKit 1 `NSTextView` transcript ([`ChatTimelineView.swift`](../macos/Sources/RelaypointApp/Views/ChatTimelineView.swift)) for multi-line click-drag selection, incremental appends without losing selection/scroll position, inline find, clickable URLs, and native context actions. [`ViewState.swift`](../macos/Sources/RelaypointApp/ViewState.swift) aliases `@LocalState` to `SwiftUI.State` and [`Package.swift`](../macos/Package.swift) auto-wires the Command Line Tools `TestingMacros` plugin path so the app and Swift Testing suite build without requiring full `Xcode.app`.
