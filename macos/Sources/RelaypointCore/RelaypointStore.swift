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
    case sfMono
    case system

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .monospace: return "Menlo (Classic XChat Aqua)"
        case .sfMono: return "SF Mono"
        case .system: return "System Proportional (SF Pro)"
        }
    }
}

public enum ChannelSwitcherStyle: String, CaseIterable, Identifiable, Codable, Sendable {
    case tabs
    case sidebar
    case tabsAndSidebar

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .tabs: return "Tabs (XChat Aqua)"
        case .sidebar: return "Sidebar Tree"
        case .tabsAndSidebar: return "Tabs + Sidebar"
        }
    }
}

public enum TabBarPosition: String, CaseIterable, Identifiable, Codable, Sendable {
    case top
    case bottom

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .top: return "Top"
        case .bottom: return "Bottom"
        }
    }
}

public enum AquaColorPalette: String, CaseIterable, Identifiable, Codable, Sendable {
    case xchatAqua
    case modernAzure
    case hexchatWarm

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .xchatAqua: return "XChat Aqua Classic"
        case .modernAzure: return "Modern Azure"
        case .hexchatWarm: return "HexChat Warm"
        }
    }
}

public enum WindowGlassStyle: String, CaseIterable, Identifiable, Codable, Sendable {
    case liquidGlass
    case translucent
    case solid

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .liquidGlass: return "Liquid Glass"
        case .translucent: return "Clear Glass"
        case .solid: return "Solid"
        }
    }
}

public enum PreferencesPane: String, CaseIterable, Identifiable, Sendable {
    case textBox
    case inputBox
    case userList
    case channelSwitch
    case colors
    case chatGeneral
    case eventsSounds
    case logging
    case servers
    case remoteDaemon

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .textBox: return "Text box"
        case .inputBox: return "Input box"
        case .userList: return "User list"
        case .channelSwitch: return "Channel switch"
        case .colors: return "Colors"
        case .chatGeneral: return "General"
        case .eventsSounds: return "Events/Sounds"
        case .logging: return "Logging"
        case .servers: return "Servers"
        case .remoteDaemon: return "Remote Daemon"
        }
    }
}

public struct TabDescriptor: Identifiable, Hashable, Sendable {
    public var id: String { "\(serverId)::\(bufferName)" }
    public let serverId: String
    public let serverName: String
    public let serverPhase: ConnectionPhase
    public let bufferName: String
    public let displayTitle: String
    public let kind: BufferKind
    public let unreadCount: UInt32
    public let mentionCount: UInt32
    public let joined: Bool
    public let isSelected: Bool
    public let isFirstInServerGroup: Bool
}

public struct UserPreferences: Codable, Sendable, Equatable {
    public var theme: ThemePreference = .system
    public var compactTypography: Bool = false
    public var timestampStyle: TimestampFormatStyle = .short24h
    public var showJoinPartQuit: Bool = true
    public var enableNotifications: Bool = true
    public var fontStyle: TranscriptFontStyle = .monospace
    public var highlightKeywords: [String] = []

    // Modern XChat Aqua / Azure UI preferences
    public var channelSwitcherStyle: ChannelSwitcherStyle = .tabs
    public var tabBarPosition: TabBarPosition = .top
    public var showTabCloseButtons: Bool = true
    public var showTabUnreadCounts: Bool = true
    public var showModeBar: Bool = true
    public var colorPalette: AquaColorPalette = .xchatAqua
    public var glassStyle: WindowGlassStyle = .liquidGlass
    public var fontSize: Double = 12.0
    public var showTimestamps: Bool = true
    public var coloredNicks: Bool = true
    public var indentNicks: Bool = true
    public var showSeparatorLine: Bool = true
    public var showUnreadMarker: Bool = true
    public var nickColumnWidth: Double = 192.0
    public var inputUsesTranscriptFont: Bool = true
    public var showInputHistoryMenu: Bool = true
    public var showInputNickButton: Bool = true
    public var nickCompletionSuffix: String = ": "
    public var showUserlistOrbs: Bool = true
    public var showUserlistPrefixes: Bool = false
    public var colorizeUserlistNicks: Bool = false
    public var showUserlistButtons: Bool = true
    public var showLagMeters: Bool = true
    public var defaultQuitMessage: String = "Relaypoint IRC"
    public var eventAlerts: [EventAlertRule] = EventAlertRule.defaultRules
    public var alertsOnlyWhenInactive: Bool = true
    public var bounceDockContinuously: Bool = false

    public init(
        theme: ThemePreference = .system,
        compactTypography: Bool = false,
        timestampStyle: TimestampFormatStyle = .short24h,
        showJoinPartQuit: Bool = true,
        enableNotifications: Bool = true,
        fontStyle: TranscriptFontStyle = .monospace,
        highlightKeywords: [String] = [],
        channelSwitcherStyle: ChannelSwitcherStyle = .tabs,
        tabBarPosition: TabBarPosition = .top,
        showTabCloseButtons: Bool = true,
        showTabUnreadCounts: Bool = true,
        showModeBar: Bool = true,
        colorPalette: AquaColorPalette = .xchatAqua,
        glassStyle: WindowGlassStyle = .liquidGlass,
        fontSize: Double = 12.0,
        showTimestamps: Bool = true,
        coloredNicks: Bool = true,
        indentNicks: Bool = true,
        showSeparatorLine: Bool = true,
        showUnreadMarker: Bool = true,
        nickColumnWidth: Double = 192.0,
        inputUsesTranscriptFont: Bool = true,
        showInputHistoryMenu: Bool = true,
        showInputNickButton: Bool = true,
        nickCompletionSuffix: String = ": ",
        showUserlistOrbs: Bool = true,
        showUserlistPrefixes: Bool = false,
        colorizeUserlistNicks: Bool = false,
        showUserlistButtons: Bool = true,
        showLagMeters: Bool = true,
        defaultQuitMessage: String = "Relaypoint IRC",
        eventAlerts: [EventAlertRule] = EventAlertRule.defaultRules,
        alertsOnlyWhenInactive: Bool = true,
        bounceDockContinuously: Bool = false
    ) {
        self.theme = theme
        self.compactTypography = compactTypography
        self.timestampStyle = timestampStyle
        self.showJoinPartQuit = showJoinPartQuit
        self.enableNotifications = enableNotifications
        self.fontStyle = fontStyle
        self.highlightKeywords = highlightKeywords
        self.channelSwitcherStyle = channelSwitcherStyle
        self.tabBarPosition = tabBarPosition
        self.showTabCloseButtons = showTabCloseButtons
        self.showTabUnreadCounts = showTabUnreadCounts
        self.showModeBar = showModeBar
        self.colorPalette = colorPalette
        self.glassStyle = glassStyle
        self.fontSize = fontSize
        self.showTimestamps = showTimestamps
        self.coloredNicks = coloredNicks
        self.indentNicks = indentNicks
        self.showSeparatorLine = showSeparatorLine
        self.showUnreadMarker = showUnreadMarker
        self.nickColumnWidth = nickColumnWidth
        self.inputUsesTranscriptFont = inputUsesTranscriptFont
        self.showInputHistoryMenu = showInputHistoryMenu
        self.showInputNickButton = showInputNickButton
        self.nickCompletionSuffix = nickCompletionSuffix
        self.showUserlistOrbs = showUserlistOrbs
        self.showUserlistPrefixes = showUserlistPrefixes
        self.colorizeUserlistNicks = colorizeUserlistNicks
        self.showUserlistButtons = showUserlistButtons
        self.showLagMeters = showLagMeters
        self.defaultQuitMessage = defaultQuitMessage
        self.eventAlerts = eventAlerts
        self.alertsOnlyWhenInactive = alertsOnlyWhenInactive
        self.bounceDockContinuously = bounceDockContinuously
    }

    private enum CodingKeys: String, CodingKey {
        case theme, compactTypography, timestampStyle, showJoinPartQuit
        case enableNotifications, fontStyle, highlightKeywords
        case channelSwitcherStyle, tabBarPosition, showTabCloseButtons, showTabUnreadCounts
        case showModeBar, colorPalette, glassStyle, fontSize, showTimestamps, coloredNicks
        case indentNicks, showSeparatorLine, showUnreadMarker, nickColumnWidth
        case inputUsesTranscriptFont, showInputHistoryMenu, showInputNickButton, nickCompletionSuffix
        case showUserlistOrbs, showUserlistPrefixes, colorizeUserlistNicks, showUserlistButtons, showLagMeters
        case defaultQuitMessage, eventAlerts, alertsOnlyWhenInactive, bounceDockContinuously
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.theme = try c.decodeIfPresent(ThemePreference.self, forKey: .theme) ?? .system
        self.compactTypography = try c.decodeIfPresent(Bool.self, forKey: .compactTypography) ?? false
        self.timestampStyle = try c.decodeIfPresent(TimestampFormatStyle.self, forKey: .timestampStyle) ?? .short24h
        self.showJoinPartQuit = try c.decodeIfPresent(Bool.self, forKey: .showJoinPartQuit) ?? true
        self.enableNotifications = try c.decodeIfPresent(Bool.self, forKey: .enableNotifications) ?? true
        self.fontStyle = try c.decodeIfPresent(TranscriptFontStyle.self, forKey: .fontStyle) ?? .monospace
        self.highlightKeywords = try c.decodeIfPresent([String].self, forKey: .highlightKeywords) ?? []

        self.channelSwitcherStyle = try c.decodeIfPresent(ChannelSwitcherStyle.self, forKey: .channelSwitcherStyle) ?? .tabs
        self.tabBarPosition = try c.decodeIfPresent(TabBarPosition.self, forKey: .tabBarPosition) ?? .top
        self.showTabCloseButtons = try c.decodeIfPresent(Bool.self, forKey: .showTabCloseButtons) ?? true
        self.showTabUnreadCounts = try c.decodeIfPresent(Bool.self, forKey: .showTabUnreadCounts) ?? true
        self.showModeBar = try c.decodeIfPresent(Bool.self, forKey: .showModeBar) ?? true
        self.colorPalette = try c.decodeIfPresent(AquaColorPalette.self, forKey: .colorPalette) ?? .xchatAqua
        self.glassStyle = try c.decodeIfPresent(WindowGlassStyle.self, forKey: .glassStyle) ?? .liquidGlass
        self.fontSize = try c.decodeIfPresent(Double.self, forKey: .fontSize) ?? 12.0
        self.showTimestamps = try c.decodeIfPresent(Bool.self, forKey: .showTimestamps) ?? true
        self.coloredNicks = try c.decodeIfPresent(Bool.self, forKey: .coloredNicks) ?? true
        self.indentNicks = try c.decodeIfPresent(Bool.self, forKey: .indentNicks) ?? true
        self.showSeparatorLine = try c.decodeIfPresent(Bool.self, forKey: .showSeparatorLine) ?? true
        self.showUnreadMarker = try c.decodeIfPresent(Bool.self, forKey: .showUnreadMarker) ?? true
        self.nickColumnWidth = try c.decodeIfPresent(Double.self, forKey: .nickColumnWidth) ?? 192.0
        self.inputUsesTranscriptFont = try c.decodeIfPresent(Bool.self, forKey: .inputUsesTranscriptFont) ?? true
        self.showInputHistoryMenu = try c.decodeIfPresent(Bool.self, forKey: .showInputHistoryMenu) ?? true
        self.showInputNickButton = try c.decodeIfPresent(Bool.self, forKey: .showInputNickButton) ?? true
        self.nickCompletionSuffix = try c.decodeIfPresent(String.self, forKey: .nickCompletionSuffix) ?? ": "
        self.showUserlistOrbs = try c.decodeIfPresent(Bool.self, forKey: .showUserlistOrbs) ?? true
        self.showUserlistPrefixes = try c.decodeIfPresent(Bool.self, forKey: .showUserlistPrefixes) ?? false
        self.colorizeUserlistNicks = try c.decodeIfPresent(Bool.self, forKey: .colorizeUserlistNicks) ?? false
        self.showUserlistButtons = try c.decodeIfPresent(Bool.self, forKey: .showUserlistButtons) ?? true
        self.showLagMeters = try c.decodeIfPresent(Bool.self, forKey: .showLagMeters) ?? true
        self.defaultQuitMessage = try c.decodeIfPresent(String.self, forKey: .defaultQuitMessage) ?? "Relaypoint IRC"
        let decodedAlerts = try c.decodeIfPresent([EventAlertRule].self, forKey: .eventAlerts)
        if let decodedAlerts, !decodedAlerts.isEmpty {
            var merged = EventAlertRule.defaultRules
            for rule in decodedAlerts {
                if let idx = merged.firstIndex(where: { $0.kind == rule.kind }) {
                    merged[idx] = rule
                }
            }
            self.eventAlerts = merged
        } else {
            self.eventAlerts = EventAlertRule.defaultRules
        }
        self.alertsOnlyWhenInactive = try c.decodeIfPresent(Bool.self, forKey: .alertsOnlyWhenInactive) ?? true
        self.bounceDockContinuously = try c.decodeIfPresent(Bool.self, forKey: .bounceDockContinuously) ?? false
    }

    public func alertRule(for kind: AlertEventKind) -> EventAlertRule {
        eventAlerts.first(where: { $0.kind == kind })
            ?? EventAlertRule.defaultRules.first(where: { $0.kind == kind })
            ?? EventAlertRule(kind: kind)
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

    public private(set) var sessionMode: SessionMode = .local
    public private(set) var sessionProfile: SessionProfile = SessionProfile()
    public private(set) var hasSavedRemoteToken: Bool = false
    public private(set) var remoteStatus: RemoteStatusSnapshot? = nil
    public var isLoadingOlderHistory: Bool = false

    public var isDevToolsVisible: Bool = false {
        didSet {
            if oldValue != isDevToolsVisible {
                syncRawLogSubscriptionIfNeeded()
            }
        }
    }
    public var isMemberListVisible: Bool = true
    public var devToolsTab: DevToolsTab = .rawConsole
    public var isRawLogPaused: Bool = false
    public var devToolsHeight: CGFloat = 270

    public var replyTargetMessage: ChatMessage?
    public var commandHistory: [String] = []
    public var lastBannerError: String? {
        didSet {
            if lastBannerError == nil {
                lastBannerErrorServerId = nil
            }
        }
    }
    public private(set) var lastBannerErrorServerId: String? = nil
    public var lastBurstTelemetry: String?
    public var coreVersion: String

    public var preferences: UserPreferences = UserPreferences()
    public var selectedPreferencesPane: PreferencesPane = .textBox

    private var client: RelaypointClient
    private var activeWakeHolder: StoreWakeHolder
    private var sessionGeneration: UInt64 = 1
    private let profileStore: SessionProfileStore
    private let dbPath: String
    private let defaultNick: String
    private let disableOsVault: Bool
    private var drainScheduled = false
    private let maxMessagesPerBuffer = 2000
    private let maxRawLogPerServer = 4000
    private var burstStartDate: Date?
    private var buffersWithLoadedHistory: Set<String> = []
    private var lastReadMessageIdByBuffer: [String: String] = [:]

    public convenience init(dbPath: String? = nil, defaultNick: String? = nil, disableOsVault: Bool = false) throws {
        let ephemeralDefaults = UserDefaults(suiteName: "relaypoint.ephemeral.\(UUID().uuidString)") ?? .standard
        let ephemeralProfileStore = SessionProfileStore(defaults: ephemeralDefaults, useKeychain: false)
        try self.init(
            profileStore: ephemeralProfileStore,
            dbPath: dbPath,
            defaultNick: defaultNick,
            disableOsVault: disableOsVault
        )
    }

    public init(
        profileStore: SessionProfileStore,
        dbPath: String? = nil,
        defaultNick: String? = nil,
        disableOsVault: Bool = false
    ) throws {
        let resolvedDbPath = dbPath ?? Self.defaultDatabasePath()
        let resolvedNick = defaultNick ?? NSUserName()
        self.profileStore = profileStore
        self.dbPath = resolvedDbPath
        self.defaultNick = resolvedNick
        self.disableOsVault = disableOsVault
        self.coreVersion = RelaypointClient.coreVersion()

        let profile = profileStore.loadProfile()
        self.sessionProfile = profile
        self.hasSavedRemoteToken = profileStore.hasToken()
        let remoteCfg = profileStore.buildRemoteConfig(from: profile)
        self.sessionMode = remoteCfg != nil ? .remote : .local

        let holder = StoreWakeHolder(generation: 1)
        self.activeWakeHolder = holder
        let cfg = EngineConfig(
            dbPath: resolvedDbPath,
            defaultNick: resolvedNick,
            disableOsVault: disableOsVault,
            remote: remoteCfg
        )
        self.client = try RelaypointClient(config: cfg) {
            DispatchQueue.main.async {
                guard let store = holder.store, store.sessionGeneration == holder.generation else { return }
                store.scheduleDrain()
            }
        }
        holder.store = self

        let initial = client.snapshot()
        self.remoteStatus = client.remoteStatus()
        self.applySnapshot(initial, markSelectedRead: self.sessionMode == .local)

        // Drain any events produced synchronously during startup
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

    public var isSidebarVisible: Bool {
        preferences.channelSwitcherStyle != .tabs
    }

    public var isTabBarVisible: Bool {
        preferences.channelSwitcherStyle != .sidebar
    }

    public var openTabs: [TabDescriptor] {
        var result: [TabDescriptor] = []
        let activeSrvId = selectedServer?.config.id
        let activeBufName = selectedBuffer?.name

        for srv in servers {
            let serverTitle = srv.inspector.networkName?.isEmpty == false
                ? (srv.inspector.networkName ?? srv.config.name)
                : srv.config.name

            if srv.buffers.isEmpty {
                let isSel = activeSrvId == srv.config.id && activeBufName?.caseInsensitiveCompare("*status") == .orderedSame
                result.append(TabDescriptor(
                    serverId: srv.config.id,
                    serverName: srv.config.name,
                    serverPhase: srv.phase,
                    bufferName: "*status",
                    displayTitle: serverTitle,
                    kind: .serverConsole,
                    unreadCount: 0,
                    mentionCount: 0,
                    joined: true,
                    isSelected: isSel,
                    isFirstInServerGroup: true
                ))
                continue
            }

            for (idx, buf) in srv.buffers.enumerated() {
                let isSel = activeSrvId == srv.config.id
                    && activeBufName?.caseInsensitiveCompare(buf.name) == .orderedSame
                let title = buf.kind == .serverConsole ? serverTitle : buf.name
                result.append(TabDescriptor(
                    serverId: srv.config.id,
                    serverName: srv.config.name,
                    serverPhase: srv.phase,
                    bufferName: buf.name,
                    displayTitle: title,
                    kind: buf.kind,
                    unreadCount: buf.unreadCount,
                    mentionCount: buf.mentionCount,
                    joined: buf.joined,
                    isSelected: isSel,
                    isFirstInServerGroup: idx == 0
                ))
            }
        }
        return result
    }

    public func toggleSidebar() {
        switch preferences.channelSwitcherStyle {
        case .tabs:
            preferences.channelSwitcherStyle = .tabsAndSidebar
        case .tabsAndSidebar, .sidebar:
            preferences.channelSwitcherStyle = .tabs
        }
        savePreferences()
    }

    public func selectTab(at index: Int) {
        let tabs = openTabs
        guard tabs.indices.contains(index) else { return }
        let tab = tabs[index]
        selectBuffer(serverId: tab.serverId, bufferName: tab.bufferName)
    }

    public func selectAdjacentTab(delta: Int) {
        let tabs = openTabs
        guard !tabs.isEmpty else { return }
        let currentIdx = tabs.firstIndex(where: \.isSelected) ?? 0
        let count = tabs.count
        let nextIdx = ((currentIdx + delta) % count + count) % count
        let tab = tabs[nextIdx]
        selectBuffer(serverId: tab.serverId, bufferName: tab.bufferName)
    }

    public func closeTab(serverId: String, bufferName: String) {
        guard let srv = servers.first(where: { $0.config.id == serverId }),
              let buf = srv.buffers.first(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame }),
              buf.kind != .serverConsole
        else { return }

        removeLocalBuffer(serverId: serverId, bufferName: bufferName)
        partBuffer(serverId: serverId, bufferName: bufferName)
    }

    private func removeLocalBuffer(serverId: String, bufferName: String) {
        guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
              let buf = servers[sIdx].buffers.first(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame }),
              buf.kind != .serverConsole
        else { return }

        let tabs = openTabs
        let closingWasSelected = selectedServerId == serverId
            && selectedBufferName?.caseInsensitiveCompare(bufferName) == .orderedSame
        var fallbackTab: TabDescriptor? = nil
        if closingWasSelected,
           let idx = tabs.firstIndex(where: { $0.serverId == serverId && $0.bufferName.caseInsensitiveCompare(bufferName) == .orderedSame }),
           tabs.count > 1
        {
            let fallbackIdx = idx + 1 < tabs.count ? idx + 1 : idx - 1
            fallbackTab = tabs[fallbackIdx]
        }

        servers[sIdx].buffers.removeAll {
            $0.kind != .serverConsole && $0.name.caseInsensitiveCompare(bufferName) == .orderedSame
        }
        let mapKey = bufferMapKey(serverId: serverId, bufferName: bufferName)
        buffersWithLoadedHistory.remove(mapKey)
        lastReadMessageIdByBuffer.removeValue(forKey: mapKey)

        if closingWasSelected {
            if let nextTab = fallbackTab {
                selectBuffer(serverId: nextTab.serverId, bufferName: nextTab.bufferName)
            } else if let statusBuf = servers[sIdx].buffers.first {
                selectBuffer(serverId: serverId, bufferName: statusBuf.name)
            } else if let firstSrv = servers.first, let firstBuf = firstSrv.buffers.first {
                selectBuffer(serverId: firstSrv.config.id, bufferName: firstBuf.name)
            }
        }
        syncDockBadge()
    }

    public func unreadMarkerMessageId(for serverId: String, bufferName: String) -> String? {
        let key = bufferMapKey(serverId: serverId, bufferName: bufferName)
        guard let markerId = lastReadMessageIdByBuffer[key],
              let srv = servers.first(where: { $0.config.id == serverId }),
              let buf = srv.buffers.first(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame }),
              let idx = buf.messages.firstIndex(where: { $0.id == markerId }),
              idx + 1 < buf.messages.count
        else { return nil }
        return markerId
    }

    private func bufferMapKey(serverId: String, bufferName: String) -> String {
        "\(serverId)\0\(bufferName.lowercased())"
    }

    public func selectBuffer(serverId: String, bufferName: String) {
        if let prevSrvId = selectedServerId,
           let prevBufName = selectedBufferName,
           (prevSrvId != serverId || prevBufName.caseInsensitiveCompare(bufferName) != .orderedSame),
           let prevSrv = servers.first(where: { $0.config.id == prevSrvId }),
           let prevBuf = prevSrv.buffers.first(where: { $0.name.caseInsensitiveCompare(prevBufName) == .orderedSame }),
           let lastMsg = prevBuf.messages.last
        {
            lastReadMessageIdByBuffer[bufferMapKey(serverId: prevSrvId, bufferName: prevBuf.name)] = lastMsg.id
        }

        selectedServerId = serverId
        selectedBufferName = bufferName
        replyTargetMessage = nil
        if unreadMarkerMessageId(for: serverId, bufferName: bufferName) == nil {
            lastReadMessageIdByBuffer.removeValue(forKey: bufferMapKey(serverId: serverId, bufferName: bufferName))
        }
        _ = client.dispatch(.markBufferRead(serverId: serverId, bufferName: bufferName))
        if let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
           let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
        {
            servers[sIdx].buffers[bIdx].unreadCount = 0
            servers[sIdx].buffers[bIdx].mentionCount = 0
        }
        syncDockBadge()
    }

    public func sendUserInput(_ rawInput: String) {
        let trimmed = rawInput.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let srv = selectedServer else { return }
        let bufName = selectedBuffer?.name ?? "*status"
        lastReadMessageIdByBuffer.removeValue(forKey: bufferMapKey(serverId: srv.config.id, bufferName: bufName))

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
        if connectNow && !(isNew && config.autoConnect) {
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
        syncDockBadge()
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
        if lastBannerErrorServerId == nil || lastBannerErrorServerId == serverId {
            lastBannerError = nil
        }
        _ = client.dispatch(.connectServer(serverId: serverId))
    }

    public func disconnectServer(_ serverId: String) {
        if lastBannerErrorServerId == serverId {
            lastBannerError = nil
        }
        let quitMsg = preferences.defaultQuitMessage.trimmingCharacters(in: .whitespacesAndNewlines)
        let reason = quitMsg.isEmpty ? "User disconnect" : quitMsg
        _ = client.dispatch(.disconnectServer(serverId: serverId, reason: reason))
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

    public func requestBanList() {
        guard let srv = selectedServer,
              let buf = selectedBuffer,
              buf.kind == .channel
        else { return }
        _ = client.dispatch(.sendUserInput(
            serverId: srv.config.id,
            bufferName: buf.name,
            input: "/mode \(buf.name) +b"
        ))
    }

    public func banMember(_ member: MemberInfo) {
        guard let srv = selectedServer,
              let buf = selectedBuffer,
              buf.kind == .channel
        else { return }
        let mask = member.host.map { "*!*@\($0)" } ?? "\(member.nick)!*@*"
        _ = client.dispatch(.sendUserInput(
            serverId: srv.config.id,
            bufferName: buf.name,
            input: "/mode \(buf.name) +b \(mask)"
        ))
    }

    public func setChannelLimit(_ limit: Int?) {
        guard let srv = selectedServer,
              let buf = selectedBuffer,
              buf.kind == .channel
        else { return }
        let modeCmd = limit.map { "+l \($0)" } ?? "-l"
        _ = client.dispatch(.sendUserInput(
            serverId: srv.config.id,
            bufferName: buf.name,
            input: "/mode \(buf.name) \(modeCmd)"
        ))
    }

    public func setChannelKey(_ key: String?) {
        guard let srv = selectedServer,
              let buf = selectedBuffer,
              buf.kind == .channel
        else { return }
        let trimmed = key?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let modeCmd = trimmed.isEmpty ? "-k" : "+k \(trimmed)"
        _ = client.dispatch(.sendUserInput(
            serverId: srv.config.id,
            bufferName: buf.name,
            input: "/mode \(buf.name) \(modeCmd)"
        ))
    }

    public func clearCurrentBuffer() {
        sendUserInput("/clear")
    }

    public func setAway(_ message: String?) {
        let trimmed = message?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        sendUserInput(trimmed.isEmpty ? "/away" : "/away \(trimmed)")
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
        if sessionMode == .local {
            if let insp = client.serverInspector(serverId: serverId) {
                inspectorsByServer[serverId] = insp
            }
            return
        }
        let activeClient = client
        let expectedGen = sessionGeneration
        Task {
            let insp = await Task.detached(priority: .utility) {
                activeClient.serverInspector(serverId: serverId)
            }.value
            guard self.sessionGeneration == expectedGen, let insp else { return }
            self.inspectorsByServer[serverId] = insp
        }
    }

    public func switchSession(profile: SessionProfile, authToken: String?, clearAuthToken: Bool) throws {
        if clearAuthToken {
            profileStore.deleteToken()
        } else if let token = authToken, !token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            profileStore.saveToken(token.trimmingCharacters(in: .whitespacesAndNewlines))
        }
        profileStore.saveProfile(profile)

        let remoteCfg = profileStore.buildRemoteConfig(from: profile)
        if profile.mode == .remote && remoteCfg == nil {
            throw NSError(
                domain: "RelaypointStore",
                code: 2,
                userInfo: [NSLocalizedDescriptionKey: "Remote server URL cannot be empty."]
            )
        }

        sessionGeneration &+= 1
        let nextGen = sessionGeneration
        activeWakeHolder.store = nil

        let newHolder = StoreWakeHolder(generation: nextGen)
        let cfg = EngineConfig(
            dbPath: dbPath,
            defaultNick: defaultNick,
            disableOsVault: disableOsVault,
            remote: remoteCfg
        )
        let newClient = try RelaypointClient(config: cfg) {
            DispatchQueue.main.async {
                guard let store = newHolder.store, store.sessionGeneration == newHolder.generation else { return }
                store.scheduleDrain()
            }
        }
        newHolder.store = self

        self.activeWakeHolder = newHolder
        self.client = newClient
        self.sessionProfile = profile
        self.hasSavedRemoteToken = profileStore.hasToken()
        self.sessionMode = remoteCfg != nil ? .remote : .local
        self.servers = []
        self.rawLogsByServer = [:]
        self.inspectorsByServer = [:]
        self.buffersWithLoadedHistory = []
        self.selectedServerId = nil
        self.selectedBufferName = nil
        self.replyTargetMessage = nil
        self.lastBannerError = nil
        self.drainScheduled = false

        self.remoteStatus = newClient.remoteStatus()
        self.applySnapshot(newClient.snapshot(), markSelectedRead: self.sessionMode == .local)
        self.drainPendingEvents()
        self.syncRawLogSubscriptionIfNeeded()
    }

    public func buildRemoteConfigForTest(profile: SessionProfile, tokenOverride: String?) -> RemoteConfig? {
        let trimmedOverride = tokenOverride?.trimmingCharacters(in: .whitespacesAndNewlines)
        let effectiveOverride = (trimmedOverride?.isEmpty == false) ? trimmedOverride : nil
        return profileStore.buildRemoteConfig(from: profile, tokenOverride: effectiveOverride)
    }

    public func reconnectRemote() {
        _ = client.dispatch(.reconnectRemote)
    }

    public func testRemoteConnection(_ config: RemoteConfig) async -> RemoteTestResult {
        await Task.detached(priority: .userInitiated) {
            RelaypointClient.testRemoteConnection(config)
        }.value
    }

    public func searchHistoryAsync(_ query: HistoryQueryDTO) async -> [HistorySearchHit] {
        let activeClient = client
        return await Task.detached(priority: .userInitiated) {
            activeClient.searchHistory(query)
        }.value
    }

    public func loadOlderHistory(serverId: String, bufferName: String) async {
        guard !isLoadingOlderHistory else { return }
        guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }),
              let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
        else { return }

        let oldest = servers[sIdx].buffers[bIdx].messages.first
        let query = BufferHistoryQueryDTO(
            serverId: serverId,
            bufferName: servers[sIdx].buffers[bIdx].name,
            beforeTsMs: oldest?.timestampMs,
            beforeId: oldest?.id,
            limit: 100
        )

        isLoadingOlderHistory = true
        defer { isLoadingOlderHistory = false }

        let activeClient = client
        let expectedGen = sessionGeneration
        let page = await Task.detached(priority: .userInitiated) {
            activeClient.loadBufferHistory(query)
        }.value

        guard self.sessionGeneration == expectedGen else { return }
        guard let sIdx2 = servers.firstIndex(where: { $0.config.id == serverId }),
              let bIdx2 = servers[sIdx2].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame })
        else { return }

        let existingIds = Set(servers[sIdx2].buffers[bIdx2].messages.map(\.id))
        let olderUnique = page.messages.filter { !existingIds.contains($0.id) }
        if !olderUnique.isEmpty {
            servers[sIdx2].buffers[bIdx2].messages.insert(contentsOf: olderUnique, at: 0)
            buffersWithLoadedHistory.insert("\(serverId)\0\(bufferName.lowercased())")
        }
        servers[sIdx2].buffers[bIdx2].hasMoreHistory = page.hasMore
    }

    private func syncRawLogSubscriptionIfNeeded() {
        guard sessionMode == .remote else { return }
        let enabled = isDevToolsVisible
        _ = client.dispatch(.setRawLogSubscription(enabled: enabled))
        if enabled, let srvId = selectedServer?.config.id, rawLogsByServer[srvId]?.isEmpty != false {
            let activeClient = client
            let expectedGen = sessionGeneration
            Task {
                let entries = await Task.detached(priority: .utility) {
                    activeClient.rawLog(serverId: srvId, limit: 500)
                }.value
                guard self.sessionGeneration == expectedGen, !entries.isEmpty else { return }
                self.rawLogsByServer[srvId] = entries
            }
        }
    }

    private func applySnapshot(_ initial: EngineSnapshot, markSelectedRead: Bool) {
        self.servers = initial.servers
        if let prefsJson = initial.preferencesJson,
           let prefsData = prefsJson.data(using: .utf8),
           let decodedPrefs = try? JSONDecoder().decode(UserPreferences.self, from: prefsData)
        {
            self.preferences = decodedPrefs
        }
        for srv in initial.servers {
            self.inspectorsByServer[srv.config.id] = srv.inspector
            if sessionMode == .local {
                self.rawLogsByServer[srv.config.id] = client.rawLog(serverId: srv.config.id, limit: 500)
            }
        }

        let currentValid = selectedServerId.flatMap { sid in
            initial.servers.first(where: { $0.config.id == sid })
        }
        let chosenServer = currentValid
            ?? initial.servers.first(where: { $0.phase == .connected })
            ?? initial.servers.first(where: { $0.config.autoConnect })
            ?? initial.servers.first

        if let srv = chosenServer {
            self.selectedServerId = srv.config.id
            let currentBufValid = selectedBufferName.flatMap { bname in
                srv.buffers.first(where: { $0.name.caseInsensitiveCompare(bname) == .orderedSame })?.name
            }
            let preferredBuf = currentBufValid
                ?? srv.buffers.first(where: { $0.kind == .channel })?.name
                ?? srv.buffers.first?.name
                ?? "*status"
            self.selectedBufferName = preferredBuf
            if markSelectedRead {
                _ = client.dispatch(.markBufferRead(serverId: srv.config.id, bufferName: preferredBuf))
                if let sIdx = servers.firstIndex(where: { $0.config.id == srv.config.id }),
                   let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(preferredBuf) == .orderedSame })
                {
                    servers[sIdx].buffers[bIdx].unreadCount = 0
                    servers[sIdx].buffers[bIdx].mentionCount = 0
                }
            }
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
        case .serverPhaseChanged(let serverId, let phase, let currentNick, let isAway, let error):
            if let idx = servers.firstIndex(where: { $0.config.id == serverId }) {
                let prevPhase = servers[idx].phase
                let serverName = servers[idx].config.name
                servers[idx].phase = phase
                servers[idx].currentNick = currentNick
                servers[idx].isAway = isAway
                if phase == .connected, lastBannerErrorServerId == nil || lastBannerErrorServerId == serverId {
                    lastBannerError = nil
                } else if phase == .disconnected || phase == .reconnecting || phase == .error {
                    for bIdx in servers[idx].buffers.indices where servers[idx].buffers[bIdx].kind == .channel {
                        servers[idx].buffers[bIdx].joined = false
                        servers[idx].buffers[bIdx].members = []
                    }
                }
                if prevPhase == .connected && (phase == .error || phase == .reconnecting),
                   preferences.enableNotifications
                {
                    let rule = preferences.alertRule(for: .disconnected)
                    NotificationService.shared.handleEventAlert(
                        rule: rule,
                        onlyWhenInactive: preferences.alertsOnlyWhenInactive,
                        bounceContinuously: preferences.bounceDockContinuously,
                        serverName: serverName,
                        bufferName: "*status",
                        senderNick: serverName,
                        preview: error ?? "Connection lost (\(phase.label))",
                        isDirectMessage: false
                    )
                }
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

        case .bufferRemoved(let serverId, let bufferName):
            removeLocalBuffer(serverId: serverId, bufferName: bufferName)

        case .messageReceived(let serverId, let bufferName, let message):
            if message.content.contains("[Burst #") {
                burstCounter += 1
            }
            guard let sIdx = servers.firstIndex(where: { $0.config.id == serverId }) else { return }
            if let bIdx = servers[sIdx].buffers.firstIndex(where: { $0.name.caseInsensitiveCompare(bufferName) == .orderedSame }) {
                servers[sIdx].buffers[bIdx].messages.append(message)
                let cap = buffersWithLoadedHistory.contains("\(serverId)\0\(bufferName.lowercased())")
                    ? 10_000
                    : maxMessagesPerBuffer
                if servers[sIdx].buffers[bIdx].messages.count > cap {
                    servers[sIdx].buffers[bIdx].messages.removeFirst(
                        servers[sIdx].buffers[bIdx].messages.count - cap
                    )
                    servers[sIdx].buffers[bIdx].hasMoreHistory = true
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
            syncDockBadge()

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
                let rule = preferences.alertRule(for: isDM ? .privateMessage : .channelHighlight)
                NotificationService.shared.handleEventAlert(
                    rule: rule,
                    onlyWhenInactive: preferences.alertsOnlyWhenInactive,
                    bounceContinuously: preferences.bounceDockContinuously,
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
            if selectedServerId == server.config.id {
                let hasCurrent = selectedBufferName.flatMap { name in
                    server.buffers.first(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame })?.name
                }
                selectedBufferName = hasCurrent ?? server.buffers.first?.name ?? "*status"
            }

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

        case .errorBanner(let serverId, let message):
            lastBannerErrorServerId = serverId
            lastBannerError = message

        case .sessionHydrated(let snapshot):
            buffersWithLoadedHistory.removeAll()
            lastReadMessageIdByBuffer.removeAll()
            applySnapshot(snapshot, markSelectedRead: true)
            syncRawLogSubscriptionIfNeeded()
            syncDockBadge()

        case .remoteStatusChanged(let status):
            remoteStatus = status
        }
    }

    private func syncDockBadge() {
        guard preferences.enableNotifications else {
            NotificationService.shared.updateDockBadge(count: 0)
            return
        }
        let showChannelBadge = preferences.alertRule(for: .channelHighlight).showDockBadge
        let showDmBadge = preferences.alertRule(for: .privateMessage).showDockBadge
        let count = servers.reduce(UInt32(0)) { sum, srv in
            sum + srv.buffers.reduce(UInt32(0)) { bufSum, buf in
                if buf.kind == .directMessage {
                    return bufSum + (showDmBadge ? max(buf.mentionCount, buf.unreadCount) : 0)
                }
                return bufSum + (showChannelBadge ? buf.mentionCount : 0)
            }
        }
        NotificationService.shared.updateDockBadge(count: count)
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
    let generation: UInt64

    init(generation: UInt64) {
        self.generation = generation
    }
}
