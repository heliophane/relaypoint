import CRelaypoint
import Foundation

private final class WakeCallbackBox: @unchecked Sendable {
    let handler: @Sendable () -> Void

    init(handler: @escaping @Sendable () -> Void) {
        self.handler = handler
    }
}

private let cWakeBridge: RpWakeCallback = { userData in
    guard let userData else { return }
    let box = Unmanaged<WakeCallbackBox>.fromOpaque(userData).takeUnretainedValue()
    box.handler()
}

/// Safe Swift 6 FFI wrapper over `RelaypointEngine` C ABI.
public final class RelaypointClient: @unchecked Sendable {
    private var handle: OpaquePointer?
    private let callbackBox: Unmanaged<WakeCallbackBox>?
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()

    public init(config: EngineConfig, onWake: @escaping @Sendable () -> Void) throws {
        let box = WakeCallbackBox(handler: onWake)
        let retained = Unmanaged.passRetained(box)
        self.callbackBox = retained

        let cfgData = try encoder.encode(config)
        let cfgJson = String(data: cfgData, encoding: .utf8) ?? "{}"

        let ptr = cfgJson.withCString { cStr in
            rp_engine_create(cStr, cWakeBridge, retained.toOpaque())
        }
        guard let ptr else {
            retained.release()
            throw NSError(
                domain: "RelaypointClient",
                code: 1,
                userInfo: [NSLocalizedDescriptionKey: "Failed to initialize Rust RelaypointEngine"]
            )
        }
        self.handle = ptr
    }

    deinit {
        if let handle {
            rp_engine_destroy(handle)
            self.handle = nil
        }
        callbackBox?.release()
    }

    public static func coreVersion() -> String {
        guard let ptr = rp_version() else { return "0.1.0" }
        defer { rp_string_free(ptr) }
        return String(cString: ptr)
    }

    public static func parseIrcLine(_ rawLine: String) throws -> IrcMessageDTO {
        let json = rawLine.withCString { ptr -> String in
            guard let res = rp_parse_irc_line(ptr) else { return "{}" }
            defer { rp_string_free(res) }
            return String(cString: res)
        }
        let data = Data(json.utf8)
        return try JSONDecoder().decode(IrcMessageDTO.self, from: data)
    }

    @discardableResult
    public func dispatch(_ command: EngineCommand) -> DispatchResult {
        guard let handle else {
            return DispatchResult(ok: false, error: "Engine destroyed", serverId: nil)
        }
        do {
            let payload = try encoder.encode(command)
            let json = String(data: payload, encoding: .utf8) ?? "{}"
            let responseJson = json.withCString { ptr -> String in
                guard let res = rp_engine_dispatch(handle, ptr) else {
                    return "{\"ok\":false,\"error\":\"Null response\"}"
                }
                defer { rp_string_free(res) }
                return String(cString: res)
            }
            return try decoder.decode(DispatchResult.self, from: Data(responseJson.utf8))
        } catch {
            return DispatchResult(ok: false, error: error.localizedDescription, serverId: nil)
        }
    }

    public func drainEvents(maxEvents: UInt32 = 512) -> [EngineEvent] {
        guard let handle, let ptr = rp_engine_drain_events(handle, maxEvents) else {
            return []
        }
        defer { rp_string_free(ptr) }
        let raw = String(cString: ptr)
        return (try? decoder.decode([EngineEvent].self, from: Data(raw.utf8))) ?? []
    }

    public func snapshot() -> EngineSnapshot {
        guard let handle, let ptr = rp_engine_snapshot(handle) else {
            return EngineSnapshot(servers: [], version: "0.0.0")
        }
        defer { rp_string_free(ptr) }
        let raw = String(cString: ptr)
        return (try? decoder.decode(EngineSnapshot.self, from: Data(raw.utf8)))
            ?? EngineSnapshot(servers: [], version: "0.0.0")
    }

    public func serverInspector(serverId: String) -> ServerInspectorSnapshot? {
        guard let handle else { return nil }
        let raw = serverId.withCString { idPtr -> String? in
            guard let res = rp_engine_server_inspector(handle, idPtr) else { return nil }
            defer { rp_string_free(res) }
            return String(cString: res)
        }
        guard let raw, raw != "null" else { return nil }
        return try? decoder.decode(ServerInspectorSnapshot.self, from: Data(raw.utf8))
    }

    public func rawLog(serverId: String, limit: UInt32 = 1000) -> [RawIrcEntry] {
        guard let handle else { return [] }
        let raw = serverId.withCString { idPtr -> String in
            guard let res = rp_engine_raw_log(handle, idPtr, limit) else { return "[]" }
            defer { rp_string_free(res) }
            return String(cString: res)
        }
        return (try? decoder.decode([RawIrcEntry].self, from: Data(raw.utf8))) ?? []
    }

    public func searchHistory(_ query: HistoryQueryDTO) -> [HistorySearchHit] {
        guard let handle,
              let data = try? encoder.encode(query),
              let json = String(data: data, encoding: .utf8)
        else {
            return []
        }
        let raw = json.withCString { ptr -> String in
            guard let res = rp_engine_search_history(handle, ptr) else { return "[]" }
            defer { rp_string_free(res) }
            return String(cString: res)
        }
        return (try? decoder.decode([HistorySearchHit].self, from: Data(raw.utf8))) ?? []
    }

    public func loadBufferHistory(_ query: BufferHistoryQueryDTO) -> BufferHistoryPage {
        let fallback = BufferHistoryPage(
            serverId: query.serverId,
            bufferName: query.bufferName,
            messages: [],
            hasMore: false
        )
        guard let handle,
              let data = try? encoder.encode(query),
              let json = String(data: data, encoding: .utf8)
        else {
            return fallback
        }
        let raw = json.withCString { ptr -> String in
            guard let res = rp_engine_load_buffer_history(handle, ptr) else { return "" }
            defer { rp_string_free(res) }
            return String(cString: res)
        }
        guard !raw.isEmpty else { return fallback }
        return (try? decoder.decode(BufferHistoryPage.self, from: Data(raw.utf8))) ?? fallback
    }

    public func remoteStatus() -> RemoteStatusSnapshot? {
        guard let handle, let ptr = rp_engine_remote_status(handle) else { return nil }
        defer { rp_string_free(ptr) }
        let raw = String(cString: ptr)
        guard raw != "null" else { return nil }
        return try? decoder.decode(RemoteStatusSnapshot.self, from: Data(raw.utf8))
    }

    public static func testRemoteConnection(_ config: RemoteConfig) -> RemoteTestResult {
        let enc = JSONEncoder()
        let dec = JSONDecoder()
        guard let data = try? enc.encode(config),
              let json = String(data: data, encoding: .utf8)
        else {
            return RemoteTestResult(
                ok: false,
                error: "Failed encoding RemoteConfig",
                daemonVersion: nil,
                rttMs: nil,
                tlsVerified: nil,
                observedFingerprint: nil,
                serverCount: nil
            )
        }
        let raw = json.withCString { ptr -> String in
            guard let res = rp_test_remote_connection(ptr) else { return "" }
            defer { rp_string_free(res) }
            return String(cString: res)
        }
        guard let decoded = try? dec.decode(RemoteTestResult.self, from: Data(raw.utf8)) else {
            return RemoteTestResult(
                ok: false,
                error: "Failed decoding remote test response",
                daemonVersion: nil,
                rttMs: nil,
                tlsVerified: nil,
                observedFingerprint: nil,
                serverCount: nil
            )
        }
        return decoded
    }
}
