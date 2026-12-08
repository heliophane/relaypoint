# Relaypoint

A native, high-performance, multi-server IRC and IRCv3 client for **macOS** (Swift 6 / AppKit + SwiftUI) and **Windows** (WinUI 3 / .NET 8), powered by a shared Rust protocol, TLS, credential-vault, and SQLite FTS5 storage core — with an **optional 24/7 headless remote session daemon (`relaypointd`)** for persistent IRC connections and shared chat history over Tailscale.

## Features

- **Shared Rust Core (`core/`):**
  - Full IRC & IRCv3 parser/serializer (`@tags`, tag escaping, UTF-8 with Latin-1 fallback, CTCP `ACTION`, mIRC format stripping, and a slash-command parser covering `/join`, `/part`, `/msg`, `/notice`, `/nick`, `/away`, `/topic`, `/me`, `/quit`, `/whois`, `/mode`, `/kick`, `/invite`, `/reply`, `/react`, `/redact`, `/raw`, `/clear`, `/help`).
  - `CAP LS 302` negotiation (all 18 default capabilities including `sasl`, `message-tags`, `server-time`, `cap-notify`, `batch`, `chghost`, `setname`, `away-notify`, `account-notify`, `multi-prefix`, `echo-message`, `labeled-response`, `standard-replies`, `extended-join`, `invite-notify`, `account-tag`, `draft/chathistory`, `draft/message-redaction`), nested `batch` tracking, `labeled-response`, `005 ISUPPORT`, and `standard-replies` (`FAIL`/`WARN`/`NOTE`).
  - **Authentication & Platform Credential Vaults:** Configurable auth strategies (`none`, `sasl`, `saslOrNickServ` default, `nickServ`), SASL `Auto` (`SCRAM-SHA-256` with automatic fallback to `PLAIN` on `908` / pre-challenge `904`), `PLAIN`, `EXTERNAL`, and RFC 5802/7677 `SCRAM-SHA-256` with server signature verification, nick fallback when SASL username is blank, optional registration `PASS`, and automatic `NickServ IDENTIFY` fallback on `001`. Secrets live outside SQLite in **macOS Keychain** (`Security.framework`), **Windows Credential Manager** (`advapi32.dll`), or **Linux Encrypted File Vault** (`ChaCha20-Poly1305`), with automatic snapshot & outgoing raw-log redaction.
  - `rustls` (`ring`) TLS with native OS trust roots + `webpki-roots` fallback, optional PEM client cert auth (`SASL EXTERNAL`), and SHA-256 leaf certificate fingerprint inspection and pinning.
  - SQLite WAL + FTS5 local history search (`LIKE` fallback), reactions (`+draft/react`), replies (`+reply`) with startup reply-preview hydration, redactions (`REDACT`), persisted user preferences & highlight keywords, persisted monotonic `last_read_ts` unread/mention tracking, and keyset-cursor scrollback pagination (`Load older messages`).
- **Optional Remote Session Daemon (`relaypointd`):**
  - Local standalone mode is the zero-setup default; optionally deploy `relaypointd` on Debian (via Docker Compose pulling multi-arch `ghcr.io/heliophane/relaypointd:latest` or native `systemd` / `.deb`) and connect over Tailscale (`wss://` via `tailscale serve` or Tailscale `ws://`/`wss://` with SHA-256 cert pinning).
  - Multi-client active buffer tracking, monotonic delta replay on reconnect (without replaying stale notifications), optional auto-`AWAY` when all clients detach, `relaypointd import-db` local-to-daemon migration, and runtime **Local ↔ Remote** switching in Settings (`⌘,`) without losing your local database.
- **Built-in Developer & Protocol Tools** *(collapsed by default; toggle with `⌥⌘I` in a drag-resizable floating drawer)*:
  - **Raw IRC Console:** Per-server syntax-highlighted live wire log with `IN`/`OUT` badges, click-to-inspect IRCv3 `@tags` strip, `All`/`CAP`/`SASL`/`BATCH`/`Tags`/`In`/`Out` filters, text search, Pause/Resume, Copy All, Clear, raw line send, mock server line injection, redacted credentials, and on-demand streaming in Remote mode.
  - **Connection & State Inspector:** Negotiated & rejected capabilities, searchable `005 ISUPPORT` tokens, active/completed batches, pending labels, TLS SHA-256 fingerprint (with Copy), RTT latency stats, throughput, reconnect state, `Auth Status`, `Account`, and `Credential Vault` backend.
  - **Loopback Test Lab:** Built-in in-process IRCv3 duplex server (`Relaypoint Loopback Lab`) with 100/500/1,000 message burst stress tests, full IRCv3 feature showcase (`netjoin` batch, `CHGHOST`, `SETNAME`, `AWAY`, `ACCOUNT`, `CAP NEW`, `+reply`, `+draft/react`, `REDACT`, `standard-replies`), mention/DM simulation, and disconnect/reconnect testing.
- **Native Desktop UX:**
  - Classic **HexChat / XChat Aqua** 3-column IRC workspace with native macOS 26/27 **Liquid Glass** chrome (`NavigationSplitView`, `.inspector`, unified toolbar, `.ultraThinMaterial` fallback on macOS 14–15) and Windows 11 **Mica** (`BaseAlt`) scaffold parity.
  - Native AppKit TextKit 1 (`NSTextView`) two-column transcript (`[HH:mm:ss]` + right-aligned colored nick/`*` gutter + 1pt vertical divider) with smooth multi-line text selection, `⌘C`/`⌘A`, inline find bar, clickable URLs, right-click actions (`Reply (+reply)`, `React 👍/🚀/❤️`, `Redact Message`, `Copy Message Text/Full Line/Message ID`), highlight shading, and **Load older messages** pagination with scroll-offset preservation.
  - Editable channel **Topic & Classic Mode Bar (`T N S I P M K L`)** toggling live `+`/`-` `MODE` flags, `Edit / Auth…` server toolbar, and Quick Presets (`Libera.Chat`, `OFTC`, `Soju / ZNC Bouncer`, `Loopback Lab`).
  - Top-anchored **User List** grouped by `multi-prefix` rank with colored status orbs and bottom quick-action grid (`Op`, `DeOp`, `Kick`, `Whois`, `Dialog`, `Copy`).
  - Keyboard-first shortcuts (`⌘K` Quick Switcher, `⌘N` Add Server, `⌘F` History Search, `⌘,` Settings, `⌥⌘I` DevTools, `⌥⌘U` User List, `⌘1`–`⌘9` Channel Jump), Tab nick completion, `↑`/`↓` command history, persisted preferences (Light/Dark/System theme, `Monospace`/`System` transcript font, compact spacing, timestamp format, `JOIN`/`PART`/`QUIT` visibility, highlight keywords), remote status pill & reconnect banner, and bundle-safe native notifications.

## Repository Structure (Monorepo)

Client and server code intentionally share one Rust workspace so protocol types (`EngineCommand`, `EngineEvent`, `EngineSnapshot`, `RemoteQuery`) never drift and end-to-end client↔daemon tests run in a single `cargo test --workspace` pass. Docker builds use [`.dockerignore`](.dockerignore) and [`Dockerfile`](Dockerfile) to isolate build context to `Cargo.toml`, `Cargo.lock`, and `core/`.

```text
relaypoint/
├── Cargo.toml                                  # Rust workspace root (6 crates)
├── Cargo.lock                                  # Committed workspace lockfile (--locked builds)
├── Dockerfile                                  # Multi-stage Debian build for relaypointd
├── docker-compose.yml                          # Standalone Compose setup (+ optional Tailscale sidecar)
├── .github/workflows/relaypointd-ghcr.yml      # Linux CI tests/clippy + multi-arch GHCR publish
├── deploy/debian/
│   ├── relaypointd.service                     # Hardened systemd unit (DynamicUser=yes)
│   └── config.toml.example                     # Tailscale Serve / direct IP daemon config template
├── scripts/
│   ├── build-macos.sh                          # Build librelaypoint_ffi.a + sync header + Swift build
│   ├── run-macos.sh                            # Build & launch macOS client (supports --smoke-test)
│   ├── bundle-macos-app.sh                     # Package dist/Relaypoint.app
│   └── build-debian.sh                         # Build release relaypointd (+ optional .deb via cargo-deb)
├── core/
│   ├── relaypoint-irc/                         # Pure IRC/IRCv3 parser, CAP 302, SASL, ISUPPORT, batch
│   ├── relaypoint-storage/                     # SQLite WAL + FTS5 history & OS/file secret vaults
│   ├── relaypoint-core/                        # Multi-server Tokio engine, TLS, Loopback Lab
│   ├── relaypoint-remote/                      # WebSocket/TLS v1 transport & RemoteEngineClient
│   ├── relaypoint-daemon/                      # Headless relaypointd binary (CLI, systemd/Docker)
│   └── relaypoint-ffi/                         # Panic-safe C ABI (include/relaypoint.h)
├── macos/                                      # Native Swift 6 macOS app (SwiftUI + AppKit) & tests
├── windows/                                    # Native WinUI 3 (.NET 8) Mica scaffold & P/Invoke bindings
└── docs/
    ├── architecture.md                         # Threading, C ABI, remote protocol, and vault design
    ├── remote-daemon.md                        # Debian/Docker + Tailscale deployment & DB migration guide
    └── milestones.md                           # Completed milestones & upcoming roadmap
```

## Building & Running on macOS

**Prerequisites:** macOS 14+ (`MACOSX_DEPLOYMENT_TARGET=14.0`), Rust (`rustc`/`cargo`), and Apple Swift 6 toolchain (`swift` / Xcode Command Line Tools — full `Xcode.app` is not required).

1. **Run all Rust unit & integration tests + Clippy:**
   ```bash
   cargo test --workspace --locked
   cargo clippy --workspace --all-targets --locked -- -D warnings
   ```
2. **Build & launch the macOS client** *(opens directly into the connected `#relaypoint` Loopback Lab session)*:
   ```bash
   ./scripts/run-macos.sh
   ```
3. **Run the headless macOS smoke test (Loopback Lab + IRCv3 showcase + 250-message burst + FTS5):**
   ```bash
   ./scripts/run-macos.sh --smoke-test
   ```
4. **Run the macOS Swift Testing suite:**
   ```bash
   ./scripts/build-macos.sh
   swift test --package-path macos
   ```
5. **Create a standalone `.app` bundle (for native notifications & Finder launch):**
   ```bash
   ./scripts/bundle-macos-app.sh --release
   open dist/Relaypoint.app
   ```

**Connecting to a live network (e.g. Libera.Chat):** Select **Libera.Chat** in the sidebar (or press `⌘N` and pick a Quick Preset), click **Edit / Auth…**, enter your NickServ/account password (leave `Account / SASL Username` blank to use your nick), and click **Save & Connect**.

## Optional Remote Daemon (`relaypointd`)

For 24/7 IRC connections and shared SQLite FTS5 history across devices, deploy `relaypointd` on a Debian host (pulling `ghcr.io/heliophane/relaypointd:latest` via Docker Compose or building/installing natively with `systemd`), expose it over Tailscale, and switch **Settings (`⌘,`) → Session Mode** to **Remote Server**. See the [Remote Daemon Guide](docs/remote-daemon.md) for setup, Tailscale Serve vs. direct IP binding, and `import-db` migration instructions.

## Windows Setup (WinUI 3)

The `windows/` solution provides complete `.NET 8` `[LibraryImport]` P/Invoke bindings (including Remote Session and Windows Credential Manager support) alongside a 3-column WinUI 3 Mica UI scaffold maintained from macOS (not yet compiled/tested on a Windows host). See [windows/README.md](windows/README.md) for MSVC + .NET 8 + Windows App SDK build instructions and remaining UI parity items.

## Documentation

- [Architecture Overview](docs/architecture.md)
- [Remote Session Daemon (`relaypointd`)](docs/remote-daemon.md)
- [Windows Setup & Parity Status](windows/README.md)
- [Project Milestones & Roadmap](docs/milestones.md)
