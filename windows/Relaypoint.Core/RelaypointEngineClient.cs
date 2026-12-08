using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using Relaypoint.Core.Interop;
using Relaypoint.Core.Models;

namespace Relaypoint.Core;

/// <summary>
/// Thread-safe .NET 8 wrapper around the shared Rust RelaypointEngine C ABI.
/// </summary>
public sealed unsafe class RelaypointEngineClient : IDisposable
{
    private nint _handle;
    private readonly GCHandle _selfPin;
    private readonly NativeMethods.RpWakeCallback _wakeDelegate;
    private readonly Action _onWake;
    private bool _disposed;

    public RelaypointEngineClient(EngineConfig config, Action onWake)
    {
        _onWake = onWake;
        _selfPin = GCHandle.Alloc(this);
        _wakeDelegate = OnNativeWake;
        nint cbPtr = Marshal.GetFunctionPointerForDelegate(_wakeDelegate);

        string cfgJson = JsonSerializer.Serialize(config);
        _handle = NativeMethods.rp_engine_create(cfgJson, cbPtr, GCHandle.ToIntPtr(_selfPin));
        if (_handle == nint.Zero)
        {
            _selfPin.Free();
            throw new InvalidOperationException("Failed to initialize native relaypoint_ffi engine.");
        }
    }

    private static void OnNativeWake(nint userData)
    {
        if (userData == nint.Zero) return;
        var handle = GCHandle.FromIntPtr(userData);
        if (handle.Target is RelaypointEngineClient client && !client._disposed)
        {
            client._onWake();
        }
    }

    public static string CoreVersion() =>
        ReadAndFree(NativeMethods.rp_version()) ?? "0.1.0";

    public DispatchResult Dispatch(object commandPayload)
    {
        ThrowIfDisposed();
        string json = JsonSerializer.Serialize(commandPayload);
        string? res = ReadAndFree(NativeMethods.rp_engine_dispatch(_handle, json));
        return res is null
            ? new DispatchResult(false, "Null FFI response", null)
            : JsonSerializer.Deserialize<DispatchResult>(res) ?? new DispatchResult(false, "Decode error", null);
    }

    public List<JsonObject> DrainEvents(uint maxEvents = 512)
    {
        ThrowIfDisposed();
        string? json = ReadAndFree(NativeMethods.rp_engine_drain_events(_handle, maxEvents));
        return string.IsNullOrEmpty(json)
            ? new List<JsonObject>()
            : JsonSerializer.Deserialize<List<JsonObject>>(json) ?? new List<JsonObject>();
    }

    public EngineSnapshot GetSnapshot()
    {
        ThrowIfDisposed();
        string? json = ReadAndFree(NativeMethods.rp_engine_snapshot(_handle));
        return string.IsNullOrEmpty(json)
            ? new EngineSnapshot(new List<ServerSnapshot>(), "0.0.0")
            : JsonSerializer.Deserialize<EngineSnapshot>(json) ?? new EngineSnapshot(new List<ServerSnapshot>(), "0.0.0");
    }

    public ServerInspectorSnapshot? GetServerInspector(string serverId)
    {
        ThrowIfDisposed();
        string? json = ReadAndFree(NativeMethods.rp_engine_server_inspector(_handle, serverId));
        if (string.IsNullOrEmpty(json) || json == "null") return null;
        return JsonSerializer.Deserialize<ServerInspectorSnapshot>(json);
    }

    public List<RawIrcEntry> GetRawLog(string serverId, uint limit = 1000)
    {
        ThrowIfDisposed();
        string? json = ReadAndFree(NativeMethods.rp_engine_raw_log(_handle, serverId, limit));
        return string.IsNullOrEmpty(json)
            ? new List<RawIrcEntry>()
            : JsonSerializer.Deserialize<List<RawIrcEntry>>(json) ?? new List<RawIrcEntry>();
    }

    public List<HistorySearchHit> SearchHistory(HistoryQuery query)
    {
        ThrowIfDisposed();
        string payload = JsonSerializer.Serialize(query);
        string? json = ReadAndFree(NativeMethods.rp_engine_search_history(_handle, payload));
        return string.IsNullOrEmpty(json)
            ? new List<HistorySearchHit>()
            : JsonSerializer.Deserialize<List<HistorySearchHit>>(json) ?? new List<HistorySearchHit>();
    }

    public BufferHistoryPage LoadBufferHistory(BufferHistoryQuery query)
    {
        ThrowIfDisposed();
        string payload = JsonSerializer.Serialize(query);
        string? json = ReadAndFree(NativeMethods.rp_engine_load_buffer_history(_handle, payload));
        return string.IsNullOrEmpty(json)
            ? new BufferHistoryPage(query.ServerId, query.BufferName, new List<ChatMessage>(), false)
            : JsonSerializer.Deserialize<BufferHistoryPage>(json)
                ?? new BufferHistoryPage(query.ServerId, query.BufferName, new List<ChatMessage>(), false);
    }

    public RemoteStatusSnapshot? GetRemoteStatus()
    {
        ThrowIfDisposed();
        string? json = ReadAndFree(NativeMethods.rp_engine_remote_status(_handle));
        if (string.IsNullOrEmpty(json) || json == "null") return null;
        return JsonSerializer.Deserialize<RemoteStatusSnapshot>(json);
    }

    public static RemoteTestResult TestRemoteConnection(RemoteConfig config)
    {
        string payload = JsonSerializer.Serialize(config);
        string? json = ReadAndFree(NativeMethods.rp_test_remote_connection(payload));
        return string.IsNullOrEmpty(json)
            ? new RemoteTestResult(false, "Null FFI response", null, null, null, null, null)
            : JsonSerializer.Deserialize<RemoteTestResult>(json)
                ?? new RemoteTestResult(false, "Decode error", null, null, null, null, null);
    }

    private static string? ReadAndFree(byte* ptr)
    {
        if (ptr == null) return null;
        try
        {
            return Marshal.PtrToStringUTF8((nint)ptr);
        }
        finally
        {
            NativeMethods.rp_string_free(ptr);
        }
    }

    private void ThrowIfDisposed()
    {
        if (_disposed || _handle == nint.Zero)
        {
            throw new ObjectDisposedException(nameof(RelaypointEngineClient));
        }
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        if (_handle != nint.Zero)
        {
            NativeMethods.rp_engine_destroy(_handle);
            _handle = nint.Zero;
        }
        if (_selfPin.IsAllocated)
        {
            _selfPin.Free();
        }
    }
}
