import RelaypointCore
import SwiftUI

struct ServerConfigSheet: View {
    @Bindable var store: RelaypointStore
    let existingConfig: ServerConfig?

    @Environment(\.dismiss) private var dismiss

    @LocalState private var name: String = ""
    @LocalState private var host: String = ""
    @LocalState private var port: String = "6697"
    @LocalState private var useTls: Bool = true
    @LocalState private var verifyTls: Bool = true
    @LocalState private var pinnedFingerprint: String = ""
    @LocalState private var clientCertPath: String = ""
    @LocalState private var clientKeyPath: String = ""
    @LocalState private var nick: String = NSUserName()
    @LocalState private var altNick: String = "\(NSUserName())_"
    @LocalState private var username: String = NSUserName()
    @LocalState private var realname: String = "Relaypoint User"
    @LocalState private var authMethod: AuthMethod = .saslOrNickServ
    @LocalState private var saslMechanism: SaslMechanism = .auto
    @LocalState private var saslUsername: String = ""
    @LocalState private var saslPassword: String = ""
    @LocalState private var hasSaslPassword: Bool = false
    @LocalState private var clearSaslPassword: Bool = false
    @LocalState private var serverPassword: String = ""
    @LocalState private var hasServerPassword: Bool = false
    @LocalState private var clearServerPassword: Bool = false
    @LocalState private var nickservService: String = "NickServ"
    @LocalState private var autoConnect: Bool = true
    @LocalState private var autoJoinText: String = "#general"
    @LocalState private var isMock: Bool = false

    private enum NetworkPreset: String, CaseIterable, Identifiable {
        case libera = "Libera.Chat"
        case oftc = "OFTC"
        case bouncer = "Soju / ZNC Bouncer"
        case loopback = "Loopback Lab"

        var id: String { rawValue }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(existingConfig == nil ? "Add IRC Server" : "Edit Server & Authentication")
                    .font(.headline)
                Spacer()
                if isMock {
                    Label("Loopback Harness", systemImage: "flask.fill")
                        .font(.caption)
                        .foregroundStyle(.purple)
                }
            }
            .padding()

            Divider()

            Form {
                Section("Quick Presets") {
                    ScrollView(.horizontal, showsIndicators: false) {
                        LiquidGlassCluster(spacing: 8) {
                            HStack(spacing: 8) {
                                ForEach(NetworkPreset.allCases) { preset in
                                    Button(preset.rawValue) {
                                        applyPreset(preset)
                                    }
                                    .liquidGlassButton()
                                    .controlSize(.small)
                                }
                            }
                        }
                        .padding(.vertical, 2)
                    }
                }

                Section("Server & Transport") {
                    TextField("Display Name", text: $name)
                    TextField("Host", text: $host)
                        .disabled(isMock)
                    TextField("Port", text: $port)
                        .disabled(isMock)
                    Toggle("Mock Loopback Server (Offline Lab)", isOn: $isMock)
                    Toggle("Use TLS", isOn: $useTls)
                        .disabled(isMock)
                    Toggle("Verify TLS Certificate Chain", isOn: $verifyTls)
                        .disabled(!useTls || isMock)
                    TextField("Pinned SHA-256 Fingerprint (optional)", text: $pinnedFingerprint)
                        .disabled(!useTls || isMock)
                }

                Section("Identity & Channels") {
                    TextField("Nickname", text: $nick)
                    TextField("Alt Nick", text: $altNick)
                    TextField("Username", text: $username)
                    TextField("Realname", text: $realname)
                    TextField("Auto-Join Channels (comma separated)", text: $autoJoinText)
                    Toggle("Auto-Connect on Startup", isOn: $autoConnect)
                }

                Section {
                    Picker("Auth Strategy", selection: $authMethod) {
                        ForEach(AuthMethod.allCases) { method in
                            Text(method.displayName).tag(method)
                        }
                    }

                    if authMethod == .sasl || authMethod == .saslOrNickServ {
                        Picker("SASL Mechanism", selection: $saslMechanism) {
                            ForEach(SaslMechanism.allCases) { mech in
                                Text(mech.displayName).tag(mech)
                            }
                        }
                    }

                    if authMethod != .none {
                        TextField("Account / SASL Username (blank = Nick)", text: $saslUsername)

                        VStack(alignment: .leading, spacing: 6) {
                            HStack(spacing: 8) {
                                SecureField(
                                    hasSaslPassword && !clearSaslPassword
                                        ? "Enter new password to replace Keychain secret"
                                        : "Account / NickServ Password",
                                    text: $saslPassword
                                )
                                .onChange(of: saslPassword) { _, newValue in
                                    if !newValue.isEmpty {
                                        clearSaslPassword = false
                                    }
                                }

                                if hasSaslPassword && !clearSaslPassword {
                                    Label("Saved", systemImage: "key.fill")
                                        .font(.caption.weight(.medium))
                                        .foregroundStyle(.green)
                                    Button("Clear") {
                                        saslPassword = ""
                                        clearSaslPassword = true
                                    }
                                    .buttonStyle(.bordered)
                                    .controlSize(.small)
                                }
                            }
                            if clearSaslPassword {
                                Text("Account password will be removed from Keychain on save.")
                                    .font(.caption)
                                    .foregroundStyle(.orange)
                            }
                        }
                    }

                    if authMethod == .saslOrNickServ || authMethod == .nickServ {
                        TextField("NickServ Service Nick", text: $nickservService)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 8) {
                            SecureField(
                                hasServerPassword && !clearServerPassword
                                    ? "Enter new server PASS to replace Keychain secret"
                                    : "Server Password / Bouncer PASS (optional)",
                                text: $serverPassword
                            )
                            .onChange(of: serverPassword) { _, newValue in
                                if !newValue.isEmpty {
                                    clearServerPassword = false
                                }
                            }

                            if hasServerPassword && !clearServerPassword {
                                Label("Saved", systemImage: "key.fill")
                                    .font(.caption.weight(.medium))
                                    .foregroundStyle(.green)
                                Button("Clear") {
                                    serverPassword = ""
                                    clearServerPassword = true
                                }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                            }
                        }
                        if clearServerPassword {
                            Text("Server PASS will be removed from Keychain on save.")
                                .font(.caption)
                                .foregroundStyle(.orange)
                        }
                    }

                    if authMethod == .sasl || authMethod == .saslOrNickServ {
                        TextField("Client TLS Cert PEM Path (for EXTERNAL)", text: $clientCertPath)
                        TextField("Client TLS Key PEM Path (for EXTERNAL)", text: $clientKeyPath)
                        if store.sessionMode == .remote {
                            Text("In Remote mode, cert/key paths refer to files on the remote daemon server.")
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                        }
                    }
                } header: {
                    Text("Authentication & Credential Vault")
                } footer: {
                    Text("Passwords are stored in your OS Credential Vault (macOS Keychain for live servers; in-memory for Loopback Lab) and automatically redacted from snapshots and Raw IRC logs.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)

            Divider().opacity(0.45)

            LiquidGlassCluster(spacing: 8) {
                HStack(spacing: 8) {
                    Spacer()
                    Button("Cancel") { dismiss() }
                        .liquidGlassButton()
                    Button(existingConfig == nil ? "Add Server" : "Save") {
                        save(connectNow: false)
                    }
                    .liquidGlassButton()
                    .disabled(isSaveDisabled)
                    Button(existingConfig == nil ? "Add & Connect" : "Save & Connect") {
                        save(connectNow: true)
                    }
                    .liquidGlassButton(prominent: true)
                    .disabled(isSaveDisabled)
                }
            }
            .padding()
        }
        .frame(width: 540, height: 670)
        .onAppear(perform: loadExisting)
    }

    private var isSaveDisabled: Bool {
        name.trimmingCharacters(in: .whitespaces).isEmpty
            || (!isMock && host.trimmingCharacters(in: .whitespaces).isEmpty)
            || nick.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private func applyPreset(_ preset: NetworkPreset) {
        switch preset {
        case .libera:
            if existingConfig == nil || name.trimmingCharacters(in: .whitespaces).isEmpty {
                name = "Libera.Chat"
            }
            host = "irc.libera.chat"
            port = "6697"
            useTls = true
            verifyTls = true
            isMock = false
            authMethod = .saslOrNickServ
            saslMechanism = .auto
            nickservService = "NickServ"
            if existingConfig == nil && (autoJoinText == "#general" || autoJoinText.isEmpty) {
                autoJoinText = "#libera"
            }
        case .oftc:
            if existingConfig == nil || name.trimmingCharacters(in: .whitespaces).isEmpty {
                name = "OFTC"
            }
            host = "irc.oftc.net"
            port = "6697"
            useTls = true
            verifyTls = true
            isMock = false
            authMethod = .saslOrNickServ
            saslMechanism = .external
            nickservService = "NickServ"
            if existingConfig == nil && (autoJoinText == "#general" || autoJoinText.isEmpty) {
                autoJoinText = "#oftc"
            }
        case .bouncer:
            if existingConfig == nil || name.trimmingCharacters(in: .whitespaces).isEmpty {
                name = "IRC Bouncer"
            }
            if host.isEmpty {
                host = "bouncer.example.net"
            }
            port = "6697"
            useTls = true
            verifyTls = true
            isMock = false
            authMethod = .sasl
            saslMechanism = .plain
            nickservService = "NickServ"
        case .loopback:
            if existingConfig == nil || name.trimmingCharacters(in: .whitespaces).isEmpty {
                name = "Relaypoint Loopback Lab"
            }
            host = "loopback.relaypoint.local"
            port = "6697"
            useTls = false
            verifyTls = false
            isMock = true
            authMethod = .saslOrNickServ
            saslMechanism = .scramSha256
            if saslUsername.isEmpty {
                saslUsername = "demo"
            }
            if !hasSaslPassword && saslPassword.isEmpty {
                saslPassword = "relaypoint-demo"
            }
            nickservService = "NickServ"
            if existingConfig == nil {
                autoJoinText = "#relaypoint, #ircv3-lab"
            }
        }
    }

    private func loadExisting() {
        guard let cfg = existingConfig else { return }
        name = cfg.name
        host = cfg.host
        port = String(cfg.port)
        useTls = cfg.useTls
        verifyTls = cfg.verifyTls
        pinnedFingerprint = cfg.certFingerprintSha256 ?? ""
        clientCertPath = cfg.clientCertPath ?? ""
        clientKeyPath = cfg.clientKeyPath ?? ""
        nick = cfg.nick
        altNick = cfg.altNick
        username = cfg.username
        realname = cfg.realname
        authMethod = cfg.authMethod
        saslMechanism = cfg.saslMechanism
        saslUsername = cfg.saslUsername
        saslPassword = ""
        hasSaslPassword = cfg.hasSaslPassword
        clearSaslPassword = false
        serverPassword = ""
        hasServerPassword = cfg.hasServerPassword
        clearServerPassword = false
        nickservService = cfg.nickservService.isEmpty ? "NickServ" : cfg.nickservService
        autoConnect = cfg.autoConnect
        autoJoinText = cfg.autoJoin.joined(separator: ", ")
        isMock = cfg.isMock
    }

    private func save(connectNow: Bool) {
        let channels = autoJoinText
            .split(separator: ",")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        let trimmedService = nickservService.trimmingCharacters(in: .whitespacesAndNewlines)
        let rawHost = host.trimmingCharacters(in: .whitespacesAndNewlines)
        let strippedScheme: String = {
            let lower = rawHost.lowercased()
            if lower.hasPrefix("ircs://") {
                return String(rawHost.dropFirst(7))
            }
            if lower.hasPrefix("irc://") {
                return String(rawHost.dropFirst(6))
            }
            return rawHost
        }()
        let cleanHost = strippedScheme.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let cleanNick = nick.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanAltNick = altNick.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanUsername = username.trimmingCharacters(in: .whitespacesAndNewlines)

        let cfg = ServerConfig(
            id: existingConfig?.id ?? UUID().uuidString,
            name: name.trimmingCharacters(in: .whitespacesAndNewlines),
            host: isMock ? "loopback.relaypoint.local" : cleanHost,
            port: UInt16(port) ?? 6697,
            useTls: isMock ? false : useTls,
            verifyTls: isMock ? false : verifyTls,
            certFingerprintSha256: pinnedFingerprint.trimmingCharacters(in: .whitespaces).isEmpty ? nil : pinnedFingerprint.trimmingCharacters(in: .whitespaces),
            clientCertPath: clientCertPath.trimmingCharacters(in: .whitespaces).isEmpty ? nil : clientCertPath.trimmingCharacters(in: .whitespaces),
            clientKeyPath: clientKeyPath.trimmingCharacters(in: .whitespaces).isEmpty ? nil : clientKeyPath.trimmingCharacters(in: .whitespaces),
            nick: cleanNick,
            altNick: cleanAltNick.isEmpty ? "\(cleanNick)_" : cleanAltNick,
            username: cleanUsername.isEmpty ? cleanNick : cleanUsername,
            realname: realname,
            authMethod: authMethod,
            saslMechanism: saslMechanism,
            saslUsername: saslUsername.trimmingCharacters(in: .whitespaces),
            saslPassword: saslPassword,
            clearSaslPassword: clearSaslPassword,
            hasSaslPassword: hasSaslPassword,
            serverPassword: serverPassword,
            clearServerPassword: clearServerPassword,
            hasServerPassword: hasServerPassword,
            nickservService: trimmedService.isEmpty ? "NickServ" : trimmedService,
            autoConnect: autoConnect,
            autoJoin: channels,
            isMock: isMock
        )
        store.addOrUpdateServer(cfg, isNew: existingConfig == nil, connectNow: connectNow)
        dismiss()
    }
}
