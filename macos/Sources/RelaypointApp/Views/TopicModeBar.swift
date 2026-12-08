import RelaypointCore
import SwiftUI

struct TopicModeBar: View {
    @Bindable var store: RelaypointStore
    let onEditServer: (ServerConfig) -> Void

    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var isEditingTopic: Bool = false
    @LocalState private var topicDraft: String = ""
    @LocalState private var showLimitPopover: Bool = false
    @LocalState private var limitDraft: String = "50"
    @LocalState private var showKeyPopover: Bool = false
    @LocalState private var keyDraft: String = ""

    private let toggleableFlags: [(Character, String)] = [
        ("t", "Topic Lock (+t)"),
        ("n", "No External Messages (+n)"),
        ("s", "Secret (+s)"),
        ("i", "Invite Only (+i)"),
        ("p", "Private (+p)"),
        ("m", "Moderated (+m)"),
    ]

    var body: some View {
        let buffer = store.selectedBuffer
        let server = store.selectedServer

        HStack(spacing: 8) {
            if let buffer, buffer.kind == .channel {
                channelTopicArea(buffer)
                if store.preferences.showModeBar {
                    classicModeStrip(buffer)
                }
            } else if let buffer, buffer.kind == .directMessage, let srv = server {
                directMessageHeader(buffer, server: srv)
            } else if let srv = server {
                serverConsoleHeader(srv)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(Color.primary.opacity(colorScheme == .dark ? 0.03 : 0.02))
        .onChange(of: store.selectedBuffer?.id) { _, _ in
            isEditingTopic = false
            topicDraft = store.selectedBuffer?.topic ?? ""
            showLimitPopover = false
            showKeyPopover = false
        }
    }

    @ViewBuilder
    private func channelTopicArea(_ buffer: BufferSnapshot) -> some View {
        if isEditingTopic {
            HStack(spacing: 6) {
                TextField("Set channel topic…", text: $topicDraft)
                    .textFieldStyle(.plain)
                    .font(.callout)
                    .onSubmit {
                        store.setTopic(topicDraft)
                        isEditingTopic = false
                    }
                    .onKeyPress(.escape) {
                        isEditingTopic = false
                        return .handled
                    }

                Button("Set") {
                    store.setTopic(topicDraft)
                    isEditingTopic = false
                }
                .buttonStyle(AquaBevelButtonStyle())
                .font(.caption.weight(.medium))
                .fixedSize(horizontal: true, vertical: false)

                Button("Cancel") {
                    isEditingTopic = false
                }
                .buttonStyle(AquaBevelButtonStyle())
                .font(.caption)
                .fixedSize(horizontal: true, vertical: false)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 3.5)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.05),
                in: RoundedRectangle(cornerRadius: 7, style: .continuous)
            )
            .overlay {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .stroke(Color.accentColor.opacity(0.60), lineWidth: 1)
            }
        } else {
            let topicText = buffer.topic?.isEmpty == false ? (buffer.topic ?? "") : "No topic set"
            let helpText: String = {
                if let t = buffer.topic, !t.isEmpty {
                    if let by = buffer.topicSetBy, !by.isEmpty {
                        return "\(t)\nSet by \(by) — double-click to edit"
                    }
                    return "\(t)\nDouble-click to edit"
                }
                return "Double-click to set channel topic"
            }()

            HStack(spacing: 6) {
                Text(topicText)
                    .font(.system(size: 12))
                    .foregroundStyle(buffer.topic?.isEmpty == false ? .primary : .tertiary)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: 0)
            }
            .padding(.vertical, 2)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
            .onTapGesture(count: 2) {
                topicDraft = buffer.topic ?? ""
                isEditingTopic = true
            }
            .help(helpText)
        }
    }

    @ViewBuilder
    private func classicModeStrip(_ buffer: BufferSnapshot) -> some View {
        HStack(spacing: 2) {
            ForEach(toggleableFlags, id: \.0) { flag, tooltip in
                let isActive = buffer.channelModes.contains(flag)
                modeSegmentButton(
                    label: String(flag).uppercased(),
                    isActive: isActive,
                    tooltip: tooltip
                ) {
                    store.toggleChannelMode(flag)
                }
                modeSegmentDivider
            }

            // B: Request Channel Ban List (+b)
            modeSegmentButton(
                label: "B",
                isActive: false,
                tooltip: "Request Channel Ban List (+b)"
            ) {
                store.requestBanList()
            }

            modeSegmentDivider

            // L: User Limit (+l / -l)
            modeSegmentButton(
                label: "L",
                isActive: buffer.channelModes.contains("l"),
                tooltip: "Channel User Limit (+l)"
            ) {
                showLimitPopover = true
            }
            .popover(isPresented: $showLimitPopover, arrowEdge: .bottom) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("User Limit (+l)")
                        .font(.caption.bold())
                    HStack(spacing: 6) {
                        TextField("Max users", text: $limitDraft)
                            .textFieldStyle(.roundedBorder)
                            .frame(width: 84)
                            .onSubmit {
                                applyLimit()
                            }
                        Button("Set") {
                            applyLimit()
                        }
                        .liquidGlassButton(prominent: true)
                        .controlSize(.small)
                        if buffer.channelModes.contains("l") {
                            Button("Remove (-l)") {
                                store.setChannelLimit(nil)
                                showLimitPopover = false
                            }
                            .controlSize(.small)
                        }
                    }
                }
                .padding(12)
            }

            modeSegmentDivider

            // K: Channel Key (+k / -k)
            modeSegmentButton(
                label: "K",
                isActive: buffer.channelModes.contains("k"),
                tooltip: "Channel Key / Password (+k)"
            ) {
                keyDraft = ""
                showKeyPopover = true
            }
            .popover(isPresented: $showKeyPopover, arrowEdge: .bottom) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("Channel Key (+k)")
                        .font(.caption.bold())
                    HStack(spacing: 6) {
                        SecureField("Key", text: $keyDraft)
                            .textFieldStyle(.roundedBorder)
                            .frame(width: 120)
                            .onSubmit {
                                applyKey()
                            }
                        Button("Set") {
                            applyKey()
                        }
                        .liquidGlassButton(prominent: true)
                        .controlSize(.small)
                        if buffer.channelModes.contains("k") {
                            Button("Remove (-k)") {
                                store.setChannelKey(nil)
                                showKeyPopover = false
                            }
                            .controlSize(.small)
                        }
                    }
                }
                .padding(12)
            }
        }
        .padding(.horizontal, 5)
        .padding(.vertical, 2)
        .background(
            Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.05),
            in: Capsule()
        )
        .overlay {
            Capsule()
                .stroke(Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.08), lineWidth: 0.75)
        }
        .fixedSize(horizontal: true, vertical: false)
    }

    @ViewBuilder
    private func modeSegmentButton(
        label: String,
        isActive: Bool,
        tooltip: String,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(label)
                .font(.system(size: 10.5, weight: isActive ? .bold : .medium, design: .monospaced))
                .frame(width: 19, height: 21)
                .background(
                    isActive ? Color.accentColor.opacity(0.90) : Color.clear,
                    in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                )
                .foregroundStyle(isActive ? Color.white : Color.primary.opacity(0.82))
        }
        .buttonStyle(.plain)
        .help(tooltip)
    }

    private var modeSegmentDivider: some View {
        Rectangle()
            .fill(Color.primary.opacity(0.10))
            .frame(width: 0.75, height: 15)
    }

    private func applyLimit() {
        if let val = Int(limitDraft.trimmingCharacters(in: .whitespaces)), val > 0 {
            store.setChannelLimit(val)
        }
        showLimitPopover = false
    }

    private func applyKey() {
        let trimmed = keyDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty {
            store.setChannelKey(trimmed)
        }
        showKeyPopover = false
    }

    @ViewBuilder
    private func directMessageHeader(_ buffer: BufferSnapshot, server: ServerSnapshot) -> some View {
        Image(systemName: "person.crop.circle.fill")
            .foregroundStyle(Color.accentColor)
        Text("Direct Message with \(buffer.name)")
            .font(.callout.weight(.semibold))
        Text("on \(server.config.name)")
            .font(.caption)
            .foregroundStyle(.secondary)
        Spacer()
        Button("WHOIS") {
            store.sendUserInput("/whois \(buffer.name)")
        }
        .buttonStyle(AquaBevelButtonStyle())
        .font(.caption)
        .fixedSize(horizontal: true, vertical: false)

        Button("Close") {
            store.closeTab(serverId: server.config.id, bufferName: buffer.name)
        }
        .buttonStyle(AquaBevelButtonStyle())
        .font(.caption)
        .fixedSize(horizontal: true, vertical: false)
    }

    @ViewBuilder
    private func serverConsoleHeader(_ srv: ServerSnapshot) -> some View {
        let lastErr = store.selectedInspector?.reconnect.lastError
        let phaseBadgeColor: Color = {
            switch srv.phase {
            case .connected: return .green
            case .connecting, .registering, .reconnecting: return .orange
            case .error: return .red
            case .disconnected: return .secondary
            }
        }()

        AquaConnectionOrb(phase: srv.phase, size: 8)
        Text("\(srv.config.name) — \(srv.config.isMock ? "Loopback IRCv3 Test Harness" : "\(srv.config.host):\(srv.config.port)")")
            .font(.callout)
            .foregroundStyle(.secondary)
            .lineLimit(1)

        if srv.phase != .connected {
            let phaseText = srv.phase == .connecting || srv.phase == .registering || srv.phase == .reconnecting
                ? "\(srv.phase.label)…"
                : srv.phase.label
            Text(phaseText)
                .font(.caption2.weight(.semibold))
                .padding(.horizontal, 7)
                .padding(.vertical, 2)
                .background(phaseBadgeColor.opacity(0.14), in: Capsule())
                .foregroundStyle(phaseBadgeColor)
                .fixedSize(horizontal: true, vertical: false)
                .help(lastErr ?? phaseText)
        } else if let insp = store.selectedInspector, !insp.authStatus.isEmpty {
            Text(insp.authStatus)
                .font(.caption2.weight(.medium))
                .padding(.horizontal, 7)
                .padding(.vertical, 2)
                .background(Color.secondary.opacity(0.14), in: Capsule())
                .foregroundStyle(.secondary)
                .lineLimit(1)
        }

        Spacer()

        Button("Edit / Auth…") {
            onEditServer(srv.config)
        }
        .buttonStyle(AquaBevelButtonStyle())
        .font(.caption)
        .fixedSize(horizontal: true, vertical: false)

        switch srv.phase {
        case .disconnected, .error:
            Button("Connect") {
                store.connectServer(srv.config.id)
            }
            .liquidGlassButton(prominent: true)
            .controlSize(.small)
            .fixedSize(horizontal: true, vertical: false)

        case .connecting, .registering:
            Button("Cancel") {
                store.disconnectServer(srv.config.id)
            }
            .buttonStyle(AquaBevelButtonStyle())
            .font(.caption)
            .fixedSize(horizontal: true, vertical: false)

        case .reconnecting:
            Button("Reconnect Now") {
                store.connectServer(srv.config.id)
            }
            .liquidGlassButton(prominent: true)
            .controlSize(.small)
            .fixedSize(horizontal: true, vertical: false)

            Button("Cancel") {
                store.disconnectServer(srv.config.id)
            }
            .buttonStyle(AquaBevelButtonStyle())
            .font(.caption)
            .fixedSize(horizontal: true, vertical: false)

        case .connected:
            Button("Disconnect") {
                store.disconnectServer(srv.config.id)
            }
            .buttonStyle(AquaBevelButtonStyle())
            .font(.caption)
            .fixedSize(horizontal: true, vertical: false)
        }
    }
}
