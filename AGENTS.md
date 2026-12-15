# Working on Relaypoint

These instructions apply across the repository. Run commands from the repository root. Read [README.md](README.md) for the user workflow and [docs/architecture.md](docs/architecture.md) for the event and storage design. Check current source and tests before treating a roadmap item as implemented or missing.

## Find the code

| Area | Start here |
| --- | --- |
| IRC parsing, capabilities, SASL, slash commands | `core/relaypoint-irc/src/` |
| Engine commands, events, snapshots and connection lifecycle | `core/relaypoint-core/src/models.rs`, `engine.rs`, `connection.rs` |
| SQLite schema, history, search and credential stores | `core/relaypoint-storage/src/lib.rs` and `secrets.rs` |
| WebSocket frames, client state and daemon sessions | `core/relaypoint-remote/src/protocol.rs`, `client.rs`, `server.rs` |
| relaypointd CLI, configuration and packaging | `core/relaypoint-daemon/src/`, `deploy/debian/`, `Dockerfile`, `docker-compose.yml` |
| C ABI and local/remote backend selection | `core/relaypoint-ffi/src/lib.rs` and `core/relaypoint-ffi/include/relaypoint.h` |
| macOS bindings, state and UI | `macos/Sources/RelaypointCore/` and `macos/Sources/RelaypointApp/` |
| Windows bindings and WinUI scaffold | `windows/Relaypoint.Core/` and `windows/Relaypoint.App/` |

## Change shared interfaces together

- Keep protocol and persistence behavior in Rust. For a command, event or snapshot change, check the Rust Serde representation, Swift `Models.swift` and `RelaypointClient.swift`, and C# `Models/ProtocolModels.cs` and `RelaypointEngineClient.cs`. Preserve existing JSON names and defaults for older saved data.
- Trace state changes through both initial snapshots and incremental events. For example, closing a conversation emits `BufferRemoved` in the engine. Both the remote client's cached snapshot and the macOS `RelaypointStore.swift` reducer must remove it. Windows currently reloads snapshots.
- For ABI changes, update the Rust exports and canonical C header. Run `./scripts/build-macos.sh` to sync the tracked copy in `macos/Sources/CRelaypoint/include/`. Mirror signatures in `windows/Relaypoint.Core/Interop/NativeMethods.cs`. Keep panics inside Rust and free returned strings exactly once with `rp_string_free`.
- Wake callbacks can arrive on worker threads. Schedule event draining on the main actor or Windows dispatcher. Preserve batched drains and the session generation check when replacing a client.

## Preserve runtime behavior

- Guard connection work by generation so a stale connection cannot update a reconnected server. Test disconnect during connection, clearing joined state, and closing channels or DMs while offline.
- Keep raw lines and desktop notifications out of reconnect replay. Preserve opt-in raw log streaming and test both resume and fresh snapshot paths when changing remote sync.
- Keep SQLite writes off socket tasks and flush pending writes at shutdown. Preserve monotonic read markers and the timestamp plus message ID pagination cursor. Test page boundaries with equal timestamps.
- Keep passwords and daemon tokens out of SQLite chat history, snapshots, logs and fixtures. Use the existing credential stores and redaction paths. Use Loopback Lab, temporary databases and the in-memory vault for tests. Keep user profiles and live IRC networks out of automated tests.

## Verify the change

Choose checks for the affected surfaces. Add regression coverage in the relevant crate's `tests/` directory or `macos/Tests/RelaypointCoreTests/`. Report what ran and any platform checks left unverified.

**Rust.** Start with a focused test such as `cargo test --locked -p relaypoint-core --test engine_tests`. For shared changes, run the same workspace checks as [Linux CI](.github/workflows/relaypointd-ghcr.yml).

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Keep `Cargo.lock` tracked. Review lockfile changes when updating dependencies.

**macOS and FFI.** Build the Rust static library before Swift tests. The smoke test runs the app against an in-memory Loopback Lab session.

```sh
./scripts/build-macos.sh
swift test --package-path macos
./scripts/run-macos.sh --smoke-test
```

For visual changes, launch `./scripts/run-macos.sh` and exercise the affected controls. The smoke test covers engine and store behavior without rendering the UI.

**Windows.** Follow [windows/README.md](windows/README.md) on a Windows host. Build the release FFI DLL before the matching WinUI target. Linux CI does not exercise either desktop UI.

**Daemon.** Run `cargo test --locked -p relaypoint-remote --test remote_tests` for client/server changes. For CLI or deployment changes, check [the daemon guide](docs/remote-daemon.md), the Debian example configuration, Compose and the service unit against the new behavior.

**Documentation.** Verify relative links, command names and UI labels. Run `git diff --check` and review `git status --short` for unintended generated files.
