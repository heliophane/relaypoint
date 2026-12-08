import AppKit
import RelaypointCore
import SwiftUI

struct SettingsView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.dismiss) private var dismiss

    @LocalState private var highlightKeywordsText: String = ""
    @LocalState private var draftProfile: SessionProfile = SessionProfile()
    @LocalState private var tokenInput: String = ""
    @LocalState private var clearSavedToken: Bool = false
    @LocalState private var isTestingConnection: Bool = false
    @LocalState private var testResult: RemoteTestResult? = nil
    @LocalState private var sessionActionError: String? = nil
    @LocalState private var sessionActionSuccess: String? = nil
    @LocalState private var showMigrationHelp: Bool = false
    @LocalState private var copiedImportCmd: Bool = false

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Label("Relaypoint Settings", systemImage: "slider.horizontal.3")
                    .font(.headline)
                Spacer()
                if store.sessionMode == .remote {
                    Label("Remote Session Active", systemImage: "server.rack")
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                }
            }
            .padding()

            Divider().opacity(0.45)

            Form {
                Section {
                    Picker("Mode", selection: $draftProfile.mode) {
                        ForEach(SessionMode.allCases) { mode in
                            Text(mode.label).tag(mode)
                        }
                    }

                    if draftProfile.mode == .remote {
                        TextField("Daemon WebSocket URL", text: $draftProfile.remoteUrl, prompt: Text("wss://ircbox.tailnet.ts.net:8443/v1/ws"))
                        TextField("Client Name", text: $draftProfile.clientName)

                        VStack(alignment: .leading, spacing: 6) {
                            HStack(spacing: 8) {
                                SecureField(
                                    store.hasSavedRemoteToken && !clearSavedToken
                                        ? "Enter new bearer token to replace Keychain secret"
                                        : "Bearer Token (from relaypointd init)",
                                    text: $tokenInput
                                )
                                .onChange(of: tokenInput) { _, newValue in
                                    if !newValue.isEmpty {
                                        clearSavedToken = false
                                    }
                                }

                                if store.hasSavedRemoteToken && !clearSavedToken {
                                    Label("Keychain", systemImage: "key.fill")
                                        .font(.caption.weight(.medium))
                                        .foregroundStyle(.green)
                                    Button("Clear") {
                                        tokenInput = ""
                                        clearSavedToken = true
                                    }
                                    .buttonStyle(.bordered)
                                    .controlSize(.small)
                                }
                            }
                            if clearSavedToken {
                                Text("Saved remote bearer token will be removed from Keychain on apply.")
                                    .font(.caption)
                                    .foregroundStyle(.orange)
                            }
                        }

                        Toggle("Verify TLS Certificate Chain", isOn: $draftProfile.verifyTls)
                        TextField(
                            "Pinned TLS SHA-256 Fingerprint (optional)",
                            text: $draftProfile.certFingerprintSha256,
                            prompt: Text("AA:BB:CC:...")
                        )
                        Toggle("Allow plain ws:// outside Tailscale / localhost", isOn: $draftProfile.allowInsecureWs)

                        HStack(spacing: 10) {
                            Button {
                                runConnectionTest()
                            } label: {
                                if isTestingConnection {
                                    ProgressView()
                                        .controlSize(.small)
                                } else {
                                    Label("Test Connection", systemImage: "bolt.horizontal.circle")
                                }
                            }
                            .liquidGlassButton()
                            .disabled(isTestingConnection || draftProfile.remoteUrl.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)

                            Button("Apply & Switch to Remote") {
                                applySessionChange()
                            }
                            .liquidGlassButton(prominent: true)
                            .disabled(draftProfile.remoteUrl.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        }

                        if let test = testResult {
                            VStack(alignment: .leading, spacing: 4) {
                                if test.ok {
                                    let rttStr = test.rttMs.map { "\($0) ms" } ?? "ok"
                                    let verStr = test.daemonVersion ?? "unknown"
                                    let srvStr = test.serverCount.map { "\($0) server(s)" } ?? ""
                                    Label("Connected · relaypointd v\(verStr) · RTT \(rttStr) · \(srvStr)", systemImage: "checkmark.circle.fill")
                                        .font(.caption.weight(.medium))
                                        .foregroundStyle(.green)
                                } else {
                                    Label(test.error ?? "Connection test failed", systemImage: "xmark.octagon.fill")
                                        .font(.caption)
                                        .foregroundStyle(.red)
                                }
                                if let fp = test.observedFingerprint {
                                    HStack(spacing: 8) {
                                        Text("Observed SHA-256: \(fp)")
                                            .font(.caption2.monospaced())
                                            .foregroundStyle(.secondary)
                                            .lineLimit(1)
                                            .truncationMode(.middle)
                                        if !test.ok && draftProfile.certFingerprintSha256.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                            Button("Pin Fingerprint") {
                                                draftProfile.certFingerprintSha256 = fp
                                                draftProfile.verifyTls = false
                                            }
                                            .buttonStyle(.bordered)
                                            .controlSize(.mini)
                                        }
                                    }
                                }
                            }
                            .padding(.vertical, 4)
                        }

                        DisclosureGroup("Migrating Local History to Debian Server", isExpanded: $showMigrationHelp) {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("Local DB path: \(RelaypointStore.defaultDatabasePath())")
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(.secondary)
                                    .textSelection(.enabled)
                                HStack(spacing: 8) {
                                    Text("relaypointd import-db --source /tmp/local-relaypoint.db")
                                        .font(.caption2.monospaced())
                                        .foregroundStyle(.primary)
                                        .textSelection(.enabled)
                                    Spacer()
                                    Button(copiedImportCmd ? "Copied" : "Copy") {
                                        NSPasteboard.general.clearContents()
                                        NSPasteboard.general.setString(
                                            "relaypointd import-db --source /tmp/local-relaypoint.db",
                                            forType: .string
                                        )
                                        copiedImportCmd = true
                                    }
                                    .buttonStyle(.bordered)
                                    .controlSize(.mini)
                                }
                            }
                            .padding(.top, 4)
                        }
                        .font(.caption)
                    } else if store.sessionMode != .local {
                        Button("Switch Back to Local Mode (This Mac)") {
                            applySessionChange()
                        }
                        .liquidGlassButton(prominent: true)
                    }

                    if let err = sessionActionError {
                        Label(err, systemImage: "exclamationmark.triangle.fill")
                            .font(.caption)
                            .foregroundStyle(.red)
                    }
                    if let okMsg = sessionActionSuccess {
                        Label(okMsg, systemImage: "checkmark.circle")
                            .font(.caption)
                            .foregroundStyle(.green)
                    }
                } header: {
                    Text("Session Mode (Optional Remote Daemon)")
                } footer: {
                    Text("Local mode runs IRC directly on this Mac. Remote mode connects over Tailscale to a 24/7 `relaypointd` server with shared persistent chat history. Your local database is kept intact if you switch back.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }

                Section("Appearance & Typography") {
                    Picker("Color Scheme", selection: $store.preferences.theme) {
                        ForEach(ThemePreference.allCases) { theme in
                            Text(theme.label).tag(theme)
                        }
                    }
                    Picker("Transcript Font", selection: $store.preferences.fontStyle) {
                        ForEach(TranscriptFontStyle.allCases) { style in
                            Text(style.label).tag(style)
                        }
                    }
                    Toggle("Compact IRC-friendly Spacing", isOn: $store.preferences.compactTypography)
                    Picker("Timestamp Format", selection: $store.preferences.timestampStyle) {
                        ForEach(TimestampFormatStyle.allCases) { style in
                            Text(style.label).tag(style)
                        }
                    }
                }

                Section("Timeline & Notifications") {
                    Toggle("Show JOIN / PART / QUIT events", isOn: $store.preferences.showJoinPartQuit)
                    Toggle("Native Desktop Notifications (mentions & DMs)", isOn: $store.preferences.enableNotifications)
                    TextField("Highlight Keywords (comma separated)", text: $highlightKeywordsText)
                        .onChange(of: highlightKeywordsText) { _, newValue in
                            let parsed = newValue
                                .split(separator: ",")
                                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                                .filter { !$0.isEmpty }
                            if parsed != store.preferences.highlightKeywords {
                                store.preferences.highlightKeywords = parsed
                            }
                        }
                }
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)

            Divider().opacity(0.45)

            HStack {
                Spacer()
                Button("Done") {
                    store.savePreferences()
                    dismiss()
                }
                .liquidGlassButton(prominent: true)
            }
            .padding()
        }
        .frame(width: 560, height: 610)
        .onAppear {
            highlightKeywordsText = store.preferences.highlightKeywords.joined(separator: ", ")
            draftProfile = store.sessionProfile
            tokenInput = ""
            clearSavedToken = false
            testResult = nil
            sessionActionError = nil
            sessionActionSuccess = nil
        }
        .onChange(of: store.preferences) { _, _ in
            store.savePreferences()
        }
    }

    private func runConnectionTest() {
        sessionActionError = nil
        sessionActionSuccess = nil
        let tokenArg: String? = clearSavedToken ? "" : (tokenInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : tokenInput)
        guard let cfg = store.buildRemoteConfigForTest(profile: draftProfile, tokenOverride: tokenArg) else {
            sessionActionError = "Enter a valid daemon WebSocket URL."
            return
        }
        isTestingConnection = true
        testResult = nil
        Task {
            let result = await store.testRemoteConnection(cfg)
            isTestingConnection = false
            testResult = result
        }
    }

    private func applySessionChange() {
        sessionActionError = nil
        sessionActionSuccess = nil
        do {
            try store.switchSession(
                profile: draftProfile,
                authToken: tokenInput,
                clearAuthToken: clearSavedToken
            )
            tokenInput = ""
            clearSavedToken = false
            sessionActionSuccess = draftProfile.mode == .remote
                ? "Switched to remote daemon session."
                : "Switched to local standalone session."
        } catch {
            sessionActionError = error.localizedDescription
        }
    }
}
