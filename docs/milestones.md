# Next Implementation Milestones

## Milestone 1: Credential Vault & Persistence Polish
- Store SASL passwords and client certificate key passphrases in **macOS Keychain** (`Security.framework`) and **Windows Credential Manager** (`PasswordVault`), leaving only references in SQLite.
- Persist user UI preferences (appearance, compact typography, timestamp format, highlight keywords) in SQLite / `UserDefaults`.

## Milestone 2: Live IRCv3 History Pagination & Rich Typing
- Send `CHATHISTORY BEFORE` on scroll-to-top in channels on supporting IRCv3 servers (Ergo, InspIRCd, UnrealIRCd, Soju).
- Render live `+typing` (`active`/`paused`/`done`) indicators cleanly above the command input bar and emit throttled `+typing` TAGMSG updates.
- Add `STS` (Strict Transport Security) persistence for automatic TLS upgrades.

## Milestone 3: Media Previews, DCC / File Upload Hooks & Moderation
- Optional link metadata & inline image preview toggle with strict privacy/proxy controls.
- Channel mode / ban-exception (`+b`, `+e`, `+I`) editor dialog and server list editor improvements.
- Complete Windows WinUI 3 parity sheets (Quick Switcher `Ctrl+K`, FTS5 History Search `Ctrl+F`, Server Configuration dialog, and incremental delta reducer in `MainViewModel.cs`).

## Milestone 4: Packaging, Signing & CI
- GitHub Actions matrix running `cargo test --workspace`, `cargo clippy -- -D warnings`, macOS Swift build/smoke test, and Windows `dotnet build` / `relaypoint_ffi.dll` artifact bundling.
- Universal `arm64` + `x86_64` macOS `.app` / `.dmg` notarization pipeline and MSIX Windows packaging.
