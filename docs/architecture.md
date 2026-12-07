# Relaypoint Architecture

## Overview

Relaypoint isolates all IRC/IRCv3 protocol state, TLS transport, SASL authentication, SQLite persistence, and telemetry inside a shared Rust workspace (`core/`), exposing a thin, panic-safe C ABI (`core/relaypoint-ffi`) consumed natively by macOS (Swift 6 + AppKit/SwiftUI) and Windows (WinUI 3 + .NET 8 `[LibraryImport]`).

```text
+-----------------------------------+      +-----------------------------------+
| macOS Native UI (Swift 6/SwiftUI) |      | Windows Native UI (WinUI 3/.NET8) |
|  - RelaypointStore (@MainActor)   |      |  - MainViewModel (DispatcherQueue)|
|  - Native Desktop Notifications   |      |  - XAML Virtualized ListViews     |
+-----------------+-----------------+      +-----------------+-----------------+
                  |  C ABI (relaypoint.h)                    |
                  +--------------------+---------------------+
                                       |
                        +--------------v--------------+
                        |  core/relaypoint-ffi        |
                        |  (extern "C", catch_unwind) |
                        +--------------+--------------+
                                       |
                        +--------------v--------------+
                        |  core/relaypoint-core       |
                        |  - Tokio Multi-Server Loop  |
                        |  - TLS + SHA-256 Pinning    |
                        |  - In-Process Loopback Lab  |
                        |  - Bounded EventOutbox      |
                        |  - Batched SQLite Writer    |
                        +-------+--------------+------+
                                |              |
               +----------------v--+        +--v------------------+
               | relaypoint-irc    |        | relaypoint-storage  |
               | - IRCv3 Tags      |        | - SQLite WAL Mode   |
               | - CAP 302 / SASL  |        | - FTS5 Search Index |
               | - ISUPPORT / Batch|        | - Reactions/Redacts |
               +-------------------+        +---------------------+
```

## Threading & FFI Event Loop

1. **Non-blocking I/O Workers:** Each server connection runs as an independent Tokio task inside `RelaypointEngine`. Incoming IRC lines are parsed immediately via `IrcMessage::parse_bytes` (UTF-8 with Latin-1 fallback), updating per-server runtime state and pushing delta `EngineEvent`s into a bounded `VecDeque` outbox (`16,384` cap).
2. **Coalesced Wake Callback:** Pushing into an empty outbox (or every 256th event during heavy bursts) invokes `RpWakeCallback(user_data)`. The platform UI schedules a single drain pass on its main/UI thread.
3. **Batched UI Drain (`rp_engine_drain_events`):** The UI drains up to `512` events per tick, preserving main-thread responsiveness during 500–1,000+ message bursts and yielding back to the run loop between ticks if more events remain.
4. **Batched Persistence:** Socket loops never wait on disk I/O. Database inserts (`StoredMessage`) are sent over an unbounded channel to a dedicated SQLite writer task that commits batches of up to 128 messages or every 60 ms in WAL mode.

## Security & Modern IRC Support

- **TLS & Certificate Pinning:** Uses `rustls` (`ring` provider) with OS trust roots (`rustls-native-certs`), `webpki-roots` fallback, optional PEM client certificates for `SASL EXTERNAL`, and `FingerprintAwareVerifier` computing and verifying uppercase colon-separated SHA-256 leaf fingerprints.
- **SASL Mechanisms:** Supports `PLAIN` (400-byte chunking + raw log payload redaction), `EXTERNAL`, and RFC 5802/7677 `SCRAM-SHA-256` with server-signature verification.
- **IRCv3 Extensions:** `message-tags`, `server-time`, `cap-notify`, `batch`, `chghost`, `setname`, `away-notify`, `account-notify`, `multi-prefix`, `echo-message`, `labeled-response`, `standard-replies` (`FAIL`/`WARN`/`NOTE`), `extended-join`, `+reply`, `+draft/react`, `draft/message-redaction` (`REDACT`), and `draft/chathistory`.
