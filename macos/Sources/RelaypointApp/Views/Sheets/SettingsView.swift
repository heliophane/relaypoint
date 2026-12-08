import AppKit
import RelaypointCore
import SwiftUI

struct SettingsView: View {
    @Bindable var store: RelaypointStore
    var onAddServer: () -> Void = {}
    var onEditServer: (ServerConfig) -> Void = { _ in }

    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    @LocalState private var draftPrefs: UserPreferences = UserPreferences()
    @LocalState private var draftMemberListVisible: Bool = true
    @LocalState private var highlightKeywordsText: String = ""

    @LocalState private var expandedGroups: Set<String> = ["interface", "chatting", "network"]

    // Remote daemon state
    @LocalState private var draftProfile: SessionProfile = SessionProfile()
    @LocalState private var tokenInput: String = ""
    @LocalState private var clearSavedToken: Bool = false
    @LocalState private var isTestingConnection: Bool = false
    @LocalState private var testResult: RemoteTestResult? = nil
    @LocalState private var sessionActionError: String? = nil
    @LocalState private var sessionActionSuccess: String? = nil
    @LocalState private var showMigrationHelp: Bool = false
    @LocalState private var copiedImportCmd: Bool = false
    @LocalState private var copiedDbPath: Bool = false

    private let outlineGroups: [(id: String, title: String, panes: [PreferencesPane])] = [
        ("interface", "Interface", [.textBox, .inputBox, .userList, .channelSwitch, .colors]),
        ("chatting", "Chatting", [.chatGeneral, .eventsSounds, .logging]),
        ("network", "Network", [.servers, .remoteDaemon]),
    ]

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                outlineSidebar
                    .frame(width: 186)

                detailContainer
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .padding(.horizontal, 14)
            .padding(.top, 14)
            .padding(.bottom, 10)

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            footerBar
        }
        .frame(width: 740, height: 550)
        .liquidWindowBackground(draftPrefs.glassStyle, reduceTransparency: reduceTransparency)
        .onAppear(perform: loadFromStore)
    }

    // MARK: - Left Hierarchical Outline View (Image 1)

    @ViewBuilder
    private var outlineSidebar: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(outlineGroups, id: \.id) { group in
                    let isExpanded = expandedGroups.contains(group.id)

                    Button {
                        withAnimation(.snappy(duration: 0.14)) {
                            if isExpanded {
                                expandedGroups.remove(group.id)
                            } else {
                                expandedGroups.insert(group.id)
                            }
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                                .font(.system(size: 8.5, weight: .bold))
                                .foregroundStyle(.secondary)
                                .frame(width: 10)
                            Text(group.title)
                                .font(.system(size: 12.5, weight: .semibold))
                                .foregroundStyle(.primary)
                            Spacer()
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)

                    if isExpanded {
                        ForEach(group.panes) { pane in
                            let selected = store.selectedPreferencesPane == pane
                            Button {
                                store.selectedPreferencesPane = pane
                            } label: {
                                HStack {
                                    Text(pane.title)
                                        .font(.system(size: 12.5, weight: selected ? .medium : .regular))
                                        .foregroundStyle(selected ? .white : .primary)
                                        .lineLimit(1)
                                    Spacer()
                                }
                                .padding(.leading, 24)
                                .padding(.trailing, 8)
                                .padding(.vertical, 4.5)
                                .background {
                                    if selected {
                                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                                            .fill(AquaAccent.activeTabGradient)
                                    }
                                }
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
            .padding(8)
        }
        .scrollContentBackground(.hidden)
        .liquidSoftScrollEdges([.top, .bottom])
        .liquidGlassPanel(
            cornerRadius: 14,
            glassStyle: draftPrefs.glassStyle,
            reduceTransparency: reduceTransparency
        )
    }

    // MARK: - Right Detail Pane

    @ViewBuilder
    private var detailContainer: some View {
        let cardFill = GlassSurfacePalette.insetCardFill(
            colorScheme: colorScheme,
            glassStyle: draftPrefs.glassStyle,
            reduceTransparency: reduceTransparency
        )
        let cardShape = RoundedRectangle(cornerRadius: 14, style: .continuous)

        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(store.selectedPreferencesPane.title)
                    .font(.system(size: 14, weight: .semibold))
                Spacer()
                if store.sessionMode == .remote {
                    Label("Remote Daemon Active", systemImage: "server.rack")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    activePaneContent
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollContentBackground(.hidden)
            .liquidSoftScrollEdges([.top, .bottom])
            .background(cardFill, in: cardShape)
            .clipShape(cardShape)
            .overlay {
                cardShape
                    .stroke(Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.10), lineWidth: 0.75)
            }
        }
    }

    @ViewBuilder
    private var activePaneContent: some View {
        switch store.selectedPreferencesPane {
        case .textBox:
            textBoxPane
        case .inputBox:
            inputBoxPane
        case .userList:
            userListPane
        case .channelSwitch:
            channelSwitchPane
        case .colors:
            colorsPane
        case .chatGeneral:
            chatGeneralPane
        case .eventsSounds:
            eventsSoundsPane
        case .logging:
            loggingPane
        case .servers:
            serversPane
        case .remoteDaemon:
            remoteDaemonPane
        }
    }

    // MARK: - Interface Panes

    @ViewBuilder
    private var textBoxPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("Font Family:", selection: $draftPrefs.fontStyle) {
                ForEach(TranscriptFontStyle.allCases) { style in
                    Text(style.label).tag(style)
                }
            }
            .pickerStyle(.menu)

            HStack {
                Text("Font Size:")
                Slider(value: $draftPrefs.fontSize, in: 10...18, step: 0.5)
                Text("\(String(format: "%.1f", draftPrefs.fontSize)) pt")
                    .font(.caption.monospacedDigit())
                    .frame(width: 48, alignment: .trailing)
            }

            Toggle("Compact line spacing", isOn: $draftPrefs.compactTypography)

            Divider()

            Toggle("Show timestamps", isOn: $draftPrefs.showTimestamps)

            Picker("Timestamp Format:", selection: $draftPrefs.timestampStyle) {
                ForEach(TimestampFormatStyle.allCases) { style in
                    Text(style.label).tag(style)
                }
            }
            .disabled(!draftPrefs.showTimestamps)

            Divider()

            Toggle("Colorize nicknames", isOn: $draftPrefs.coloredNicks)
            Toggle("Indent nicknames (two-column Aqua layout)", isOn: $draftPrefs.indentNicks)
            Toggle("Show vertical separator rule", isOn: $draftPrefs.showSeparatorLine)
                .disabled(!draftPrefs.indentNicks)
            Toggle("Show unread divider line when switching tabs", isOn: $draftPrefs.showUnreadMarker)

            HStack {
                Text("Nick Column Width:")
                Slider(value: $draftPrefs.nickColumnWidth, in: 130...280, step: 2)
                Text("\(Int(draftPrefs.nickColumnWidth)) pt")
                    .font(.caption.monospacedDigit())
                    .frame(width: 48, alignment: .trailing)
            }
            .disabled(!draftPrefs.indentNicks)

            transcriptPreviewCard
        }
    }

    @ViewBuilder
    private var inputBoxPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Toggle("Use transcript font & size in input field", isOn: $draftPrefs.inputUsesTranscriptFont)
            Toggle("Show nickname & Away button beside input box", isOn: $draftPrefs.showInputNickButton)
            Toggle("Show command history & quick-command chevron (▾)", isOn: $draftPrefs.showInputHistoryMenu)

            Divider()

            Picker("Nick Tab-Completion Suffix:", selection: $draftPrefs.nickCompletionSuffix) {
                Text("Colon and space (\": \")").tag(": ")
                Text("Comma and space (\", \")").tag(", ")
                Text("Space only (\" \")").tag(" ")
            }
            .pickerStyle(.radioGroup)

            Text("Press Tab inside the input field to complete channel nicks or /slash commands.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var userListPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Toggle("Show channel user list panel", isOn: $draftMemberListVisible)
            Divider()
            Toggle("Show Aqua privilege orbs (Op, Voice, HalfOp)", isOn: $draftPrefs.showUserlistOrbs)
            Toggle("Show raw mode prefix characters (@, +)", isOn: $draftPrefs.showUserlistPrefixes)
            Toggle("Colorize nicknames in user list", isOn: $draftPrefs.colorizeUserlistNicks)
            Divider()
            Toggle("Show bottom action buttons (Clear, Dialog, Ban, Kick, Op, DeOp)", isOn: $draftPrefs.showUserlistButtons)
            Toggle("Show Lagometer & server activity meters", isOn: $draftPrefs.showLagMeters)
        }
    }

    @ViewBuilder
    private var channelSwitchPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("Channel Switcher Layout:", selection: $draftPrefs.channelSwitcherStyle) {
                ForEach(ChannelSwitcherStyle.allCases) { style in
                    Text(style.label).tag(style)
                }
            }
            .pickerStyle(.radioGroup)

            Divider()

            Picker("Tab Bar Position:", selection: $draftPrefs.tabBarPosition) {
                ForEach(TabBarPosition.allCases) { pos in
                    Text(pos.label).tag(pos)
                }
            }
            .pickerStyle(.segmented)
            .frame(maxWidth: 260)
            .disabled(draftPrefs.channelSwitcherStyle == .sidebar)

            Toggle("Show close (×) buttons on channel & DM tabs", isOn: $draftPrefs.showTabCloseButtons)
                .disabled(draftPrefs.channelSwitcherStyle == .sidebar)
            Toggle("Show unread & mention counts on tabs", isOn: $draftPrefs.showTabUnreadCounts)
                .disabled(draftPrefs.channelSwitcherStyle == .sidebar)

            Divider()

            Toggle("Show classic Channel Mode bar (T N S I P M B L K)", isOn: $draftPrefs.showModeBar)
        }
    }

    @ViewBuilder
    private var colorsPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("Appearance:", selection: $draftPrefs.theme) {
                ForEach(ThemePreference.allCases) { theme in
                    Text(theme.label).tag(theme)
                }
            }
            .pickerStyle(.segmented)
            .frame(maxWidth: 320)

            VStack(alignment: .leading, spacing: 5) {
                Picker("Window Material:", selection: $draftPrefs.glassStyle) {
                    ForEach(WindowGlassStyle.allCases) { style in
                        Text(style.label).tag(style)
                    }
                }
                .pickerStyle(.segmented)
                .frame(maxWidth: 360)

                Text("Liquid Glass and Clear Glass adapt to macOS wallpaper translucency and respect Reduce Transparency.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Picker("Transcript Event Palette:", selection: $draftPrefs.colorPalette) {
                ForEach(AquaColorPalette.allCases) { pal in
                    Text(pal.label).tag(pal)
                }
            }
            .pickerStyle(.radioGroup)

            Divider()

            Text("Live Transcript Preview")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)

            transcriptPreviewCard
        }
    }

    @ViewBuilder
    private var transcriptPreviewCard: some View {
        let previewFont: Font = {
            let sz = CGFloat(min(max(draftPrefs.fontSize, 10), 18))
            switch draftPrefs.fontStyle {
            case .monospace: return .custom("Menlo", size: sz)
            case .sfMono: return .system(size: sz, design: .monospaced)
            case .system: return .system(size: sz + 0.5)
            }
        }()

        VStack(alignment: .leading, spacing: 3) {
            previewLine(
                nick: "*",
                nickColor: IrcEventPalette.joinColor(colorScheme, palette: draftPrefs.colorPalette),
                body: "alice (~alice@verified/alice) has joined #relaypoint",
                bodyColor: IrcEventPalette.joinColor(colorScheme, palette: draftPrefs.colorPalette),
                font: previewFont
            )
            previewLine(
                nick: "alice",
                nickColor: draftPrefs.coloredNicks
                    ? NickColor.color(for: "alice", colorScheme: colorScheme)
                    : Color(nsColor: IrcEventPalette.nsClassicNickColor(isDark: colorScheme == .dark, palette: draftPrefs.colorPalette)),
                body: "Welcome to modern XChat Aqua!",
                bodyColor: .primary,
                font: previewFont
            )
            previewLine(
                nick: "*",
                nickColor: IrcEventPalette.modeTopicColor(colorScheme, palette: draftPrefs.colorPalette),
                body: "Y-wing sets mode +nt on #relaypoint",
                bodyColor: IrcEventPalette.modeTopicColor(colorScheme, palette: draftPrefs.colorPalette),
                font: previewFont
            )
            previewLine(
                nick: "bob",
                nickColor: draftPrefs.coloredNicks
                    ? NickColor.color(for: "bob", colorScheme: colorScheme)
                    : Color(nsColor: IrcEventPalette.nsClassicNickColor(isDark: colorScheme == .dark, palette: draftPrefs.colorPalette)),
                body: "Mention highlight preview!",
                bodyColor: .primary,
                font: previewFont,
                isHighlight: true
            )
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            GlassSurfacePalette.insetCardFill(
                colorScheme: colorScheme,
                glassStyle: draftPrefs.glassStyle,
                reduceTransparency: reduceTransparency
            ),
            in: RoundedRectangle(cornerRadius: 9, style: .continuous)
        )
        .overlay {
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .stroke(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.11), lineWidth: 0.75)
        }
    }

    @ViewBuilder
    private func previewLine(
        nick: String,
        nickColor: Color,
        body: String,
        bodyColor: Color,
        font: Font,
        isHighlight: Bool = false
    ) -> some View {
        HStack(spacing: 0) {
            if draftPrefs.showTimestamps {
                Text("[20:18]")
                    .font(font)
                    .foregroundStyle(.tertiary)
                    .padding(.trailing, 6)
            }
            if draftPrefs.indentNicks {
                Text(nick)
                    .font(font)
                    .foregroundStyle(nickColor)
                    .frame(width: 56, alignment: .trailing)
                    .padding(.trailing, 8)
                if draftPrefs.showSeparatorLine {
                    Rectangle()
                        .fill(IrcEventPalette.dividerColor(colorScheme))
                        .frame(width: 1, height: 15)
                        .padding(.trailing, 8)
                }
            } else {
                Text(nick == "*" ? "* " : "<\(nick)> ")
                    .font(font)
                    .foregroundStyle(nickColor)
            }
            Text(body)
                .font(font)
                .foregroundStyle(bodyColor)
                .lineLimit(1)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 4)
        .padding(.vertical, 1)
        .background(
            isHighlight
                ? IrcEventPalette.highlightBackground(colorScheme, palette: draftPrefs.colorPalette)
                : Color.clear,
            in: RoundedRectangle(cornerRadius: 3, style: .continuous)
        )
    }

    // MARK: - Chatting Panes

    @ViewBuilder
    private var chatGeneralPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Toggle("Show JOIN / PART / QUIT events in transcript", isOn: $draftPrefs.showJoinPartQuit)

            Divider()

            VStack(alignment: .leading, spacing: 5) {
                Text("Highlight Keywords (comma separated):")
                    .font(.callout.weight(.medium))
                TextField("nick, deploy, urgent…", text: $highlightKeywordsText)
                    .textFieldStyle(.roundedBorder)
                Text("Your active nickname is always highlighted automatically.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Divider()

            VStack(alignment: .leading, spacing: 5) {
                Text("Default Quit Message:")
                    .font(.callout.weight(.medium))
                TextField("Relaypoint IRC", text: $draftPrefs.defaultQuitMessage)
                    .textFieldStyle(.roundedBorder)
            }
        }
    }

    @ViewBuilder
    private var eventsSoundsPane: some View {
        VStack(alignment: .leading, spacing: 10) {
            Toggle("Enable desktop alerts, sounds, and Dock notifications", isOn: $draftPrefs.enableNotifications)

            // Classic XChat Aqua Events/Sounds Table (Image 1)
            VStack(spacing: 0) {
                HStack(spacing: 8) {
                    Text("Event")
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Text("Sound file")
                        .frame(width: 148, alignment: .leading)
                    Text("N")
                        .frame(width: 24, alignment: .center)
                    Text("B")
                        .frame(width: 24, alignment: .center)
                    Text("S")
                        .frame(width: 24, alignment: .center)
                }
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(Color.primary.opacity(colorScheme == .dark ? 0.06 : 0.04))

                Divider()

                ForEach($draftPrefs.eventAlerts) { $rule in
                    HStack(spacing: 8) {
                        Text(rule.kind.label)
                            .font(.callout)
                            .frame(maxWidth: .infinity, alignment: .leading)

                        Picker("", selection: $rule.soundName) {
                            ForEach(NotificationService.availableSystemSounds, id: \.self) { sound in
                                Text(sound).tag(sound)
                            }
                        }
                        .labelsHidden()
                        .controlSize(.small)
                        .frame(width: 148)
                        .onChange(of: rule.soundName) { _, newValue in
                            if newValue != "<none>" {
                                NotificationService.shared.playSound(named: newValue)
                            }
                        }

                        Toggle("", isOn: $rule.showNotification)
                            .labelsHidden()
                            .frame(width: 24)

                        Toggle("", isOn: $rule.bounceDock)
                            .labelsHidden()
                            .frame(width: 24)

                        Toggle("", isOn: $rule.showDockBadge)
                            .labelsHidden()
                            .frame(width: 24)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)

                    Divider()
                }
            }
            .background(
                GlassSurfacePalette.insetCardFill(
                    colorScheme: colorScheme,
                    glassStyle: draftPrefs.glassStyle,
                    reduceTransparency: reduceTransparency
                )
            )
            .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .stroke(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.12), lineWidth: 0.75)
            }
            .disabled(!draftPrefs.enableNotifications)
            .opacity(draftPrefs.enableNotifications ? 1.0 : 0.55)

            HStack(alignment: .top, spacing: 20) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("N = Show macOS Notification")
                    Text("B = Bounce the Dock icon")
                    Text("S = Show count badge in the Dock")
                }
                .font(.caption)
                .foregroundStyle(.secondary)

                Spacer()

                VStack(alignment: .leading, spacing: 6) {
                    Picker("", selection: $draftPrefs.alertsOnlyWhenInactive) {
                        Text("Perform when Relaypoint is not in front").tag(true)
                        Text("Perform always").tag(false)
                    }
                    .labelsHidden()
                    .pickerStyle(.radioGroup)

                    Toggle("Bounce Continuously", isOn: $draftPrefs.bounceDockContinuously)
                }
                .font(.caption)
                .disabled(!draftPrefs.enableNotifications)
            }
            .padding(.top, 2)
        }
    }

    @ViewBuilder
    private var loggingPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("SQLite WAL + FTS5 Persistent History")
                .font(.callout.weight(.semibold))
            Text("Relaypoint automatically indexes all channels, DMs, and highlights in SQLite FTS5 for instant full-text search (⌘F) and scrollback pagination.")
                .font(.caption)
                .foregroundStyle(.secondary)

            VStack(alignment: .leading, spacing: 6) {
                Text("Local Database Path:")
                    .font(.caption.weight(.medium))
                Text(RelaypointStore.defaultDatabasePath())
                    .font(.caption.monospaced())
                    .textSelection(.enabled)
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(
                        GlassSurfacePalette.insetCardFill(
                            colorScheme: colorScheme,
                            glassStyle: draftPrefs.glassStyle,
                            reduceTransparency: reduceTransparency
                        ),
                        in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                    )
                    .overlay {
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .stroke(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.11), lineWidth: 0.75)
                    }

                HStack(spacing: 8) {
                    Button(copiedDbPath ? "Copied" : "Copy Path") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(RelaypointStore.defaultDatabasePath(), forType: .string)
                        copiedDbPath = true
                    }
                    .controlSize(.small)

                    Button("Reveal in Finder") {
                        let url = URL(fileURLWithPath: RelaypointStore.defaultDatabasePath())
                        NSWorkspace.shared.activateFileViewerSelecting([url])
                    }
                    .controlSize(.small)
                }
            }

            if store.sessionMode == .remote {
                Divider()
                Label("Currently connected to Remote Daemon — active message history lives on the remote relaypointd host.", systemImage: "server.rack")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }

    // MARK: - Network Panes

    @ViewBuilder
    private var serversPane: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Configured IRC Networks")
                    .font(.callout.weight(.semibold))
                Spacer()
                Button("Add Server…") {
                    onAddServer()
                }
                .liquidGlassButton(prominent: true)
                .controlSize(.small)
            }

            VStack(spacing: 0) {
                ForEach(store.servers) { srv in
                    HStack(spacing: 8) {
                        AquaConnectionOrb(phase: srv.phase, size: 8)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(srv.config.name)
                                .font(.callout.weight(.medium))
                            Text("\(srv.config.host):\(srv.config.port) · Nick: \(srv.currentNick) · \(srv.config.authMethod.displayName)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()

                        if srv.phase == .disconnected || srv.phase == .error {
                            Button("Connect") { store.connectServer(srv.config.id) }
                                .controlSize(.small)
                        } else {
                            Button("Disconnect") { store.disconnectServer(srv.config.id) }
                                .controlSize(.small)
                        }

                        Button("Edit…") {
                            onEditServer(srv.config)
                        }
                        .controlSize(.small)

                        Button("Remove", role: .destructive) {
                            store.removeServer(srv.config.id)
                        }
                        .controlSize(.small)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 8)

                    if srv.config.id != store.servers.last?.config.id {
                        Divider()
                    }
                }
            }
            .background(
                GlassSurfacePalette.insetCardFill(
                    colorScheme: colorScheme,
                    glassStyle: draftPrefs.glassStyle,
                    reduceTransparency: reduceTransparency
                )
            )
            .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .stroke(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.12), lineWidth: 0.75)
            }
        }
    }

    @ViewBuilder
    private var remoteDaemonPane: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("Session Mode:", selection: $draftProfile.mode) {
                ForEach(SessionMode.allCases) { mode in
                    Text(mode.label).tag(mode)
                }
            }

            if draftProfile.mode == .remote {
                VStack(alignment: .leading, spacing: 8) {
                    TextField("Daemon WebSocket URL", text: $draftProfile.remoteUrl, prompt: Text("wss://ircbox.tailnet.ts.net:8443/v1/ws"))
                        .textFieldStyle(.roundedBorder)
                    TextField("Client Name", text: $draftProfile.clientName)
                        .textFieldStyle(.roundedBorder)

                    HStack(spacing: 8) {
                        SecureField(
                            store.hasSavedRemoteToken && !clearSavedToken
                                ? "Enter new bearer token to replace Keychain secret"
                                : "Bearer Token (from relaypointd init)",
                            text: $tokenInput
                        )
                        .textFieldStyle(.roundedBorder)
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

                    Toggle("Verify TLS Certificate Chain", isOn: $draftProfile.verifyTls)
                    TextField(
                        "Pinned TLS SHA-256 Fingerprint (optional)",
                        text: $draftProfile.certFingerprintSha256,
                        prompt: Text("AA:BB:CC:...")
                    )
                    .textFieldStyle(.roundedBorder)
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
                }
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

            Text("Local mode runs IRC directly on this Mac. Remote mode connects over Tailscale to a 24/7 `relaypointd` server with shared persistent chat history. Your local database is kept intact if you switch back.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    // MARK: - Footer (Apply / Cancel / OK matching Image 1)

    @ViewBuilder
    private var footerBar: some View {
        LiquidGlassCluster(spacing: 8) {
            HStack(spacing: 8) {
                Button("Reset Defaults") {
                    draftPrefs = UserPreferences()
                    draftMemberListVisible = true
                    highlightKeywordsText = ""
                }
                .liquidGlassButton()

                Spacer()

                Button("Apply") {
                    commitDraftPreferences()
                }
                .liquidGlassButton()

                Button("Cancel") {
                    dismiss()
                }
                .liquidGlassButton()
                .keyboardShortcut(.cancelAction)

                Button("OK") {
                    commitDraftPreferences()
                    dismiss()
                }
                .liquidGlassButton(prominent: true)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }

    // MARK: - Actions & Sync

    private func loadFromStore() {
        draftPrefs = store.preferences
        draftMemberListVisible = store.isMemberListVisible
        highlightKeywordsText = store.preferences.highlightKeywords.joined(separator: ", ")
        draftProfile = store.sessionProfile
        tokenInput = ""
        clearSavedToken = false
        testResult = nil
        sessionActionError = nil
        sessionActionSuccess = nil
    }

    private func commitDraftPreferences() {
        let parsedKeywords = highlightKeywordsText
            .split(separator: ",")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        var updated = draftPrefs
        updated.highlightKeywords = parsedKeywords
        store.preferences = updated
        store.isMemberListVisible = draftMemberListVisible
        store.setHighlightKeywords(parsedKeywords)
        store.savePreferences()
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
