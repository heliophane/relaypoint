import Foundation

public enum SessionMode: String, Codable, CaseIterable, Identifiable, Sendable {
    case local
    case remote

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .local: return "Local (This Mac)"
        case .remote: return "Remote Server (Tailscale / Debian)"
        }
    }
}

public struct RemoteConfig: Codable, Sendable, Equatable {
    public var url: String
    public var authToken: String
    public var verifyTls: Bool
    public var certFingerprintSha256: String?
    public var allowInsecureWs: Bool
    public var clientName: String?

    public init(
        url: String,
        authToken: String,
        verifyTls: Bool = true,
        certFingerprintSha256: String? = nil,
        allowInsecureWs: Bool = false,
        clientName: String? = nil
    ) {
        self.url = url
        self.authToken = authToken
        self.verifyTls = verifyTls
        self.certFingerprintSha256 = certFingerprintSha256
        self.allowInsecureWs = allowInsecureWs
        self.clientName = clientName
    }
}

public struct EngineConfig: Codable, Sendable {
    public var dbPath: String
    public var defaultNick: String
    public var skipDefaultSeed: Bool
    public var disableOsVault: Bool
    public var remote: RemoteConfig?

    public init(
        dbPath: String,
        defaultNick: String = "relayuser",
        skipDefaultSeed: Bool = false,
        disableOsVault: Bool = false,
        remote: RemoteConfig? = nil
    ) {
        self.dbPath = dbPath
        self.defaultNick = defaultNick
        self.skipDefaultSeed = skipDefaultSeed
        self.disableOsVault = disableOsVault
        self.remote = remote
    }
}

public enum AuthMethod: String, Codable, CaseIterable, Sendable, Identifiable {
    case none
    case sasl
    case saslOrNickServ
    case nickServ

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .none: return "None"
        case .sasl: return "SASL Only"
        case .saslOrNickServ: return "SASL + NickServ Fallback"
        case .nickServ: return "NickServ Only"
        }
    }
}

public enum SaslMechanism: String, Codable, CaseIterable, Sendable, Identifiable {
    case auto
    case plain
    case external
    case scramSha256

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .auto: return "Auto (Prefer SCRAM / External)"
        case .plain: return "PLAIN"
        case .external: return "EXTERNAL (Client TLS Cert)"
        case .scramSha256: return "SCRAM-SHA-256"
        }
    }
}

public struct ServerConfig: Codable, Sendable, Identifiable, Hashable {
    public var id: String
    public var name: String
    public var host: String
    public var port: UInt16
    public var useTls: Bool
    public var verifyTls: Bool
    public var certFingerprintSha256: String?
    public var clientCertPath: String?
    public var clientKeyPath: String?
    public var nick: String
    public var altNick: String
    public var username: String
    public var realname: String
    public var authMethod: AuthMethod
    public var saslMechanism: SaslMechanism
    public var saslUsername: String
    public var saslPassword: String
    public var clearSaslPassword: Bool
    public var hasSaslPassword: Bool
    public var serverPassword: String
    public var clearServerPassword: Bool
    public var hasServerPassword: Bool
    public var nickservService: String
    public var autoConnect: Bool
    public var autoJoin: [String]
    public var isMock: Bool

    public init(
        id: String = UUID().uuidString,
        name: String,
        host: String,
        port: UInt16 = 6697,
        useTls: Bool = true,
        verifyTls: Bool = true,
        certFingerprintSha256: String? = nil,
        clientCertPath: String? = nil,
        clientKeyPath: String? = nil,
        nick: String,
        altNick: String? = nil,
        username: String? = nil,
        realname: String = "Relaypoint User",
        authMethod: AuthMethod = .saslOrNickServ,
        saslMechanism: SaslMechanism = .auto,
        saslUsername: String = "",
        saslPassword: String = "",
        clearSaslPassword: Bool = false,
        hasSaslPassword: Bool = false,
        serverPassword: String = "",
        clearServerPassword: Bool = false,
        hasServerPassword: Bool = false,
        nickservService: String = "NickServ",
        autoConnect: Bool = true,
        autoJoin: [String] = [],
        isMock: Bool = false
    ) {
        self.id = id
        self.name = name
        self.host = host
        self.port = port
        self.useTls = useTls
        self.verifyTls = verifyTls
        self.certFingerprintSha256 = certFingerprintSha256
        self.clientCertPath = clientCertPath
        self.clientKeyPath = clientKeyPath
        self.nick = nick
        self.altNick = altNick ?? "\(nick)_"
        self.username = username ?? nick
        self.realname = realname
        self.authMethod = authMethod
        self.saslMechanism = saslMechanism
        self.saslUsername = saslUsername
        self.saslPassword = saslPassword
        self.clearSaslPassword = clearSaslPassword
        self.hasSaslPassword = hasSaslPassword
        self.serverPassword = serverPassword
        self.clearServerPassword = clearServerPassword
        self.hasServerPassword = hasServerPassword
        self.nickservService = nickservService
        self.autoConnect = autoConnect
        self.autoJoin = autoJoin
        self.isMock = isMock
    }
}

public enum ConnectionPhase: String, Codable, Sendable {
    case disconnected
    case connecting
    case registering
    case connected
    case reconnecting
    case error

    public var label: String {
        switch self {
        case .disconnected: return "Disconnected"
        case .connecting: return "Connecting"
        case .registering: return "Registering"
        case .connected: return "Connected"
        case .reconnecting: return "Reconnecting"
        case .error: return "Error"
        }
    }
}

public enum BufferKind: String, Codable, Sendable {
    case serverConsole
    case channel
    case directMessage
}

public enum MessageKind: String, Codable, Sendable {
    case privmsg
    case action
    case notice
    case system
    case join
    case part
    case quit
    case nick
    case topic
    case mode
    case standardReply
}

public enum StandardReplyLevel: String, Codable, Sendable {
    case fail
    case warn
    case note
}

public struct MemberInfo: Codable, Sendable, Identifiable, Hashable {
    public var id: String { nick.lowercased() }
    public var nick: String
    public var prefixes: String
    public var user: String?
    public var host: String?
    public var account: String?
    public var realname: String?
    public var isAway: Bool
    public var awayMessage: String?

    public var displayName: String {
        prefixes.isEmpty ? nick : "\(prefixes)\(nick)"
    }
}

public struct ReactionSummary: Codable, Sendable, Hashable, Identifiable {
    public var id: String { emoji }
    public var emoji: String
    public var nicks: [String]
}

public struct ChatMessage: Codable, Sendable, Identifiable, Hashable {
    public var id: String
    public var serverId: String
    public var bufferName: String
    public var msgid: String?
    public var replyToMsgid: String?
    public var replyPreviewNick: String?
    public var replyPreviewText: String?
    public var timestampMs: Int64
    public var kind: MessageKind
    public var senderNick: String
    public var senderPrefixes: String
    public var senderAccount: String?
    public var content: String
    public var tags: [String: String?]
    public var isHighlight: Bool
    public var isSelf: Bool
    public var redacted: Bool
    public var redactedReason: String?
    public var reactions: [ReactionSummary]
    public var standardReplyLevel: StandardReplyLevel?
}

public struct BufferSnapshot: Codable, Sendable, Identifiable {
    public var id: String { "\(serverId)::\(name)" }
    public var serverId: String
    public var name: String
    public var kind: BufferKind
    public var topic: String?
    public var topicSetBy: String?
    public var unreadCount: UInt32
    public var mentionCount: UInt32
    public var members: [MemberInfo]
    public var messages: [ChatMessage]
    public var joined: Bool
    public var channelModes: String
    public var hasMoreHistory: Bool

    public init(
        serverId: String,
        name: String,
        kind: BufferKind,
        topic: String?,
        topicSetBy: String?,
        unreadCount: UInt32,
        mentionCount: UInt32,
        members: [MemberInfo],
        messages: [ChatMessage],
        joined: Bool,
        channelModes: String = "",
        hasMoreHistory: Bool = false
    ) {
        self.serverId = serverId
        self.name = name
        self.kind = kind
        self.topic = topic
        self.topicSetBy = topicSetBy
        self.unreadCount = unreadCount
        self.mentionCount = mentionCount
        self.members = members
        self.messages = messages
        self.joined = joined
        self.channelModes = channelModes
        self.hasMoreHistory = hasMoreHistory
    }

    private enum CodingKeys: String, CodingKey {
        case serverId, name, kind, topic, topicSetBy, unreadCount, mentionCount, members, messages, joined, channelModes, hasMoreHistory
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        serverId = try c.decode(String.self, forKey: .serverId)
        name = try c.decode(String.self, forKey: .name)
        kind = try c.decode(BufferKind.self, forKey: .kind)
        topic = try c.decodeIfPresent(String.self, forKey: .topic)
        topicSetBy = try c.decodeIfPresent(String.self, forKey: .topicSetBy)
        unreadCount = try c.decode(UInt32.self, forKey: .unreadCount)
        mentionCount = try c.decode(UInt32.self, forKey: .mentionCount)
        members = try c.decode([MemberInfo].self, forKey: .members)
        messages = try c.decode([ChatMessage].self, forKey: .messages)
        joined = try c.decode(Bool.self, forKey: .joined)
        channelModes = try c.decodeIfPresent(String.self, forKey: .channelModes) ?? ""
        hasMoreHistory = try c.decodeIfPresent(Bool.self, forKey: .hasMoreHistory) ?? false
    }
}

public enum RawDirection: String, Codable, Sendable {
    case incoming
    case outgoing
    case synthetic
}

public struct RawIrcEntry: Codable, Sendable, Identifiable, Hashable {
    public var id: UInt64 { seq }
    public var seq: UInt64
    public var serverId: String
    public var timestampMs: Int64
    public var direction: RawDirection
    public var rawLine: String
    public var command: String
    public var tags: [String: String?]
    public var isCap: Bool
    public var isSasl: Bool
    public var isBatch: Bool
}

public struct TlsInspectorInfo: Codable, Sendable {
    public var enabled: Bool
    public var verified: Bool
    public var pinnedFingerprint: String?
    public var observedFingerprint: String?
    public var fingerprintMatched: Bool?
    public var clientCertLoaded: Bool
    public var note: String?
}

public struct LatencyStats: Codable, Sendable {
    public var lastRttMs: UInt64?
    public var avgRttMs: UInt64?
    public var minRttMs: UInt64?
    public var maxRttMs: UInt64?
    public var pingsSent: UInt64
    public var pongsReceived: UInt64
    public var lastPongAtMs: Int64?
}

public struct ReconnectInfo: Codable, Sendable {
    public var autoReconnect: Bool
    public var attempt: UInt32
    public var nextRetryAtMs: Int64?
    public var lastError: String?
    public var connectedSinceMs: Int64?
}

public struct ActiveBatchSummary: Codable, Sendable, Identifiable {
    public var id: String { reference }
    public var reference: String
    public var batchType: String
    public var params: [String]
    public var messageCount: Int
    public var startedAtMs: Int64
}

public enum CapPhase: String, Codable, Sendable {
    case idle
    case listing
    case requesting
    case authenticating
    case finished
}

public struct ServerInspectorSnapshot: Codable, Sendable {
    public var serverId: String
    public var serverName: String
    public var phase: ConnectionPhase
    public var transport: String
    public var currentNick: String
    public var remoteAddress: String
    public var tls: TlsInspectorInfo
    public var capPhase: CapPhase
    public var capsAvailable: [String: String?]
    public var capsEnabled: [String]
    public var capsRejected: [String]
    public var isupport: [String: String?]
    public var networkName: String?
    public var casemapping: String
    public var chantypes: String
    public var prefixMap: String
    public var activeBatches: [ActiveBatchSummary]
    public var completedBatches: UInt64
    public var pendingLabels: Int
    public var latency: LatencyStats
    public var reconnect: ReconnectInfo
    public var rxLines: UInt64
    public var txLines: UInt64
    public var rxBytes: UInt64
    public var txBytes: UInt64
    public var msgsPerSec: Double
    public var authStatus: String
    public var authenticatedAccount: String?
    public var secretBackend: String
}

public struct ServerSnapshot: Codable, Sendable, Identifiable {
    public var id: String { config.id }
    public var config: ServerConfig
    public var phase: ConnectionPhase
    public var currentNick: String
    public var isAway: Bool
    public var buffers: [BufferSnapshot]
    public var inspector: ServerInspectorSnapshot
}

public struct EngineSnapshot: Codable, Sendable {
    public var servers: [ServerSnapshot]
    public var version: String
    public var preferencesJson: String?
}

public struct DispatchResult: Codable, Sendable {
    public var ok: Bool
    public var error: String?
    public var serverId: String?
}

public struct HistoryQueryDTO: Codable, Sendable {
    public var query: String
    public var serverId: String?
    public var bufferName: String?
    public var limit: UInt32?

    public init(query: String, serverId: String? = nil, bufferName: String? = nil, limit: UInt32? = 100) {
        self.query = query
        self.serverId = serverId
        self.bufferName = bufferName
        self.limit = limit
    }
}

public struct HistorySearchHit: Codable, Sendable, Identifiable, Hashable {
    public var id: String
    public var serverId: String
    public var bufferName: String
    public var msgid: String?
    public var timestampMs: Int64
    public var kind: String
    public var senderNick: String
    public var content: String
}

public struct BufferHistoryQueryDTO: Codable, Sendable {
    public var serverId: String
    public var bufferName: String
    public var beforeTsMs: Int64?
    public var beforeId: String?
    public var limit: UInt32?

    public init(
        serverId: String,
        bufferName: String,
        beforeTsMs: Int64? = nil,
        beforeId: String? = nil,
        limit: UInt32? = 100
    ) {
        self.serverId = serverId
        self.bufferName = bufferName
        self.beforeTsMs = beforeTsMs
        self.beforeId = beforeId
        self.limit = limit
    }
}

public struct BufferHistoryPage: Codable, Sendable {
    public var serverId: String
    public var bufferName: String
    public var messages: [ChatMessage]
    public var hasMore: Bool
}

public enum RemoteConnectionState: String, Codable, Sendable {
    case disconnected
    case connecting
    case authenticating
    case connected
    case reconnecting
    case authFailed
    case error

    public var label: String {
        switch self {
        case .disconnected: return "Disconnected"
        case .connecting: return "Connecting…"
        case .authenticating: return "Authenticating…"
        case .connected: return "Connected"
        case .reconnecting: return "Reconnecting…"
        case .authFailed: return "Auth Failed"
        case .error: return "Error"
        }
    }
}

public struct RemoteStatusSnapshot: Codable, Sendable, Equatable {
    public var state: RemoteConnectionState
    public var url: String
    public var rttMs: UInt64?
    public var daemonVersion: String?
    public var connectedClients: UInt32?
    public var lastError: String?
    public var tlsVerified: Bool?
    public var observedFingerprint: String?
    public var lastSyncMs: Int64?
}

public struct RemoteTestResult: Codable, Sendable {
    public var ok: Bool
    public var error: String?
    public var daemonVersion: String?
    public var rttMs: UInt64?
    public var tlsVerified: Bool?
    public var observedFingerprint: String?
    public var serverCount: Int?
}

public struct IrcMessageDTO: Codable, Sendable {
    public enum PrefixDTO: Codable, Sendable {
        case server(String)
        case user(nick: String, user: String?, host: String?)

        enum CodingKeys: String, CodingKey {
            case Server
            case User
        }

        enum UserKeys: String, CodingKey {
            case nick, user, host
        }

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            if let s = try container.decodeIfPresent(String.self, forKey: .Server) {
                self = .server(s)
            } else {
                let u = try container.nestedContainer(keyedBy: UserKeys.self, forKey: .User)
                self = .user(
                    nick: try u.decode(String.self, forKey: .nick),
                    user: try u.decodeIfPresent(String.self, forKey: .user),
                    host: try u.decodeIfPresent(String.self, forKey: .host)
                )
            }
        }

        public func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            switch self {
            case .server(let s):
                try container.encode(s, forKey: .Server)
            case .user(let nick, let user, let host):
                var u = container.nestedContainer(keyedBy: UserKeys.self, forKey: .User)
                try u.encode(nick, forKey: .nick)
                try u.encodeIfPresent(user, forKey: .user)
                try u.encodeIfPresent(host, forKey: .host)
            }
        }
    }

    public var tags: [String: String?]
    public var prefix: PrefixDTO?
    public var command: String
    public var params: [String]
}

public enum MockAction: Encodable, Sendable {
    case burstMessages(buffer: String, count: UInt32)
    case emitIrcv3Showcase(buffer: String)
    case emitMention(buffer: String)
    case emitDirectMessage(fromNick: String, text: String)
    case simulateDisconnect
    case injectRawServerLine(rawLine: String)

    private enum CodingKeys: String, CodingKey {
        case type, buffer, count, fromNick, text, rawLine
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .burstMessages(let buffer, let count):
            try c.encode("burstMessages", forKey: .type)
            try c.encode(buffer, forKey: .buffer)
            try c.encode(count, forKey: .count)
        case .emitIrcv3Showcase(let buffer):
            try c.encode("emitIrcv3Showcase", forKey: .type)
            try c.encode(buffer, forKey: .buffer)
        case .emitMention(let buffer):
            try c.encode("emitMention", forKey: .type)
            try c.encode(buffer, forKey: .buffer)
        case .emitDirectMessage(let fromNick, let text):
            try c.encode("emitDirectMessage", forKey: .type)
            try c.encode(fromNick, forKey: .fromNick)
            try c.encode(text, forKey: .text)
        case .simulateDisconnect:
            try c.encode("simulateDisconnect", forKey: .type)
        case .injectRawServerLine(let rawLine):
            try c.encode("injectRawServerLine", forKey: .type)
            try c.encode(rawLine, forKey: .rawLine)
        }
    }
}

public enum EngineCommand: Encodable, Sendable {
    case addServer(config: ServerConfig)
    case updateServer(config: ServerConfig)
    case removeServer(serverId: String)
    case connectServer(serverId: String)
    case disconnectServer(serverId: String, reason: String? = nil)
    case sendUserInput(serverId: String, bufferName: String, input: String)
    case sendRawLine(serverId: String, rawLine: String)
    case sendReply(serverId: String, bufferName: String, replyToMsgid: String, text: String)
    case sendReaction(serverId: String, bufferName: String, targetMsgid: String, emoji: String)
    case sendRedact(serverId: String, bufferName: String, targetMsgid: String, reason: String? = nil)
    case markBufferRead(serverId: String, bufferName: String)
    case joinChannel(serverId: String, channel: String, key: String? = nil)
    case partBuffer(serverId: String, bufferName: String, reason: String? = nil)
    case openDirectMessage(serverId: String, nick: String)
    case triggerMockAction(serverId: String, action: MockAction)
    case clearRawLog(serverId: String)
    case savePreferences(preferencesJson: String)
    case setHighlightKeywords(keywords: [String])
    case reconnectRemote
    case setRawLogSubscription(enabled: Bool)

    private enum CodingKeys: String, CodingKey {
        case type, config, serverId, reason, bufferName, input, rawLine
        case replyToMsgid, text, targetMsgid, emoji, channel, key, nick, action
        case preferencesJson, keywords, enabled
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .addServer(let config):
            try c.encode("addServer", forKey: .type)
            try c.encode(config, forKey: .config)
        case .updateServer(let config):
            try c.encode("updateServer", forKey: .type)
            try c.encode(config, forKey: .config)
        case .removeServer(let serverId):
            try c.encode("removeServer", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
        case .connectServer(let serverId):
            try c.encode("connectServer", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
        case .disconnectServer(let serverId, let reason):
            try c.encode("disconnectServer", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encodeIfPresent(reason, forKey: .reason)
        case .sendUserInput(let serverId, let bufferName, let input):
            try c.encode("sendUserInput", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(bufferName, forKey: .bufferName)
            try c.encode(input, forKey: .input)
        case .sendRawLine(let serverId, let rawLine):
            try c.encode("sendRawLine", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(rawLine, forKey: .rawLine)
        case .sendReply(let serverId, let bufferName, let replyToMsgid, let text):
            try c.encode("sendReply", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(bufferName, forKey: .bufferName)
            try c.encode(replyToMsgid, forKey: .replyToMsgid)
            try c.encode(text, forKey: .text)
        case .sendReaction(let serverId, let bufferName, let targetMsgid, let emoji):
            try c.encode("sendReaction", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(bufferName, forKey: .bufferName)
            try c.encode(targetMsgid, forKey: .targetMsgid)
            try c.encode(emoji, forKey: .emoji)
        case .sendRedact(let serverId, let bufferName, let targetMsgid, let reason):
            try c.encode("sendRedact", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(bufferName, forKey: .bufferName)
            try c.encode(targetMsgid, forKey: .targetMsgid)
            try c.encodeIfPresent(reason, forKey: .reason)
        case .markBufferRead(let serverId, let bufferName):
            try c.encode("markBufferRead", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(bufferName, forKey: .bufferName)
        case .joinChannel(let serverId, let channel, let key):
            try c.encode("joinChannel", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(channel, forKey: .channel)
            try c.encodeIfPresent(key, forKey: .key)
        case .partBuffer(let serverId, let bufferName, let reason):
            try c.encode("partBuffer", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(bufferName, forKey: .bufferName)
            try c.encodeIfPresent(reason, forKey: .reason)
        case .openDirectMessage(let serverId, let nick):
            try c.encode("openDirectMessage", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(nick, forKey: .nick)
        case .triggerMockAction(let serverId, let action):
            try c.encode("triggerMockAction", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
            try c.encode(action, forKey: .action)
        case .clearRawLog(let serverId):
            try c.encode("clearRawLog", forKey: .type)
            try c.encode(serverId, forKey: .serverId)
        case .savePreferences(let preferencesJson):
            try c.encode("savePreferences", forKey: .type)
            try c.encode(preferencesJson, forKey: .preferencesJson)
        case .setHighlightKeywords(let keywords):
            try c.encode("setHighlightKeywords", forKey: .type)
            try c.encode(keywords, forKey: .keywords)
        case .reconnectRemote:
            try c.encode("reconnectRemote", forKey: .type)
        case .setRawLogSubscription(let enabled):
            try c.encode("setRawLogSubscription", forKey: .type)
            try c.encode(enabled, forKey: .enabled)
        }
    }
}

public enum EngineEvent: Decodable, Sendable {
    case serverPhaseChanged(serverId: String, phase: ConnectionPhase, currentNick: String, isAway: Bool, error: String?)
    case bufferUpdated(serverId: String, buffer: BufferSnapshot)
    case bufferRemoved(serverId: String, bufferName: String)
    case messageReceived(serverId: String, bufferName: String, message: ChatMessage)
    case messageRedacted(serverId: String, bufferName: String, msgid: String, reason: String?)
    case reactionAdded(serverId: String, bufferName: String, targetMsgid: String, senderNick: String, emoji: String)
    case membersUpdated(serverId: String, bufferName: String, members: [MemberInfo])
    case unreadUpdated(serverId: String, bufferName: String, unreadCount: UInt32, mentionCount: UInt32)
    case rawLine(entry: RawIrcEntry)
    case inspectorUpdated(inspector: ServerInspectorSnapshot)
    case notificationTriggered(serverId: String, serverName: String, bufferName: String, senderNick: String, preview: String, isDirectMessage: Bool)
    case serverAdded(server: ServerSnapshot)
    case serverUpdated(server: ServerSnapshot)
    case serverRemoved(serverId: String)
    case errorBanner(serverId: String?, message: String)
    case sessionHydrated(snapshot: EngineSnapshot)
    case remoteStatusChanged(status: RemoteStatusSnapshot)

    private enum CodingKeys: String, CodingKey {
        case type, serverId, phase, currentNick, isAway, error
        case buffer, bufferName, message, msgid, reason
        case targetMsgid, senderNick, emoji, members
        case unreadCount, mentionCount, entry, inspector
        case serverName, preview, isDirectMessage, server
        case snapshot, status
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let type = try c.decode(String.self, forKey: .type)
        switch type {
        case "serverPhaseChanged":
            self = .serverPhaseChanged(
                serverId: try c.decode(String.self, forKey: .serverId),
                phase: try c.decode(ConnectionPhase.self, forKey: .phase),
                currentNick: try c.decode(String.self, forKey: .currentNick),
                isAway: try c.decode(Bool.self, forKey: .isAway),
                error: try c.decodeIfPresent(String.self, forKey: .error)
            )
        case "bufferUpdated":
            self = .bufferUpdated(
                serverId: try c.decode(String.self, forKey: .serverId),
                buffer: try c.decode(BufferSnapshot.self, forKey: .buffer)
            )
        case "bufferRemoved":
            self = .bufferRemoved(
                serverId: try c.decode(String.self, forKey: .serverId),
                bufferName: try c.decode(String.self, forKey: .bufferName)
            )
        case "messageReceived":
            self = .messageReceived(
                serverId: try c.decode(String.self, forKey: .serverId),
                bufferName: try c.decode(String.self, forKey: .bufferName),
                message: try c.decode(ChatMessage.self, forKey: .message)
            )
        case "messageRedacted":
            self = .messageRedacted(
                serverId: try c.decode(String.self, forKey: .serverId),
                bufferName: try c.decode(String.self, forKey: .bufferName),
                msgid: try c.decode(String.self, forKey: .msgid),
                reason: try c.decodeIfPresent(String.self, forKey: .reason)
            )
        case "reactionAdded":
            self = .reactionAdded(
                serverId: try c.decode(String.self, forKey: .serverId),
                bufferName: try c.decode(String.self, forKey: .bufferName),
                targetMsgid: try c.decode(String.self, forKey: .targetMsgid),
                senderNick: try c.decode(String.self, forKey: .senderNick),
                emoji: try c.decode(String.self, forKey: .emoji)
            )
        case "membersUpdated":
            self = .membersUpdated(
                serverId: try c.decode(String.self, forKey: .serverId),
                bufferName: try c.decode(String.self, forKey: .bufferName),
                members: try c.decode([MemberInfo].self, forKey: .members)
            )
        case "unreadUpdated":
            self = .unreadUpdated(
                serverId: try c.decode(String.self, forKey: .serverId),
                bufferName: try c.decode(String.self, forKey: .bufferName),
                unreadCount: try c.decode(UInt32.self, forKey: .unreadCount),
                mentionCount: try c.decode(UInt32.self, forKey: .mentionCount)
            )
        case "rawLine":
            self = .rawLine(entry: try c.decode(RawIrcEntry.self, forKey: .entry))
        case "inspectorUpdated":
            self = .inspectorUpdated(inspector: try c.decode(ServerInspectorSnapshot.self, forKey: .inspector))
        case "notificationTriggered":
            self = .notificationTriggered(
                serverId: try c.decode(String.self, forKey: .serverId),
                serverName: try c.decode(String.self, forKey: .serverName),
                bufferName: try c.decode(String.self, forKey: .bufferName),
                senderNick: try c.decode(String.self, forKey: .senderNick),
                preview: try c.decode(String.self, forKey: .preview),
                isDirectMessage: try c.decode(Bool.self, forKey: .isDirectMessage)
            )
        case "serverAdded":
            self = .serverAdded(server: try c.decode(ServerSnapshot.self, forKey: .server))
        case "serverUpdated":
            self = .serverUpdated(server: try c.decode(ServerSnapshot.self, forKey: .server))
        case "serverRemoved":
            self = .serverRemoved(serverId: try c.decode(String.self, forKey: .serverId))
        case "errorBanner":
            self = .errorBanner(
                serverId: try c.decodeIfPresent(String.self, forKey: .serverId),
                message: try c.decode(String.self, forKey: .message)
            )
        case "sessionHydrated":
            self = .sessionHydrated(snapshot: try c.decode(EngineSnapshot.self, forKey: .snapshot))
        case "remoteStatusChanged":
            self = .remoteStatusChanged(status: try c.decode(RemoteStatusSnapshot.self, forKey: .status))
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .type,
                in: c,
                debugDescription: "Unknown EngineEvent type: \(type)"
            )
        }
    }
}
