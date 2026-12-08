# Project Milestones & Roadmap

## Completed Milestones

### Core IRCv3 Engine, DevTools & macOS Vertical Slice (`edee1d7`)
- [x] Shared Rust workspace (`relaypoint-irc`, `relaypoint-storage`, `relaypoint-core`, `relaypoint-ffi`) with a panic-safe JSON C ABI (`core/relaypoint-ffi/include/relaypoint.h`).
- [x] IRC & IRCv3 parser/serializer, `CAP LS 302` (18 default capabilities), `cap-notify`, `batch`, `labeled-response`, `standard-replies`, `005 ISUPPORT`, and SASL (`PLAIN`, `EXTERNAL`, `SCRAM-SHA-256`).
- [x] `rustls` (`ring`) TLS transport with native OS trust roots + `webpki-roots` fallback, PEM client cert support, and SHA-256 certificate fingerprint inspection/pinning.
- [x] SQLite WAL + FTS5 history store, reactions (`+draft/react`), replies (`+reply`), redactions (`REDACT`), and off-socket batched writes.
- [x] Built-in Protocol DevTools (Raw IRC Console, Connection & State Inspector, and in-process `Relaypoint Loopback Lab`), HexChat / XChat Aqua 3-column Liquid Glass UI (with `.ultraThinMaterial` fallback on macOS 14–15, topic + `T N S I P M K L` mode strip, and top-anchored userlist + quick-action grid), and Windows WinUI 3 Mica scaffold.

### Auto-Authentication, Credential Vaults & Selectable Transcript (`1c665fa`)
- [x] Configurable authentication strategies (`none`, `sasl`, `saslOrNickServ`, `nickServ`), `SaslMechanism::Auto` (`SCRAM-SHA-256` falling back to `PLAIN` on `908` / pre-challenge `904`), nick fallback when SASL username is blank, registration `PASS`, and `NickServ IDENTIFY` fallback on `001`.
- [x] Platform credential vaults outside SQLite (`MacosKeychainStore` via `Security.framework`, `WindowsCredentialStore` via `advapi32.dll`, `MemorySecretStore` for tests/mock servers), startup scrubbing of legacy plaintext `sasl_password` rows, snapshot password redaction, and outgoing raw-log credential masking.
- [x] Persisted user preferences (`kv_preferences`) & highlight keywords, Quick Network Presets (`Libera.Chat`, `OFTC`, `Soju / ZNC Bouncer`, `Loopback Lab`), `Edit / Auth…` server sheet, and Auth Status / Account / Credential Vault inspector fields.
- [x] Replaced the SwiftUI transcript with a native AppKit TextKit 1 `NSTextView` (`IrcTranscriptView` in `ChatTimelineView.swift`) supporting multi-line text selection, `⌘C`/`⌘A`, inline find, clickable URLs, and native right-click reply/react/redact/copy actions.

### Optional Remote Session Daemon, Pagination & CI (`2cddfcb`, `58a197f`)
- [x] Shared WebSocket/TLS transport crate (`relaypoint-remote`) and headless session daemon (`relaypoint-daemon` / `relaypointd`) with PBKDF2-HMAC-SHA256 bearer auth, `GET /v1/health`, `GET /v1/ws`, and Linux `FileSecretStore` (`ChaCha20-Poly1305`).
- [x] Multi-client active buffer tracking, persisted monotonic `last_read_ts` unread/mention tracking, bounded delta replay ring (`EVENT_RING_CAP = 8,192`) suppressing duplicate notifications, opt-in raw log streaming, optional auto-`AWAY` on detach, and graceful SQLite shutdown flush.
- [x] Local & remote keyset-cursor scrollback pagination (**Load older messages** with scroll-offset preservation), `relaypointd import-db` local-to-daemon migration, runtime **Local ↔ Remote** switching + connection testing on macOS, and FFI/C# remote & pagination bindings for Windows.
- [x] Multi-stage `Dockerfile`, `docker-compose.yml`, Debian `systemd` unit & `build-debian.sh` / `cargo-deb` packaging, tracked `Cargo.lock`, and GitHub Actions workflow (`.github/workflows/relaypointd-ghcr.yml`) running `--locked` Linux `cargo test` + `clippy` and publishing multi-arch (`linux/amd64`, `linux/arm64`) `relaypointd` images to GHCR.

---

## Upcoming Milestones

### Milestone 1: Live IRCv3 History, Rich Formatting & Daily-Driver Polish
- [ ] Replace `strip_formatting()` in [`core/relaypoint-core/src/connection.rs`](../core/relaypoint-core/src/connection.rs) with structured mIRC color/bold/italic/underline spans and clickable `#channel` links in [`ChatTimelineView.swift`](../macos/Sources/RelaypointApp/Views/ChatTimelineView.swift).
- [ ] Send `CHATHISTORY LATEST` on channel join and `CHATHISTORY BEFORE` on scroll-to-top on supporting IRCv3 servers (Ergo, InspIRCd, UnrealIRCd, Soju) with SQLite deduplication.
- [ ] Render an inline **"New Messages" divider** above unread messages and support IRCv3 `MARKREAD` / `draft/read-marker` synchronization across clients.
- [ ] Render live `+typing` (`active`/`paused`/`done`) indicators cleanly above [`CommandInputBar.swift`](../macos/Sources/RelaypointApp/Views/CommandInputBar.swift) and emit throttled outgoing `+typing` `TAGMSG` updates.
- [ ] Add a `/list` channel browser, ignore list management, and per-channel highlight keyword overrides.

### Milestone 2: TLS UX, Moderation & Rich Media
- [ ] Add an interactive TLS TOFU / certificate-change inspection & fingerprint pinning sheet for IRC connections and passphrase support for encrypted client keys.
- [ ] Persist IRCv3 `STS` (Strict Transport Security) policies for automatic TLS upgrades.
- [ ] Add a channel mode & ban/exception/invite (`+b`, `+e`, `+I`) editor dialog.
- [ ] Add optional link metadata & inline image preview toggles with strict privacy/proxy controls, plus DCC / file upload hooks.

### Milestone 3: Windows WinUI 3 Feature Parity
- [ ] Upgrade [`windows/Relaypoint.App/ViewModels/MainViewModel.cs`](../windows/Relaypoint.App/ViewModels/MainViewModel.cs) from `ReloadSnapshot()` to an incremental `EngineEvent` delta reducer matching `RelaypointStore.swift`.
- [ ] Wire up userlist quick actions (`Op`, `DeOp`, `Whois`, `Dialog`, `Kick`), Quick Switcher (`Ctrl+K`), FTS5 History Search (`Ctrl+F`), Server Config & Auth dialog, Remote Session Settings UI (bindings already exist in `Relaypoint.Core`), and scrollback pagination UI.

### Milestone 4: Cross-Platform CI, Code Signing & Release Distribution
- [ ] Expand GitHub Actions beyond [`.github/workflows/relaypointd-ghcr.yml`](../.github/workflows/relaypointd-ghcr.yml) to build and verify the macOS Swift client (`swift test` / `--smoke-test`) and Windows `relaypoint_ffi.dll` + `dotnet build`.
- [ ] Automate universal `arm64` + `x86_64` macOS `.app` / `.dmg` notarization, Debian `.deb` release artifacts, and Windows MSIX packaging.
