using System.Text.Json.Serialization;

namespace Relaypoint.Core.Models;

public sealed record RemoteConfig(
    [property: JsonPropertyName("url")] string Url,
    [property: JsonPropertyName("authToken")] string AuthToken,
    [property: JsonPropertyName("verifyTls")] bool VerifyTls = true,
    [property: JsonPropertyName("certFingerprintSha256")] string? CertFingerprintSha256 = null,
    [property: JsonPropertyName("allowInsecureWs")] bool AllowInsecureWs = false,
    [property: JsonPropertyName("clientName")] string? ClientName = null
);

public sealed record EngineConfig(
    [property: JsonPropertyName("dbPath")] string DbPath,
    [property: JsonPropertyName("defaultNick")] string DefaultNick = "relayuser",
    [property: JsonPropertyName("skipDefaultSeed")] bool SkipDefaultSeed = false,
    [property: JsonPropertyName("disableOsVault")] bool DisableOsVault = false,
    [property: JsonPropertyName("remote")] RemoteConfig? Remote = null
);

public sealed record ServerConfig(
    [property: JsonPropertyName("id")] string Id,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("host")] string Host,
    [property: JsonPropertyName("port")] ushort Port,
    [property: JsonPropertyName("useTls")] bool UseTls,
    [property: JsonPropertyName("verifyTls")] bool VerifyTls,
    [property: JsonPropertyName("certFingerprintSha256")] string? CertFingerprintSha256,
    [property: JsonPropertyName("clientCertPath")] string? ClientCertPath,
    [property: JsonPropertyName("clientKeyPath")] string? ClientKeyPath,
    [property: JsonPropertyName("nick")] string Nick,
    [property: JsonPropertyName("altNick")] string AltNick,
    [property: JsonPropertyName("username")] string Username,
    [property: JsonPropertyName("realname")] string Realname,
    [property: JsonPropertyName("authMethod")] string AuthMethod,
    [property: JsonPropertyName("saslMechanism")] string SaslMechanism,
    [property: JsonPropertyName("saslUsername")] string SaslUsername,
    [property: JsonPropertyName("saslPassword")] string SaslPassword,
    [property: JsonPropertyName("clearSaslPassword")] bool ClearSaslPassword,
    [property: JsonPropertyName("hasSaslPassword")] bool HasSaslPassword,
    [property: JsonPropertyName("serverPassword")] string ServerPassword,
    [property: JsonPropertyName("clearServerPassword")] bool ClearServerPassword,
    [property: JsonPropertyName("hasServerPassword")] bool HasServerPassword,
    [property: JsonPropertyName("nickservService")] string NickservService,
    [property: JsonPropertyName("autoConnect")] bool AutoConnect,
    [property: JsonPropertyName("autoJoin")] List<string> AutoJoin,
    [property: JsonPropertyName("isMock")] bool IsMock
);

public sealed record MemberInfo(
    [property: JsonPropertyName("nick")] string Nick,
    [property: JsonPropertyName("prefixes")] string Prefixes,
    [property: JsonPropertyName("user")] string? User,
    [property: JsonPropertyName("host")] string? Host,
    [property: JsonPropertyName("account")] string? Account,
    [property: JsonPropertyName("realname")] string? Realname,
    [property: JsonPropertyName("isAway")] bool IsAway,
    [property: JsonPropertyName("awayMessage")] string? AwayMessage
);

public sealed record ReactionSummary(
    [property: JsonPropertyName("emoji")] string Emoji,
    [property: JsonPropertyName("nicks")] List<string> Nicks
);

public sealed record ChatMessage(
    [property: JsonPropertyName("id")] string Id,
    [property: JsonPropertyName("serverId")] string ServerId,
    [property: JsonPropertyName("bufferName")] string BufferName,
    [property: JsonPropertyName("msgid")] string? Msgid,
    [property: JsonPropertyName("replyToMsgid")] string? ReplyToMsgid,
    [property: JsonPropertyName("replyPreviewNick")] string? ReplyPreviewNick,
    [property: JsonPropertyName("replyPreviewText")] string? ReplyPreviewText,
    [property: JsonPropertyName("timestampMs")] long TimestampMs,
    [property: JsonPropertyName("kind")] string Kind,
    [property: JsonPropertyName("senderNick")] string SenderNick,
    [property: JsonPropertyName("senderPrefixes")] string SenderPrefixes,
    [property: JsonPropertyName("senderAccount")] string? SenderAccount,
    [property: JsonPropertyName("content")] string Content,
    [property: JsonPropertyName("tags")] Dictionary<string, string?> Tags,
    [property: JsonPropertyName("isHighlight")] bool IsHighlight,
    [property: JsonPropertyName("isSelf")] bool IsSelf,
    [property: JsonPropertyName("redacted")] bool Redacted,
    [property: JsonPropertyName("redactedReason")] string? RedactedReason,
    [property: JsonPropertyName("reactions")] List<ReactionSummary> Reactions,
    [property: JsonPropertyName("standardReplyLevel")] string? StandardReplyLevel
);

public sealed record BufferSnapshot(
    [property: JsonPropertyName("serverId")] string ServerId,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("kind")] string Kind,
    [property: JsonPropertyName("topic")] string? Topic,
    [property: JsonPropertyName("topicSetBy")] string? TopicSetBy,
    [property: JsonPropertyName("unreadCount")] uint UnreadCount,
    [property: JsonPropertyName("mentionCount")] uint MentionCount,
    [property: JsonPropertyName("members")] List<MemberInfo> Members,
    [property: JsonPropertyName("messages")] List<ChatMessage> Messages,
    [property: JsonPropertyName("joined")] bool Joined,
    [property: JsonPropertyName("channelModes")] string? ChannelModes = null,
    [property: JsonPropertyName("hasMoreHistory")] bool HasMoreHistory = false
);

public sealed record RawIrcEntry(
    [property: JsonPropertyName("seq")] ulong Seq,
    [property: JsonPropertyName("serverId")] string ServerId,
    [property: JsonPropertyName("timestampMs")] long TimestampMs,
    [property: JsonPropertyName("direction")] string Direction,
    [property: JsonPropertyName("rawLine")] string RawLine,
    [property: JsonPropertyName("command")] string Command,
    [property: JsonPropertyName("tags")] Dictionary<string, string?> Tags,
    [property: JsonPropertyName("isCap")] bool IsCap,
    [property: JsonPropertyName("isSasl")] bool IsSasl,
    [property: JsonPropertyName("isBatch")] bool IsBatch
);

public sealed record TlsInspectorInfo(
    [property: JsonPropertyName("enabled")] bool Enabled,
    [property: JsonPropertyName("verified")] bool Verified,
    [property: JsonPropertyName("pinnedFingerprint")] string? PinnedFingerprint,
    [property: JsonPropertyName("observedFingerprint")] string? ObservedFingerprint,
    [property: JsonPropertyName("fingerprintMatched")] bool? FingerprintMatched,
    [property: JsonPropertyName("clientCertLoaded")] bool ClientCertLoaded,
    [property: JsonPropertyName("note")] string? Note
);

public sealed record LatencyStats(
    [property: JsonPropertyName("lastRttMs")] ulong? LastRttMs,
    [property: JsonPropertyName("avgRttMs")] ulong? AvgRttMs,
    [property: JsonPropertyName("minRttMs")] ulong? MinRttMs,
    [property: JsonPropertyName("maxRttMs")] ulong? MaxRttMs,
    [property: JsonPropertyName("pingsSent")] ulong PingsSent,
    [property: JsonPropertyName("pongsReceived")] ulong PongsReceived,
    [property: JsonPropertyName("lastPongAtMs")] long? LastPongAtMs
);

public sealed record ReconnectInfo(
    [property: JsonPropertyName("autoReconnect")] bool AutoReconnect,
    [property: JsonPropertyName("attempt")] uint Attempt,
    [property: JsonPropertyName("nextRetryAtMs")] long? NextRetryAtMs,
    [property: JsonPropertyName("lastError")] string? LastError,
    [property: JsonPropertyName("connectedSinceMs")] long? ConnectedSinceMs
);

public sealed record ActiveBatchSummary(
    [property: JsonPropertyName("reference")] string Reference,
    [property: JsonPropertyName("batchType")] string BatchType,
    [property: JsonPropertyName("params")] List<string> Params,
    [property: JsonPropertyName("messageCount")] int MessageCount,
    [property: JsonPropertyName("startedAtMs")] long StartedAtMs
);

public sealed record ServerInspectorSnapshot(
    [property: JsonPropertyName("serverId")] string ServerId,
    [property: JsonPropertyName("serverName")] string ServerName,
    [property: JsonPropertyName("phase")] string Phase,
    [property: JsonPropertyName("transport")] string Transport,
    [property: JsonPropertyName("currentNick")] string CurrentNick,
    [property: JsonPropertyName("remoteAddress")] string RemoteAddress,
    [property: JsonPropertyName("tls")] TlsInspectorInfo Tls,
    [property: JsonPropertyName("capPhase")] string CapPhase,
    [property: JsonPropertyName("capsAvailable")] Dictionary<string, string?> CapsAvailable,
    [property: JsonPropertyName("capsEnabled")] List<string> CapsEnabled,
    [property: JsonPropertyName("capsRejected")] List<string> CapsRejected,
    [property: JsonPropertyName("isupport")] Dictionary<string, string?> Isupport,
    [property: JsonPropertyName("networkName")] string? NetworkName,
    [property: JsonPropertyName("casemapping")] string Casemapping,
    [property: JsonPropertyName("chantypes")] string Chantypes,
    [property: JsonPropertyName("prefixMap")] string PrefixMap,
    [property: JsonPropertyName("activeBatches")] List<ActiveBatchSummary> ActiveBatches,
    [property: JsonPropertyName("completedBatches")] ulong CompletedBatches,
    [property: JsonPropertyName("pendingLabels")] int PendingLabels,
    [property: JsonPropertyName("latency")] LatencyStats Latency,
    [property: JsonPropertyName("reconnect")] ReconnectInfo Reconnect,
    [property: JsonPropertyName("rxLines")] ulong RxLines,
    [property: JsonPropertyName("txLines")] ulong TxLines,
    [property: JsonPropertyName("rxBytes")] ulong RxBytes,
    [property: JsonPropertyName("txBytes")] ulong TxBytes,
    [property: JsonPropertyName("msgsPerSec")] double MsgsPerSec,
    [property: JsonPropertyName("authStatus")] string AuthStatus,
    [property: JsonPropertyName("authenticatedAccount")] string? AuthenticatedAccount,
    [property: JsonPropertyName("secretBackend")] string SecretBackend
);

public sealed record ServerSnapshot(
    [property: JsonPropertyName("config")] ServerConfig Config,
    [property: JsonPropertyName("phase")] string Phase,
    [property: JsonPropertyName("currentNick")] string CurrentNick,
    [property: JsonPropertyName("isAway")] bool IsAway,
    [property: JsonPropertyName("buffers")] List<BufferSnapshot> Buffers,
    [property: JsonPropertyName("inspector")] ServerInspectorSnapshot Inspector
);

public sealed record EngineSnapshot(
    [property: JsonPropertyName("servers")] List<ServerSnapshot> Servers,
    [property: JsonPropertyName("version")] string Version,
    [property: JsonPropertyName("preferencesJson")] string? PreferencesJson = null
);

public sealed record DispatchResult(
    [property: JsonPropertyName("ok")] bool Ok,
    [property: JsonPropertyName("error")] string? Error,
    [property: JsonPropertyName("serverId")] string? ServerId
);

public sealed record HistoryQuery(
    [property: JsonPropertyName("query")] string Query,
    [property: JsonPropertyName("serverId")] string? ServerId = null,
    [property: JsonPropertyName("bufferName")] string? BufferName = null,
    [property: JsonPropertyName("limit")] uint? Limit = 100
);

public sealed record HistorySearchHit(
    [property: JsonPropertyName("id")] string Id,
    [property: JsonPropertyName("serverId")] string ServerId,
    [property: JsonPropertyName("bufferName")] string BufferName,
    [property: JsonPropertyName("msgid")] string? Msgid,
    [property: JsonPropertyName("timestampMs")] long TimestampMs,
    [property: JsonPropertyName("kind")] string Kind,
    [property: JsonPropertyName("senderNick")] string SenderNick,
    [property: JsonPropertyName("content")] string Content
);

public sealed record BufferHistoryQuery(
    [property: JsonPropertyName("serverId")] string ServerId,
    [property: JsonPropertyName("bufferName")] string BufferName,
    [property: JsonPropertyName("beforeTsMs")] long? BeforeTsMs = null,
    [property: JsonPropertyName("beforeId")] string? BeforeId = null,
    [property: JsonPropertyName("limit")] uint? Limit = 100
);

public sealed record BufferHistoryPage(
    [property: JsonPropertyName("serverId")] string ServerId,
    [property: JsonPropertyName("bufferName")] string BufferName,
    [property: JsonPropertyName("messages")] List<ChatMessage> Messages,
    [property: JsonPropertyName("hasMore")] bool HasMore
);

public sealed record RemoteStatusSnapshot(
    [property: JsonPropertyName("state")] string State,
    [property: JsonPropertyName("url")] string Url,
    [property: JsonPropertyName("rttMs")] ulong? RttMs,
    [property: JsonPropertyName("daemonVersion")] string? DaemonVersion,
    [property: JsonPropertyName("connectedClients")] uint? ConnectedClients,
    [property: JsonPropertyName("lastError")] string? LastError,
    [property: JsonPropertyName("tlsVerified")] bool? TlsVerified,
    [property: JsonPropertyName("observedFingerprint")] string? ObservedFingerprint,
    [property: JsonPropertyName("lastSyncMs")] long? LastSyncMs
);

public sealed record RemoteTestResult(
    [property: JsonPropertyName("ok")] bool Ok,
    [property: JsonPropertyName("error")] string? Error,
    [property: JsonPropertyName("daemonVersion")] string? DaemonVersion,
    [property: JsonPropertyName("rttMs")] ulong? RttMs,
    [property: JsonPropertyName("tlsVerified")] bool? TlsVerified,
    [property: JsonPropertyName("observedFingerprint")] string? ObservedFingerprint,
    [property: JsonPropertyName("serverCount")] nuint? ServerCount
);
