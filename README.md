# Relaypoint

Relaypoint is a native macOS IRC and IRCv3 client for chatting across multiple networks. Run it locally for a single Mac, or use the optional `relaypointd` daemon to stay connected while your Mac sleeps and catch up from another device.

The macOS app uses SwiftUI and AppKit. A shared Rust engine handles IRC, TLS, authentication, and searchable SQLite history. The [Windows client](windows/README.md) is a WinUI 3 scaffold with Rust bindings. It still needs a Windows build and feature testing.

## Try it on macOS

You'll need macOS 14 or later, Swift 6 with Apple's Command Line Tools or Xcode, and a current stable Rust toolchain with Cargo. From the repository root, run

```sh
./scripts/run-macos.sh
```

The script builds the Rust library and Swift app, then launches Relaypoint. On a fresh local profile, **Relaypoint Loopback Lab** connects automatically and joins **#relaypoint**. The lab runs inside the app, so you can try IRC without an account or a public network.

1. Select **#relaypoint** and send a message or try `/me waves`.
2. Press **⌥⌘I** to open Protocol DevTools. In the Loopback Test Lab, choose **Emit IRCv3 Feature Showcase** to see how replies, reactions, and redactions appear in the transcript.
3. Choose **Burst 100**, then press **⌘F** and search for `Burst` to find the generated messages in history.

### Connect to an IRC network

Select **Libera.Chat** in the sidebar and click **Edit / Auth…**. Choose a nickname, review the channels to join, and configure authentication if you have an account. A blank SASL username uses your nickname. Click **Save & Connect**.

For another network or a bouncer, press **⌘N**, choose a preset or enter the server details, then click **Add & Connect**. Use `/join #channel` to enter a channel and `/help` to see available commands.

## Using the workspace

| Shortcut | Action |
| --- | --- |
| ⌘K | Switch networks or conversations |
| ⇧⌘[ / ⇧⌘] | Move to the previous or next tab |
| ⇧⌘W | Close the active channel or direct message |
| ⌘F | Search saved history |
| ⌥⌘S / ⌥⌘U | Toggle the sidebar or user list |
| ⌥⌘I | Open or close Protocol DevTools |
| ⌘, | Open Preferences |

- **Conversations.** Tabs show unread activity and mentions. Use the View menu to move the tab bar or toggle the topic and channel modes. Preferences lets you adjust colors, fonts, timestamps, and highlight keywords.
- **Transcript.** Select text across messages, open links, or right-click a message to reply, react, or redact where the network supports it. **Load older messages** reads saved history from the active session's database.
- **Connections.** Relaypoint supports TLS, certificate pinning, SASL, and NickServ fallback. The inspector shows authentication status, negotiated capabilities, and latency. The raw console lets you inspect IRC lines and message tags.

## Keep a session running with relaypointd

In **Local** mode, the Mac owns the IRC connections and saves history in `~/Library/Application Support/Relaypoint/relaypoint.db`. Closing the app ends those connections. Live server passwords are stored in macOS Keychain.

In **Remote** mode, the daemon owns the connections and database. Multiple clients can share the session. On reconnect, the client receives missed events or a fresh snapshot if the gap is too large.

1. Follow the [daemon guide](docs/remote-daemon.md) to deploy on Debian with Docker Compose or systemd and configure Tailscale.
2. On the Mac, open **Preferences → Remote Daemon**, select **Remote Server**, and enter the WebSocket URL ending in `/v1/ws` and the daemon token.
3. Choose **Test Connection**, then **Apply & Switch to Remote**.

Switching modes leaves your local database in place. To bring existing history to the daemon, follow the [database migration steps](docs/remote-daemon.md#migrating-your-existing-desktop-history-relaypointdb). Server passwords live outside the database and need to be entered again on the remote session.

## Build and test

Run the Rust workspace checks from the repository root.

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

On macOS, the headless smoke test builds the app and exercises the loopback connection, IRCv3 negotiation, a 250-message burst, and history search using an in-memory database. This build also provides the Rust library for the Swift tests.

```sh
./scripts/run-macos.sh --smoke-test
swift test --package-path macos
```

To create and launch a release app bundle, run

```sh
./scripts/bundle-macos-app.sh --release
open dist/Relaypoint.app
```

## Project guides

- [Architecture](docs/architecture.md) covers the Rust crates, native interfaces, storage, and remote protocol.
- [Windows setup](windows/README.md) lists build prerequisites and remaining UI work.
- [Milestones and roadmap](docs/milestones.md) tracks planned features.
- [AGENTS.md](AGENTS.md) maps changes to source files and verification steps.

Relaypoint is available under the [MIT License](LICENSE).
