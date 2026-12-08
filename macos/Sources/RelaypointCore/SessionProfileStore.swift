import Foundation
import Security

public struct SessionProfile: Codable, Sendable, Equatable {
    public var mode: SessionMode
    public var remoteUrl: String
    public var verifyTls: Bool
    public var certFingerprintSha256: String
    public var allowInsecureWs: Bool
    public var clientName: String

    public init(
        mode: SessionMode = .local,
        remoteUrl: String = "",
        verifyTls: Bool = true,
        certFingerprintSha256: String = "",
        allowInsecureWs: Bool = false,
        clientName: String = Host.current().localizedName ?? "Relaypoint Mac"
    ) {
        self.mode = mode
        self.remoteUrl = remoteUrl
        self.verifyTls = verifyTls
        self.certFingerprintSha256 = certFingerprintSha256
        self.allowInsecureWs = allowInsecureWs
        self.clientName = clientName
    }
}

/// Persists client session mode (Local vs Remote) in `UserDefaults` and stores the
/// remote daemon bearer token in macOS Keychain (or in-memory for tests).
public final class SessionProfileStore: @unchecked Sendable {
    public static let shared = SessionProfileStore()

    private let defaults: UserDefaults
    private let defaultsKey: String
    private let useKeychain: Bool
    private let keychainService: String
    private let keychainAccount: String
    private let lock = NSLock()
    private var memoryToken: String?

    public init(
        defaults: UserDefaults = .standard,
        defaultsKey: String = "relaypoint.sessionProfile",
        useKeychain: Bool = true,
        keychainService: String = "com.relaypoint.irc.remote",
        keychainAccount: String = "daemon-auth-token"
    ) {
        self.defaults = defaults
        self.defaultsKey = defaultsKey
        self.useKeychain = useKeychain
        self.keychainService = keychainService
        self.keychainAccount = keychainAccount
    }

    public func loadProfile() -> SessionProfile {
        lock.lock()
        defer { lock.unlock() }
        guard let data = defaults.data(forKey: defaultsKey),
              let decoded = try? JSONDecoder().decode(SessionProfile.self, from: data)
        else {
            return SessionProfile()
        }
        return decoded
    }

    public func saveProfile(_ profile: SessionProfile) {
        lock.lock()
        defer { lock.unlock() }
        if let data = try? JSONEncoder().encode(profile) {
            defaults.set(data, forKey: defaultsKey)
        }
    }

    public func loadToken() -> String? {
        lock.lock()
        defer { lock.unlock() }
        if !useKeychain {
            return memoryToken
        }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: keychainAccount,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        guard status == errSecSuccess, let data = item as? Data else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }

    public func saveToken(_ token: String) {
        lock.lock()
        defer { lock.unlock() }
        if !useKeychain {
            memoryToken = token
            return
        }
        let data = Data(token.utf8)
        let matchQuery: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: keychainAccount,
        ]
        let attrsToUpdate: [String: Any] = [
            kSecValueData as String: data,
        ]
        let updateStatus = SecItemUpdate(matchQuery as CFDictionary, attrsToUpdate as CFDictionary)
        if updateStatus == errSecItemNotFound {
            var addQuery = matchQuery
            addQuery[kSecValueData as String] = data
            SecItemAdd(addQuery as CFDictionary, nil)
        }
    }

    public func deleteToken() {
        lock.lock()
        defer { lock.unlock() }
        if !useKeychain {
            memoryToken = nil
            return
        }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: keychainAccount,
        ]
        SecItemDelete(query as CFDictionary)
    }

    public func hasToken() -> Bool {
        guard let token = loadToken() else { return false }
        return !token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    public func buildRemoteConfig(from profile: SessionProfile, tokenOverride: String? = nil) -> RemoteConfig? {
        guard profile.mode == .remote else { return nil }
        let trimmedUrl = profile.remoteUrl.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedUrl.isEmpty else { return nil }
        let token = (tokenOverride ?? loadToken() ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let fp = profile.certFingerprintSha256.trimmingCharacters(in: .whitespacesAndNewlines)
        let name = profile.clientName.trimmingCharacters(in: .whitespacesAndNewlines)
        return RemoteConfig(
            url: trimmedUrl,
            authToken: token,
            verifyTls: profile.verifyTls,
            certFingerprintSha256: fp.isEmpty ? nil : fp,
            allowInsecureWs: profile.allowInsecureWs,
            clientName: name.isEmpty ? nil : name
        )
    }
}
