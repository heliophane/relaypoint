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
    @LocalState private var saslMechanism: SaslMechanism = .auto
    @LocalState private var saslUsername: String = ""
    @LocalState private var saslPassword: String = ""
    @LocalState private var autoConnect: Bool = true
    @LocalState private var autoJoinText: String = "#general"
    @LocalState private var isMock: Bool = false

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(existingConfig == nil ? "Add IRC Server" : "Edit Server")
                    .font(.headline)
                Spacer()
            }
            .padding()

            Divider()

            Form {
                Section("Server & Transport") {
                    TextField("Display Name", text: $name)
                    TextField("Host", text: $host)
                    TextField("Port", text: $port)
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

                Section("SASL Authentication") {
                    Picker("Mechanism", selection: $saslMechanism) {
                        ForEach(SaslMechanism.allCases) { mech in
                            Text(mech.displayName).tag(mech)
                        }
                    }
                    TextField("SASL Username", text: $saslUsername)
                    SecureField("SASL Password", text: $saslPassword)
                    TextField("Client TLS Cert PEM Path (for EXTERNAL)", text: $clientCertPath)
                    TextField("Client TLS Key PEM Path (for EXTERNAL)", text: $clientKeyPath)
                }
            }
            .formStyle(.grouped)

            Divider().opacity(0.45)

            HStack {
                Spacer()
                Button("Cancel") { dismiss() }
                    .liquidGlassButton()
                Button(existingConfig == nil ? "Add Server" : "Save") {
                    save()
                }
                .liquidGlassButton(prominent: true)
                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || (!isMock && host.trimmingCharacters(in: .whitespaces).isEmpty))
            }
            .padding()
        }
        .frame(width: 520, height: 600)
        .onAppear(perform: loadExisting)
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
        saslMechanism = cfg.saslMechanism
        saslUsername = cfg.saslUsername
        saslPassword = cfg.saslPassword
        autoConnect = cfg.autoConnect
        autoJoinText = cfg.autoJoin.joined(separator: ", ")
        isMock = cfg.isMock
    }

    private func save() {
        let channels = autoJoinText
            .split(separator: ",")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }

        let cfg = ServerConfig(
            id: existingConfig?.id ?? UUID().uuidString,
            name: name.trimmingCharacters(in: .whitespacesAndNewlines),
            host: isMock ? "loopback.relaypoint.local" : host.trimmingCharacters(in: .whitespacesAndNewlines),
            port: UInt16(port) ?? 6697,
            useTls: isMock ? false : useTls,
            verifyTls: isMock ? false : verifyTls,
            certFingerprintSha256: pinnedFingerprint.trimmingCharacters(in: .whitespaces).isEmpty ? nil : pinnedFingerprint.trimmingCharacters(in: .whitespaces),
            clientCertPath: clientCertPath.trimmingCharacters(in: .whitespaces).isEmpty ? nil : clientCertPath.trimmingCharacters(in: .whitespaces),
            clientKeyPath: clientKeyPath.trimmingCharacters(in: .whitespaces).isEmpty ? nil : clientKeyPath.trimmingCharacters(in: .whitespaces),
            nick: nick.trimmingCharacters(in: .whitespaces),
            altNick: altNick.trimmingCharacters(in: .whitespaces),
            username: username.trimmingCharacters(in: .whitespaces),
            realname: realname,
            saslMechanism: saslMechanism,
            saslUsername: saslUsername,
            saslPassword: saslPassword,
            autoConnect: autoConnect,
            autoJoin: channels,
            isMock: isMock
        )
        store.addOrUpdateServer(cfg, isNew: existingConfig == nil)
        dismiss()
    }
}
