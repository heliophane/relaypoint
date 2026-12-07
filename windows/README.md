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
   cargo build -p relaypoint-ffi --release
   ```
   This outputs `target\release\relaypoint_ffi.dll`.

2. **Build & Run the WinUI 3 client**:
   ```powershell
   dotnet build windows\Relaypoint.sln -c Release -p:Platform=x64
   dotnet run --project windows\Relaypoint.App\Relaypoint.App.csproj -c Release -p:Platform=x64
   ```
   Or open `windows\Relaypoint.sln` in Visual Studio 2022, select `x64` (or `ARM64`), and press `F5`.
   `Relaypoint.App.csproj` automatically copies `..\..\target\release\relaypoint_ffi.dll` into the app output directory when present.

## Architecture Parity with macOS

- `Relaypoint.Core/Interop/NativeMethods.cs` mirrors `core/relaypoint-ffi/include/relaypoint.h` using source-generated `[LibraryImport("relaypoint_ffi")]`.
- `Relaypoint.Core/Models/ProtocolModels.cs` matches the exact camelCase JSON DTOs serialized by `core/relaypoint-core`.
- `Relaypoint.Core/RelaypointEngineClient.cs` marshals the `RpWakeCallback` via a pinned `GCHandle`, dispatching batches onto WinUI's `DispatcherQueue`.
