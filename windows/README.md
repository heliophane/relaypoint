# Relaypoint for Windows (WinUI 3 / .NET 8)

The Windows native client lives under `windows/` and consumes the shared Rust core via `relaypoint_ffi.dll` and .NET 8 `[LibraryImport]` P/Invoke bindings.

## Prerequisites

1. **Windows 10 (1809+) or Windows 11**
2. **Rust toolchain** (`x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`)
3. **Visual Studio 2022** with:
   - *Desktop development with C++* (MSVC linker for Rust static/dynamic FFI builds)
   - *.NET Desktop Development* + *Windows App SDK C# Templates*
4. **.NET 8 SDK** (`dotnet --version` >= 8.0)

## Build Steps

1. **Build the shared Rust FFI DLL** from the repository root:
   ```powershell
   cargo build -p relaypoint-ffi --release --locked
   ```
   This outputs `target\release\relaypoint_ffi.dll`.

2. **Build & Run the WinUI 3 client**:
   ```powershell
   dotnet build windows\Relaypoint.sln -c Release -p:Platform=x64
   dotnet run --project windows\Relaypoint.App\Relaypoint.App.csproj -c Release -p:Platform=x64
   ```
   Or open `windows\Relaypoint.sln` in Visual Studio 2022, select `x64` (or `ARM64`), and press `F5`.
   `Relaypoint.App.csproj` automatically copies `..\..\target\release\relaypoint_ffi.dll` into the app output directory when present.

## Architecture & FFI Parity with macOS

- **Complete C ABI & Remote Bindings (`Relaypoint.Core/`):**
  - [`Relaypoint.Core/Interop/NativeMethods.cs`](Relaypoint.Core/Interop/NativeMethods.cs) mirrors all 14 functions in [`core/relaypoint-ffi/include/relaypoint.h`](../core/relaypoint-ffi/include/relaypoint.h) using source-generated `[LibraryImport("relaypoint_ffi")]`, including `rp_engine_load_buffer_history`, `rp_engine_remote_status`, and `rp_test_remote_connection`.
  - [`Relaypoint.Core/Models/ProtocolModels.cs`](Relaypoint.Core/Models/ProtocolModels.cs) matches the camelCase JSON DTOs serialized by `core/relaypoint-core`, including authentication/vault fields (`authMethod`, `hasSaslPassword`, `hasServerPassword`, `nickservService`, `authStatus`, `authenticatedAccount`, `secretBackend`, `preferencesJson`) and remote/pagination models (`RemoteConfig`, `BufferHistoryQuery`, `BufferHistoryPage`, `RemoteStatusSnapshot`, `RemoteTestResult`).
  - [`Relaypoint.Core/RelaypointEngineClient.cs`](Relaypoint.Core/RelaypointEngineClient.cs) marshals `RpWakeCallback` via a pinned `GCHandle`, dispatches batches onto WinUI's `DispatcherQueue`, and exposes `LoadBufferHistory`, `GetRemoteStatus`, and `TestRemoteConnection`.
- **Credential Storage:** `relaypoint_ffi.dll` stores server SASL/NickServ and `PASS` secrets in **Windows Credential Manager** (`WindowsCredentialStore` via `advapi32.dll` generic credentials prefixed `Relaypoint/`) rather than plaintext SQLite.
- **UI Scaffold (`Relaypoint.App/`):** [`MainWindow.xaml`](Relaypoint.App/MainWindow.xaml) uses `<MicaBackdrop Kind="BaseAlt" />` with a 3-column HexChat-inspired layout (Networks & Channels tree, Topic/Channel Modes + Two-Column Transcript + Input Bar, Channel Users + Quick Action Grid, and a 3-tab Protocol DevTools pane).

## Current Status & Next Steps

`windows/` has been maintained alongside the shared Rust core from a macOS development host and has **not yet been compiled or run on Windows**. After verifying the Visual Studio / `dotnet build` on Windows, remaining UI parity work lives in `Relaypoint.App`:

- Replace `ReloadSnapshot()` in [`MainViewModel.cs`](Relaypoint.App/ViewModels/MainViewModel.cs) with an incremental `EngineEvent` delta reducer matching [`RelaypointStore.swift`](../macos/Sources/RelaypointCore/RelaypointStore.swift).
- Wire up the userlist quick actions (`Op`, `DeOp`, `Whois`, `Dialog`, `Kick`), topic/mode toggles, Quick Switcher (`Ctrl+K`), FTS5 History Search (`Ctrl+F`), Server Config & Auth dialog, Remote Session Settings UI, and "Load older messages" scrollback pagination.

See [Architecture Overview](../docs/architecture.md), [Remote Session Daemon](../docs/remote-daemon.md), and [Project Milestones](../docs/milestones.md) for details.
