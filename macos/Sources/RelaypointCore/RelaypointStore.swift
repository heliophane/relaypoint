import Foundation
import Observation
import SwiftUI

public enum ThemePreference: String, CaseIterable, Identifiable, Codable, Sendable {
    case system
    case light
    case dark

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .system: return "System"
        case .light: return "Light"
        case .dark: return "Dark"
        }
    }

    public var colorScheme: ColorScheme? {
        switch self {
        case .system: return nil
        case .light: return .light
        case .dark: return .dark
        }
    }
}

public enum TimestampFormatStyle: String, CaseIterable, Identifiable, Codable, Sendable {
    case short24h
    case seconds24h
    case short12h

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .short24h: return "24-hour (HH:mm)"
        case .seconds24h: return "24-hour with seconds (HH:mm:ss)"
        case .short12h: return "12-hour (h:mm a)"
        }
    }
}

public enum DevToolsTab: String, CaseIterable, Identifiable, Sendable {
    case rawConsole
    case stateInspector
    case loopbackLab

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .rawConsole: return "Raw IRC Console"
        case .stateInspector: return "Connection & State"
        case .loopbackLab: return "Loopback Lab"
        }
    }
}

public enum TranscriptFontStyle: String, CaseIterable, Identifiable, Codable, Sendable {
    case monospace
    case system

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .monospace: return "Monospace (Classic HexChat / XChat)"
        case .system: return "System Proportional (SF Pro)"
        }
    }
}

public struct UserPreferences: Codable, Sendable, Equatable {
    public var theme: ThemePreference = .system
    public var compactTypography: Bool = false
    public var timestampStyle: TimestampFormatStyle = .seconds24h
    public var showJoinPartQuit: Bool = true
    public var enableNotifications: Bool = true
    public var fontStyle: TranscriptFontStyle = .monospace
    public var highlightKeywords: [String] = []

    public init(
        theme: ThemePreference = .system,
        compactTypography: Bool = false,
        timestampStyle: TimestampFormatStyle = .seconds24h,
        showJoinPartQuit: Bool = true,
        enableNotifications: Bool = true,
        fontStyle: TranscriptFontStyle = .monospace,
        highlightKeywords: [String] = []
    ) {
        self.theme = theme
        self.compactTypography = compactTypography
        self.timestampStyle = timestampStyle
        self.showJoinPartQuit = showJoinPartQuit
        self.enableNotifications = enableNotifications
        self.fontStyle = fontStyle
        self.highlightKeywords = highlightKeywords
    }

    private enum CodingKeys: String, CodingKey {
        case theme, compactTypography, timestampStyle, showJoinPartQuit
        case enableNotifications, fontStyle, highlightKeywords
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.theme = try c.decodeIfPresent(ThemePreference.self, forKey: .theme) ?? .system
        self.compactTypography = try c.decodeIfPresent(Bool.self, forKey: .compactTypography) ?? false
        self.timestampStyle = try c.decodeIfPresent(TimestampFormatStyle.self, forKey: .timestampStyle) ?? .seconds24h
        self.showJoinPartQuit = try c.decodeIfPresent(Bool.self, forKey: .showJoinPartQuit) ?? true
        self.enableNotifications = try c.decodeIfPresent(Bool.self, forKey: .enableNotifications) ?? true
        self.fontStyle = try c.decodeIfPresent(TranscriptFontStyle.self, forKey: .fontStyle) ?? .monospace
        self.highlightKeywords = try c.decodeIfPresent([String].self, forKey: .highlightKeywords) ?? []
    }
}

/// Main-actor reactive store bridging `RelaypointClient` events into SwiftUI / AppKit views.
@MainActor
@Observable
public final class RelaypointStore {
    public private(set) var servers: [ServerSnapshot] = []
    public var selectedServerId: String?
    public var selectedBufferName: String?

    public private(set) var rawLogsByServer: [String: [RawIrcEntry]] = [:]
    public private(set) var inspectorsByServer: [String: ServerInspectorSnapshot] = [:]

    public var isDevToolsVisible: Bool = false
    public var isMemberListVisible: Bool = true
    public var devToolsTab: DevToolsTab = .rawConsole
    public var isRawLogPaused: Bool = false
    public var devToolsHeight: CGFloat = 270

    public var replyTargetMessage: ChatMessage?
    public var commandHistory: [String] = []
    public var lastBannerError: String?
    public var lastBurstTelemetry: String?
    public var coreVersion: String

    public var preferences: UserPreferences = UserPreferences()

    private let client: RelaypointClient
    private var drainScheduled = false
    private let maxMessagesPerBuffer = 2000
    private let maxRawLogPerServer = 4000
    private var burstStartDate: Date?

    public init(dbPath: String? = nil, defaultNick: String? = nil, disableOsVault: Bool = false) throws {
        let resolvedDbPath = dbPath ?? Self.defaultDatabasePath()
        let resolvedNick = defaultNick ?? NSUserName()
        self.coreVersion = RelaypointClient.coreVersion()

        let box = StoreWakeHolder()

        let cfg = EngineConfig(
            dbPath: resolvedDbPath,
            defaultNick: resolvedNick,
            disableOsVault: disableOsVault
        )
        self.client = try RelaypointClient(config: cfg) {
            DispatchQueue.main.async {
                box.store?.scheduleDrain()
            }
        }
        box.store = self

        let initial = client.snapshot()
        self.servers = initial.servers
        if let prefsJson = initial.preferencesJson,
           let prefsData = prefsJson.data(using: .utf8),
           let decodedPrefs = try? JSONDecoder().decode(UserPreferences.self, from: prefsData)
        {
            self.preferences = decodedPrefs
        }
        for srv in initial.servers {
            self.inspectorsByServer[srv.config.id] = srv.inspector
            self.rawLogsByServer[srv.config.id] = client.rawLog(serverId: srv.config.id, limit: 500)
        }
        let preferredServer = initial.servers.first(where: { $0.phase == .connected })
            ?? initial.servers.first(where: { $0.config.autoConnect })
            ?? initial.servers.first
        if let first = preferredServer {
            self.selectedServerId = first.config.id
            let preferredBuf = first.buffers.first(where: { $0.kind == .channel })?.name
                ?? first.buffers.first?.name
                ?? "*status"
            self.selectedBufferName = preferredBuf
            _ = client.dispatch(.markBufferRead(serverId: first.config.id, bufferName: preferredBuf))
        }

        // Drain any events produced synchronously during auto-connect startup
        self.drainPendingEvents()
    }

    public static func defaultDatabasePath() -> String {
        let fm = FileManager.default
        let appSupport = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? fm.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support")
        let dir = appSupport.appendingPathComponent("Relaypoint", isDirectory: true)
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent("relaypoint.db").path
    }

    public var selectedServer: ServerSnapshot? {
        guard let selectedServerId else { return servers.first }
        return servers.first { $0.config.id == selectedServerId } ?? servers.first
    }

    public var selectedBuffer: BufferSnapshot? {
        guard let srv = selectedServer else { return nil }
        if let selectedBufferName,
           let match = srv.buffers.first(where: { $0.name.caseInsensitiveCompare(selectedBufferName) == .orderedSame })
        {
            return match
        }
        return srv.buffers.first
    }

    public var selectedInspector: ServerInspectorSnapshot? {
        guard let srv = selectedServer else { return nil }
        return inspectorsByServer[srv.config.id] ?? srv.inspector
    }

    public var selectedRawLogs: [RawIrcEntry] {
        guard let srv = selectedServer else { return [] }
        return rawLogsByServer[srv.config.id] ?? []
    }

    public var totalUnreadCount: UInt32 {
        servers.reduce(0) { sum, srv in
            sum + srv.buffers.reduce(0) { $0 + $1.unreadCount }
        }
    }

    public var totalMentionCount: UInt32 {
        servers.reduce(0) { sum, srv in
            sum + srv.buffers.reduce(0) { $0 + $1.mentionCount }
        }
    }

    public func selectBuffer(serverId: String, bufferName: String) {
        selectedServerId = serverId
        selectedBufferName = bufferName
        replyTargetMessage = nil
        _ = client.dispatch(.markBufferRead(serverId: serverId, bufferName: bufferName))
        if let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
           let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
        {
            servers[sIdx].buffers[bIdx].unreadCount = 0
            servers[sIdx].buffers[bIdx].mentionCount = 0
        }
    }

    public func sendUserInput(_ rawInput: String) {
        let trimmed = rawInput.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let srv = selectedServer else { return }
        let bufName = selectedBuffer?.name ?? "*status"

        if commandHistory.last != trimmed {
            commandHistory.append(trimmed)
            if commandHistory.count > 200 {
                commandHistory.removeFirst()
            }
        }

        if let reply = replyTargetMessage, let msgid = reply.msgid, !trimmed.hasPrefix("/") {
            replyTargetMessage = nil
            let res = client.dispatch(.sendReply(
                serverId: srv.config.id,
                bufferName: bufName,
                replyToMsgid: msgid,
                text: trimmed
            ))
            if !res.ok { lastBannerError = res.error }
            return
        }

        let res = client.dispatch(.sendUserInput(
            serverId: srv.config.id,
            bufferName: bufName,
            input: trimmed
        ))
        if !res.ok {
            lastBannerError = res.error
        }
    }

    public func sendRawLine(_ rawLine: String) {
        guard let srv = selectedServer, !rawLine.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        let res = client.dispatch(.sendRawLine(serverId: srv.config.id, rawLine: rawLine))
        if !res.ok { lastBannerError = res.error }
    }

    public func sendReaction(to message: ChatMessage, emoji: String) {
        guard let msgid = message.msgid else { return }
        _ = client.dispatch(.sendReaction(
            serverId: message.serverId,
            bufferName: message.bufferName,
            targetMsgid: msgid,
            emoji: emoji
        ))
    }

    public func redactMessage(_ message: ChatMessage, reason: String? = "Redacted by user") {
        guard let msgid = message.msgid else { return }
        _ = client.dispatch(.sendRedact(
            serverId: message.serverId,
            bufferName: message.bufferName,
            targetMsgid: msgid,
            reason: reason
        ))
    }

    public func addOrUpdateServer(_ config: ServerConfig, isNew: Bool, connectNow: Bool = false) {
        let cmd: EngineCommand = isNew ? .addServer(config: config) : .updateServer(config: config)
        let res = client.dispatch(cmd)
        if !res.ok {
            lastBannerError = res.error
            return
        }
        let targetId = res.serverId ?? config.id
        if isNew {
            selectedServerId = targetId
            selectedBufferName = "*status"
        }
        if connectNow {
            connectServer(targetId)
        }
    }

    public func savePreferences() {
        guard let data = try? JSONEncoder().encode(preferences),
              let json = String(data: data, encoding: .utf8)
        else { return }
        let res = client.dispatch(.savePreferences(preferencesJson: json))
        if !res.ok {
            lastBannerError = res.error
        }
    }

    public func setHighlightKeywords(_ keywords: [String]) {
        preferences.highlightKeywords = keywords
        let res = client.dispatch(.setHighlightKeywords(keywords: keywords))
        if !res.ok {
            lastBannerError = res.error
        }
    }

    public func removeServer(_ serverId: String) {
        _ = client.dispatch(.removeServer(serverId: serverId))
    }

    public func connectServer(_ serverId: String) {
        _ = client.dispatch(.connectServer(serverId: serverId))
    }

    public func disconnectServer(_ serverId: String) {
        _ = client.dispatch(.disconnectServer(serverId: serverId, reason: "User disconnect"))
    }

    public func joinChannel(serverId: String, channel: String, key: String? = nil) {
        _ = client.dispatch(.joinChannel(serverId: serverId, channel: channel, key: key))
    }

    public func toggleChannelMode(_ mode: Character) {
        guard let srv = selectedServer,
              let buf = selectedBuffer,
              buf.kind == .channel
        else { return }
        let isSet = buf.channelModes.contains(mode)
        let prefix = isSet ? "-" : "+"
        _ = client.dispatch(.sendUserInput(
            serverId: srv.config.id,
            bufferName: buf.name,
            input: "/mode \(buf.name) \(prefix)\(mode)"
        ))
    }

    public func setTopic(_ newTopic: String) {
        guard let srv = selectedServer,
              let buf = selectedBuffer,
              buf.kind == .channel
        else { return }
        _ = client.dispatch(.sendUserInput(
            serverId: srv.config.id,
            bufferName: buf.name,
            input: "/topic \(buf.name) \(newTopic)"
        ))
    }

    public func partBuffer(serverId: String, bufferName: String) {
        _ = client.dispatch(.partBuffer(serverId: serverId, bufferName: bufferName, reason: nil))
    }

    public func openDirectMessage(serverId: String, nick: String) {
        _ = client.dispatch(.openDirectMessage(serverId: serverId, nick: nick))
        selectBuffer(serverId: serverId, bufferName: nick)
    }

    public func clearRawLog(serverId: String) {
        rawLogsByServer[serverId] = []
        _ = client.dispatch(.clearRawLog(serverId: serverId))
    }

    public func refreshInspector(serverId: String) {
        if let insp = client.serverInspector(serverId: serverId) {
            inspectorsByServer[serverId] = insp
        }
    }

    public func triggerMockBurst(count: UInt32) {
        guard let srv = selectedServer else { return }
        let buf = selectedBuffer?.kind == .channel ? (selectedBuffer?.name ?? "#relaypoint") : "#relaypoint"
        burstStartDate = Date()
        let res = client.dispatch(.triggerMockAction(
            serverId: srv.config.id,
            action: .burstMessages(buffer: buf, count: count)
        ))
        if !res.ok { lastBannerError = res.error }
    }

    public func triggerIrcv3Showcase() {
        guard let srv = selectedServer else { return }
        let buf = selectedBuffer?.kind == .channel ? (selectedBuffer?.name ?? "#relaypoint") : "#relaypoint"
        let res = client.dispatch(.triggerMockAction(
            serverId: srv.config.id,
            action: .emitIrcv3Showcase(buffer: buf)
        ))
        if !res.ok { lastBannerError = res.error }
    }

    public func triggerMockMention() {
        guard let srv = selectedServer else { return }
        let buf = selectedBuffer?.kind == .channel ? (selectedBuffer?.name ?? "#relaypoint") : "#relaypoint"
        _ = client.dispatch(.triggerMockAction(serverId: srv.config.id, action: .emitMention(buffer: buf)))
    }

    public func triggerMockDM() {
        guard let srv = selectedServer else { return }
        _ = client.dispatch(.triggerMockAction(
            serverId: srv.config.id,
            action: .emitDirectMessage(fromNick: "alice", text: "Ping! Testing native DM + unread + desktop notification.")
        ))
    }

    public func triggerMockDisconnect() {
        guard let srv = selectedServer else { return }
        _ = client.dispatch(.triggerMockAction(serverId: srv.config.id, action: .simulateDisconnect))
    }

    public func injectRawServerLine(_ line: String) {
        guard let srv = selectedServer else { return }
        _ = client.dispatch(.triggerMockAction(serverId: srv.config.id, action: .injectRawServerLine(rawLine: line)))
    }

    public func searchHistory(_ query: HistoryQueryDTO) -> [HistorySearchHit] {
        client.searchHistory(query)
    }

    private func scheduleDrain() {
        guard !drainScheduled else { return }
        drainScheduled = true
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.drainScheduled = false
            self.drainPendingEvents()
        }
    }

    public func drainPendingEvents() {
        let batch = client.drainEvents(maxEvents: 512)
        guard !batch.isEmpty else { return }

        var burstMessagesSeen = 0
        for event in batch {
            applyEvent(event, burstCounter: &burstMessagesSeen)
        }

        if burstMessagesSeen > 0, let started = burstStartDate {
            let elapsedMs = Int(Date().timeIntervalSince(started) * 1000)
            lastBurstTelemetry = "Drained \(burstMessagesSeen) burst frames in \(elapsedMs) ms"
            if burstMessagesSeen >= 50 {
                burstStartDate = nil
            }
        }

        // If a full batch was drained during a burst, schedule another tick without blocking UI
        if batch.count == 512 {
            scheduleDrain()
        }
    }

    private func applyEvent(_ event: EngineEvent, burstCounter: inout Int) {
        switch event {
        case .serverPhaseChanged(let serverId, let phase, let currentNick, let isAway, _):
            if let idx = servers.firstIndex(where: { $0.config.id == serverId }) {
                servers[idx].phase = phase
                servers[idx].currentNick = currentNick
                servers[idx].isAway = isAway
            }
            refreshInspector(serverId: serverId)

        case .bufferUpdated(let serverId, let buffer):
            guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }) else { return }
            if let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(buffer.name) == .orderedSame }) {
                servers[sIdx].buffers[bIdx] = buffer
            } else {
                servers[sIdx].buffers.append(buffer)
                sortBuffers(at: sIdx)
            }
            // Auto-switch from *status to first joined auto-join channel on initial connect
            if selectedServerId == serverId,
               selectedBufferName == "*status",
               buffer.kind == .channel,
               buffer.joined
            {
                selectBuffer(serverId: serverId, bufferName: buffer.name)
            }

        case .messageReceived(let serverId, let bufferName, let message):
            if message.content.contains("[Burst #") {
                burstCounter += 1
            }
            guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }) else { return }
            if let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame }) {
                servers[sIdx].buffers[bIdx].messages.append(message)
                if servers[sIdx].buffers[bIdx].messages.count > maxMessagesPerBuffer {
                    servers[sIdx].buffers[bIdx].messages.removeFirst(
                        servers[sIdx].buffers[bIdx].messages.count - maxMessagesPerBuffer
                    )
                }
            } else {
                let kind: BufferKind = bufferName == "*status"
                    ? .serverConsole
                    : (bufferName.hasPrefix("#") || bufferName.hasPrefix("&") ? .channel : .directMessage)
                let newBuf = BufferSnapshot(
                    serverId: serverId,
                    name: bufferName,
                    kind: kind,
                    topic: nil,
                    topicSetBy: nil,
                    unreadCount: 0,
                    mentionCount: 0,
                    members: [],
                    messages: [message],
                    joined: true
                )
                servers[sIdx].buffers.append(newBuf)
                sortBuffers(at: sIdx)
            }

        case .messageRedacted(let serverId, let bufferName, let msgid, let reason):
            guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
                  let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
            else { return }
            for mIdx in servers[sIdx].buffers[bIdx].messages.indices {
                if servers[sIdx].buffers[bIdx].messages[mIdx].msgid == msgid {
                    servers[sIdx].buffers[bIdx].messages[mIdx].redacted = true
                    servers[sIdx].buffers[bIdx].messages[mIdx].redactedReason = reason
                    servers[sIdx].buffers[bIdx].messages[mIdx].content = "[message redacted]"
                }
            }

        case .reactionAdded(let serverId, let bufferName, let targetMsgid, let senderNick, let emoji):
            guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
                  let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
            else { return }
            for mIdx in servers[sIdx].buffers[bIdx].messages.indices {
                if servers[sIdx].buffers[bIdx].messages[mIdx].msgid == targetMsgid {
                    if let rIdx = servers[sIdx].buffers[bIdx].messages[mIdx].reactions.firstIndex(where: { $0.emoji == emoji }) {
                        if !servers[sIdx].buffers[bIdx].messages[mIdx].reactions[rIdx].nicks.contains(where: { $0.caseInsensitiveCompare(senderNick) == .orderedSame }) {
                            servers[sIdx].buffers[bIdx].messages[mIdx].reactions[rIdx].nicks.append(senderNick)
                        }
                    } else {
                        servers[sIdx].buffers[bIdx].messages[mIdx].reactions.append(
                            ReactionSummary(emoji: emoji, nicks: [senderNick])
                        )
                    }
                }
            }

        case .membersUpdated(let serverId, let bufferName, let members):
            guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
                  let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
            else { return }
            servers[sIdx].buffers[bIdx].members = members

        case .unreadUpdated(let serverId, let bufferName, let unreadCount, let mentionCount):
            guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
                  let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
            else { return }
            let isSelected = selectedServerId == serverId
                && selectedBufferName?.caseInsensitiveCompare(bufferName) == .orderedSame
            if !isSelected {
                servers[sIdx].buffers[bIdx].unreadCount = unreadCount
                servers[sIdx].buffers[bIdx].mentionCount = mentionCount
            }

        case .rawLine(let entry):
            guard !isRawLogPaused else { return }
            var list = rawLogsByServer[entry.serverId] ?? []
            list.append(entry)
            if list.count > maxRawLogPerServer {
                list.removeFirst(list.count - maxRawLogPerServer)
            }
            rawLogsByServer[entry.serverId] = list

        case .inspectorUpdated(let inspector):
            inspectorsByServer[inspector.serverId] = inspector

        case .notificationTriggered(_, let serverName, let bufferName, let senderNick, let preview, let isDM):
            if preferences.enableNotifications {
                NotificationService.shared.postMentionNotification(
                    serverName: serverName,
                    bufferName: bufferName,
                    senderNick: senderNick,
                    preview: preview,
                    isDirectMessage: isDM
                )
            }

        case .serverAdded(let server):
            if !servers.contains(where: { $0.config.id == server.config.id }) {
                servers.append(server)
            }
            inspectorsByServer[server.config.id] = server.inspector

        case .serverUpdated(let server):
            if let sIdx = servers.firstIndex(where: { $0.config.id == server.config.id }) {
                servers[sIdx] = server
            } else {
                servers.append(server)
            }
            inspectorsByServer[server.config.id] = server.inspector

        case .serverRemoved(let serverId):
            servers.removeAll { $0.config.id == serverId }
            rawLogsByServer.removeValue(forKey: serverId)
            inspectorsByServer.removeValue(forKey: serverId)
            if selectedServerId == serverId {
                selectedServerId = servers.first?.config.id
                selectedBufferName = servers.first?.buffers.first?.name
            }

        case .errorBanner(_, let message):
            lastBannerError = message
        }
    }

    private func sortBuffers(at serverIndex: Int) {
        servers[serverIndex].buffers.sort { a, b in
            let rank: (BufferKind) -> Int = { kind in
                switch kind {
                case .serverConsole: return 0
                case .channel: return 1
                case .directMessage: return 2
                }
            }
            let ra = rank(a.kind)
            let rb = rank(b.kind)
            if ra != rb { return ra < rb }
            return a.name.localizedCaseInsensitiveCompare(b.name) == .orderedAscending
        }
    }
}

private final class StoreWakeHolder: @unchecked Sendable {
    weak var store: RelaypointStore?
}
