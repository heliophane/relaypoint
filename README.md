# Relaypoint

A native, high-performance, multi-server IRC and IRCv3 client for **macOS** (Swift 6 / AppKit + SwiftUI) and **Windows** (WinUI 3 / .NET 8), powered by a shared Rust protocol, TLS, and SQLite FTS5 storage engine.

## Features

- **Shared Rust Core (`core/`):**
  - Full IRC & IRCv3 parser/serializer (`@tags`, escaping, UTF-8 with Latin-1 fallback, CTCP, format stripping).
  - `CAP LS 302` negotiation, `cap-notify` (`NEW`/`DEL`), `batch` tracking (flat & nested), `labeled-response`, and `standard-replies` (`FAIL`/`WARN`/`NOTE`).
  - SASL `PLAIN`, `EXTERNAL`, and full `SCRAM-SHA-256` with server signature verification.
  - `rustls` TLS with native OS trust roots, optional PEM client cert auth, and SHA-256 certificate fingerprint inspection/pinning.
  - SQLite WAL + FTS5 local history search, reactions (`+draft/react`), replies (`+reply`), and redactions (`REDACT`).
- **Built-in Developer & Protocol Tools:**
  - **Raw IRC Console:** Per-server live wire log with incoming/outgoing badges, tag counts, `CAP`/`SASL`/`BATCH`/`Tags` filters, Pause/Resume, Copy, and raw line injection.
  - **Connection & State Inspector:** Negotiated capabilities, searchable `005 ISUPPORT` tokens, active batches, TLS SHA-256 fingerprint, RTT latency metrics, throughput, and reconnect state.
  - **Mock / Loopback Lab:** Built-in in-process IRCv3 server (`Relaypoint Loopback Lab`) with 100/500/1,000 message burst stress tests, full IRCv3 feature showcase, mention/DM simulation, and disconnect/reconnect testing.
- **Native Desktop UX:**
  - Authentic macOS 26/27 **Liquid Glass** UI (`NavigationSplitView`, `.inspector`, floating glass composer, morphing glass DevTools controls, and soft scroll edges with `.ultraThinMaterial` fallback on macOS 14–15) plus Windows 11 **Mica** backdrop parity.
  - Multi-server collapsible tree (`*status`, `#channels`, `@DMs`), unread & mention counters, keyboard-first shortcuts (`⌘K`, `⌘N`, `⌘F`, `⌥⌘I`, `⌥⌘U`, `⌘1`–`⌘9`), Tab nick completion, `↑`/`↓` command history, grouped/compact typography, light/dark/system themes, and bundle-safe native notifications.

## Repository Structure

```text
relaypoint/
├── Cargo.toml                           # Rust workspace root
├── scripts/
│   ├── build-macos.sh                   # Build Rust staticlib + macOS binary
│   ├── run-macos.sh                     # Build & launch macOS client
│   └── bundle-macos-app.sh              # Package dist/Relaypoint.app
├── core/
│   ├── relaypoint-irc/                  # Pure IRC/IRCv3 protocol, SASL, CAP, ISUPPORT
│   ├── relaypoint-storage/              # SQLite WAL + FTS5 searchable message store
│   ├── relaypoint-core/                 # Multi-server Tokio engine, TLS, Loopback Lab
│   └── relaypoint-ffi/                  # C ABI (include/relaypoint.h) static/shared lib
├── macos/                               # Native Swift 6 macOS app + tests
├── windows/                             # Native WinUI 3 (.NET 8) scaffold + P/Invoke
└── docs/
    ├── architecture.md
    └── milestones.md
```

## Building & Running on macOS

**Prerequisites:** Rust (`rustc`/`cargo`) and Apple Swift toolchain (`swift` / Xcode Command Line Tools).

1. **Run all Rust unit & integration tests:**
   ```bash
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   ```
2. **Build & run the macOS client:**
   ```bash
   ./scripts/run-macos.sh
   ```
3. **Run the headless macOS smoke test (Loopback Lab + IRCv3 showcase + burst + FTS5):**
   ```bash
   ./scripts/run-macos.sh --smoke-test
   ```
4. **Run the macOS Swift test suite (uses Swift Testing, works with Command Line Tools without Xcode.app):**
   ```bash
   ./scripts/build-macos.sh
   swift test --package-path macos
   ```
5. **Create a standalone `.app` bundle (for native notifications & Finder launch):**
   ```bash
   ./scripts/bundle-macos-app.sh --release
   open dist/Relaypoint.app
   ```

## Windows Setup (WinUI 3)

See [windows/README.md](windows/README.md) for MSVC + .NET 8 + Windows App SDK build instructions.

## Documentation

- [Architecture Overview](docs/architecture.md)
- [Next Implementation Milestones](docs/milestones.md)
