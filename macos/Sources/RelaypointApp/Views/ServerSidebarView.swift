import RelaypointCore
import SwiftUI

struct ServerSidebarView: View {
    @Bindable var store: RelaypointStore
    let onAddServer: () -> Void
    let onEditServer: (ServerConfig) -> Void
    let onOpenQuickSwitcher: () -> Void
    var onOpenSettings: () -> Void = {}

    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var expandedServers: Set<String> = []
    @LocalState private var hoveredServerId: String? = nil
    @LocalState private var hoveredBufferId: String? = nil
    @LocalState private var joinPromptServerId: String? = nil
    @LocalState private var joinChannelInput: String = "#"

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "point.3.connected.trianglepath.dotted")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Color.accentColor)
                Text("Networks")
                    .font(.headline.weight(.semibold))
                    .lineLimit(1)
                Spacer()
                Button(action: onOpenQuickSwitcher) {
                    Image(systemName: "magnifyingglass")
                }
                .buttonStyle(.borderless)
                .help("Quick Switcher (⌘K)")

                Button(action: onAddServer) {
                    Image(systemName: "plus")
                }
                .buttonStyle(.borderless)
                .help("Add Server (⌘N)")
            }
            .padding(.horizontal, 12)
            .padding(.top, 8)
            .padding(.bottom, 6)

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 6) {
                    ForEach(store.servers) { server in
                        serverSection(server)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
            }
            .scrollContentBackground(.hidden)
            .liquidSoftScrollEdges([.top, .bottom])

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            if store.sessionMode == .remote {
                remoteStatusBar
                Rectangle()
                    .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                    .frame(height: 0.75)
            }

            HStack(spacing: 8) {
                Button {
                    if let srvId = store.selectedServer?.config.id {
                        joinChannelInput = "#"
                        joinPromptServerId = srvId
                    }
                } label: {
                    Label("Join", systemImage: "number")
                        .font(.caption)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                }
                .buttonStyle(.borderless)
                .disabled(store.selectedServer?.phase != .connected)
                .help("Join Channel on Selected Network")

                Spacer()

                if store.totalMentionCount > 0 {
                    Text("\(store.totalMentionCount)")
                        .font(.caption2.bold())
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1.5)
                        .background(Color.red, in: Capsule())
                        .foregroundStyle(.white)
                        .fixedSize(horizontal: true, vertical: false)
                }

                Button {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible.toggle()
                    }
                } label: {
                    Label("DevTools", systemImage: "wrench.and.screwdriver")
                        .font(.caption)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                }
                .buttonStyle(.borderless)
                .foregroundStyle(store.isDevToolsVisible ? Color.accentColor : Color.secondary)
                .help("Toggle Protocol DevTools (⌥⌘I)")
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .onAppear {
            for srv in store.servers {
                expandedServers.insert(srv.config.id)
            }
        }
        .onChange(of: store.servers.map(\.config.id)) { _, ids in
            for id in ids {
                expandedServers.insert(id)
            }
        }
        .alert("Join Channel", isPresented: Binding(
            get: { joinPromptServerId != nil },
            set: { if !$0 { joinPromptServerId = nil } }
        )) {
            TextField("#channel", text: $joinChannelInput)
            Button("Join") {
                if let srvId = joinPromptServerId {
                    store.joinChannel(serverId: srvId, channel: joinChannelInput)
                }
                joinPromptServerId = nil
                joinChannelInput = "#"
            }
            Button("Cancel", role: .cancel) {
                joinPromptServerId = nil
            }
        }
    }

    @ViewBuilder
    private func serverSection(_ server: ServerSnapshot) -> some View {
        let isExpanded = expandedServers.contains(server.config.id)
        let isHovered = hoveredServerId == server.config.id

        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 6) {
                Button {
                    withAnimation(.snappy(duration: 0.16)) {
                        if isExpanded {
                            expandedServers.remove(server.config.id)
                        } else {
                            expandedServers.insert(server.config.id)
                        }
                    }
                } label: {
                    Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                        .font(.system(size: 9.5, weight: .bold))
                        .foregroundStyle(.secondary)
                        .frame(width: 12, height: 12)
                }
                .buttonStyle(.plain)

                AquaConnectionOrb(phase: server.phase, size: 7.5)

                Text(server.config.name)
                    .font(.callout.weight(.semibold))
                    .lineLimit(1)

                Spacer(minLength: 4)

                if isHovered {
                    HStack(spacing: 4) {
                        if server.phase == .connected {
                            Button {
                                joinChannelInput = "#"
                                joinPromptServerId = server.config.id
                            } label: {
                                Image(systemName: "plus.circle")
                                    .font(.caption)
                            }
                            .buttonStyle(.borderless)
                            .help("Join Channel")
                        }
                        Button {
                            if server.phase == .disconnected || server.phase == .error {
                                store.connectServer(server.config.id)
                            } else {
                                store.disconnectServer(server.config.id)
                            }
                        } label: {
                            Image(systemName: server.phase == .disconnected || server.phase == .error ? "bolt.circle" : "power")
                                .font(.caption)
                        }
                        .buttonStyle(.borderless)
                        .help(
                            server.phase == .disconnected || server.phase == .error
                                ? "Connect"
                                : (server.phase == .reconnecting ? "Cancel Reconnect" : "Disconnect")
                        )
                    }
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: true, vertical: false)
                } else if server.config.isMock {
                    Text("LAB")
                        .font(.system(size: 8.5, weight: .bold, design: .monospaced))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(Color.purple.opacity(0.18), in: Capsule())
                        .foregroundStyle(.purple)
                        .fixedSize(horizontal: true, vertical: false)
                } else if server.config.useTls {
                    Image(systemName: "lock.fill")
                        .font(.caption2)
                        .foregroundStyle(.green)
                }
            }
            .padding(.horizontal, 6)
            .padding(.vertical, 4)
            .background {
                if isHovered {
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(Color.primary.opacity(colorScheme == .dark ? 0.07 : 0.045))
                }
            }
            .contentShape(Rectangle())
            .onHover { inside in
                hoveredServerId = inside ? server.config.id : (hoveredServerId == server.config.id ? nil : hoveredServerId)
            }
            .onTapGesture {
                let targetBuf = server.buffers.first(where: { $0.kind == .channel })?.name
                    ?? server.buffers.first?.name
                    ?? "*status"
                store.selectBuffer(serverId: server.config.id, bufferName: targetBuf)
            }
            .contextMenu {
                switch server.phase {
                case .connected:
                    Button("Disconnect") { store.disconnectServer(server.config.id) }
                    Button("Join Channel…") {
                        joinChannelInput = "#"
                        joinPromptServerId = server.config.id
                    }
                case .connecting, .registering:
                    Button("Cancel Connection") { store.disconnectServer(server.config.id) }
                case .reconnecting:
                    Button("Reconnect Now") { store.connectServer(server.config.id) }
                    Button("Cancel Reconnect") { store.disconnectServer(server.config.id) }
                case .disconnected, .error:
                    Button("Connect") { store.connectServer(server.config.id) }
                }
                Button("Open Protocol Inspector") {
                    store.selectBuffer(serverId: server.config.id, bufferName: "*status")
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible = true
                        store.devToolsTab = .stateInspector
                    }
                }
                Divider()
                Button("Edit Server…") { onEditServer(server.config) }
                Button("Remove Server", role: .destructive) { store.removeServer(server.config.id) }
            }

            if isExpanded {
                ForEach(server.buffers) { buffer in
                    bufferRow(serverId: server.config.id, buffer: buffer)
                }
            }
        }
    }

    @ViewBuilder
    private func bufferRow(serverId: String, buffer: BufferSnapshot) -> some View {
        let isSelected = store.selectedServer?.config.id == serverId
            && store.selectedBuffer?.name.caseInsensitiveCompare(buffer.name) == .orderedSame
        let isHovered = hoveredBufferId == buffer.id

        let textColor: Color = {
            if isSelected { return .white }
            if buffer.mentionCount > 0 { return AquaAccent.mentionColor(colorScheme) }
            if buffer.unreadCount > 0 { return AquaAccent.unreadDataColor(colorScheme) }
            if !buffer.joined { return .secondary }
            return .primary
        }()

        HStack(spacing: 6) {
            Image(systemName: iconName(for: buffer.kind))
                .font(.caption)
                .foregroundStyle(isSelected ? Color.white.opacity(0.9) : textColor.opacity(0.78))
                .frame(width: 14)

            Text(buffer.name)
                .font(.callout)
                .fontWeight(buffer.mentionCount > 0 || isSelected ? .semibold : (buffer.unreadCount > 0 ? .medium : .regular))
                .foregroundStyle(textColor)
                .lineLimit(1)

            Spacer(minLength: 4)

            if buffer.mentionCount > 0 {
                Text("\(buffer.mentionCount)")
                    .font(.caption2.bold())
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(isSelected ? Color.white.opacity(0.24) : AquaAccent.mentionColor(colorScheme), in: Capsule())
                    .foregroundStyle(.white)
                    .fixedSize(horizontal: true, vertical: false)
            } else if buffer.unreadCount > 0 {
                Text("\(buffer.unreadCount)")
                    .font(.caption2.weight(.semibold))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(isSelected ? Color.white.opacity(0.22) : AquaAccent.unreadDataColor(colorScheme).opacity(0.16), in: Capsule())
                    .foregroundStyle(isSelected ? Color.white : AquaAccent.unreadDataColor(colorScheme))
                    .fixedSize(horizontal: true, vertical: false)
            }
        }
        .padding(.leading, 20)
        .padding(.trailing, 8)
        .padding(.vertical, 4.5)
        .background {
            if isSelected {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(AquaAccent.activeTabGradient)
            } else if isHovered {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(Color.primary.opacity(colorScheme == .dark ? 0.09 : 0.055))
            }
        }
        .overlay {
            if isSelected {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .stroke(Color.white.opacity(colorScheme == .dark ? 0.22 : 0.34), lineWidth: 0.75)
            }
        }
        .contentShape(Rectangle())
        .onHover { inside in
            hoveredBufferId = inside ? buffer.id : (hoveredBufferId == buffer.id ? nil : hoveredBufferId)
        }
        .onTapGesture {
            store.selectBuffer(serverId: serverId, bufferName: buffer.name)
        }
        .onMiddleClick(enabled: buffer.kind != .serverConsole) {
            store.closeTab(serverId: serverId, bufferName: buffer.name)
        }
        .contextMenu {
            if buffer.kind != .serverConsole {
                Button(buffer.kind == .channel ? "Part Channel" : "Close DM") {
                    store.closeTab(serverId: serverId, bufferName: buffer.name)
                }
            }
            Button("Mark Read") {
                store.selectBuffer(serverId: serverId, bufferName: buffer.name)
            }
        }
    }

    @ViewBuilder
    private var remoteStatusBar: some View {
        let status = store.remoteStatus
        let state = status?.state ?? .connecting
        let dotColor: Color = {
            switch state {
            case .connected: return .green
            case .connecting, .authenticating, .reconnecting: return .orange
            case .authFailed, .error, .disconnected: return .red
            }
        }()
        let text: String = {
            if state == .connected {
                if let rtt = status?.rttMs {
                    return "Remote · \(rtt) ms"
                }
                return "Remote · Connected"
            }
            return "Remote · \(state.label)"
        }()

        HStack(spacing: 6) {
            Circle()
                .fill(dotColor)
                .frame(width: 7, height: 7)
            Text(text)
                .font(.caption.weight(.medium))
                .foregroundStyle(state == .connected ? AnyShapeStyle(.secondary) : AnyShapeStyle(dotColor))
                .lineLimit(1)
            Spacer(minLength: 4)
            if state != .connected && state != .connecting && state != .authenticating {
                Button {
                    if state == .authFailed || state == .error {
                        onOpenSettings()
                    } else {
                        store.reconnectRemote()
                    }
                } label: {
                    Image(systemName: state == .authFailed || state == .error ? "gearshape" : "arrow.clockwise")
                        .font(.caption2)
                }
                .buttonStyle(.borderless)
                .help(state == .authFailed || state == .error ? "Open Remote Settings" : "Reconnect Now")
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 5)
        .contentShape(Rectangle())
        .onTapGesture {
            onOpenSettings()
        }
        .help(status?.url ?? "Remote session settings")
    }

    private func iconName(for kind: BufferKind) -> String {
        switch kind {
        case .serverConsole: return "terminal"
        case .channel: return "number"
        case .directMessage: return "person.crop.circle"
        }
    }

    private func statusColor(_ phase: ConnectionPhase) -> Color {
        switch phase {
        case .connected: return .green
        case .connecting, .registering, .reconnecting: return .orange
        case .error: return .red
        case .disconnected: return .gray
        }
    }
}
