import RelaypointCore
import SwiftUI

struct ChannelTabBar: View {
    @Bindable var store: RelaypointStore
    let position: TabBarPosition
    let onAddServer: () -> Void
    let onEditServer: (ServerConfig) -> Void
    let onOpenQuickSwitcher: () -> Void

    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var hoveredTabId: String? = nil
    @LocalState private var hoveredCloseTabId: String? = nil
    @LocalState private var joinPromptServerId: String? = nil
    @LocalState private var joinChannelInput: String = "#"

    var body: some View {
        let tabs = store.openTabs
        let duplicateTitles = duplicateBufferTitles(in: tabs)

        VStack(spacing: 0) {
            if position == .bottom {
                Divider()
            }

            HStack(spacing: 0) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 4) {
                        ForEach(Array(tabs.enumerated()), id: \.element.id) { idx, tab in
                            if idx > 0 && tab.isFirstInServerGroup {
                                Rectangle()
                                    .fill(Color(nsColor: .separatorColor))
                                    .frame(width: 1, height: 15)
                                    .padding(.horizontal, 4)
                            }
                            tabPill(tab, showServerHint: duplicateTitles.contains(tab.displayTitle.lowercased()))
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 5)
                }
                .liquidSoftScrollEdges([.leading, .trailing])

                Divider()
                    .frame(height: 16)
                    .padding(.horizontal, 4)

                trailingMenuCluster
                    .padding(.trailing, 8)
            }
            .frame(height: 33)
            .background(.bar)

            if position == .top {
                Divider()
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
    private func tabPill(_ tab: TabDescriptor, showServerHint: Bool) -> some View {
        let isHovered = hoveredTabId == tab.id
        let isCloseHovered = hoveredCloseTabId == tab.id

        let labelColor: Color = {
            if tab.isSelected { return .white }
            if tab.mentionCount > 0 { return AquaAccent.mentionColor(colorScheme) }
            if tab.unreadCount > 0 { return AquaAccent.unreadDataColor(colorScheme) }
            if !tab.joined { return .secondary }
            return .primary
        }()

        HStack(spacing: 5) {
            if store.preferences.showTabCloseButtons && tab.kind != .serverConsole {
                Button {
                    store.closeTab(serverId: tab.serverId, bufferName: tab.bufferName)
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 7.5, weight: .bold))
                        .frame(width: 13, height: 13)
                        .background(
                            Circle().fill(
                                isCloseHovered
                                    ? (tab.isSelected ? Color.white.opacity(0.28) : Color.primary.opacity(0.14))
                                    : Color.clear
                            )
                        )
                        .foregroundStyle(
                            tab.isSelected
                                ? Color.white.opacity(0.88)
                                : Color.secondary.opacity(isHovered ? 0.9 : 0.6)
                        )
                }
                .buttonStyle(.plain)
                .onHover { inside in
                    hoveredCloseTabId = inside ? tab.id : (hoveredCloseTabId == tab.id ? nil : hoveredCloseTabId)
                }
                .help(tab.kind == .channel ? "Part \(tab.bufferName)" : "Close DM with \(tab.bufferName)")
            }

            if tab.kind == .serverConsole {
                AquaConnectionOrb(phase: tab.serverPhase, size: 6.5)
            } else if tab.kind == .directMessage {
                Image(systemName: "person.fill")
                    .font(.system(size: 9))
                    .foregroundStyle(tab.isSelected ? .white.opacity(0.9) : labelColor.opacity(0.8))
            }

            Text(tab.displayTitle)
                .font(.system(size: 11.5, weight: tab.isSelected || tab.mentionCount > 0 ? .semibold : (tab.unreadCount > 0 ? .medium : .regular)))
                .foregroundStyle(labelColor)
                .lineLimit(1)

            if showServerHint && tab.kind != .serverConsole {
                Text(tab.serverName)
                    .font(.system(size: 9.5))
                    .foregroundStyle(tab.isSelected ? Color.white.opacity(0.76) : Color.secondary.opacity(0.75))
                    .lineLimit(1)
            }

            if store.preferences.showTabUnreadCounts && !tab.isSelected {
                if tab.mentionCount > 0 {
                    Text("\(tab.mentionCount)")
                        .font(.system(size: 9.5, weight: .bold, design: .rounded))
                        .padding(.horizontal, 4.5)
                        .padding(.vertical, 0.5)
                        .background(AquaAccent.mentionColor(colorScheme), in: Capsule())
                        .foregroundStyle(.white)
                        .fixedSize(horizontal: true, vertical: false)
                } else if tab.unreadCount > 0 {
                    Text("\(tab.unreadCount)")
                        .font(.system(size: 9.5, weight: .semibold, design: .rounded))
                        .padding(.horizontal, 4.5)
                        .padding(.vertical, 0.5)
                        .background(AquaAccent.unreadDataColor(colorScheme).opacity(0.16), in: Capsule())
                        .foregroundStyle(AquaAccent.unreadDataColor(colorScheme))
                        .fixedSize(horizontal: true, vertical: false)
                }
            }
        }
        .padding(.horizontal, 8)
        .frame(height: 23)
        .background {
            if tab.isSelected {
                RoundedRectangle(cornerRadius: 6.5, style: .continuous)
                    .fill(AquaAccent.activeTabGradient)
                    .shadow(color: Color.accentColor.opacity(colorScheme == .dark ? 0.35 : 0.22), radius: 2, y: 0.5)
            } else {
                RoundedRectangle(cornerRadius: 6.5, style: .continuous)
                    .fill(
                        isHovered
                            ? Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.07)
                            : Color.primary.opacity(colorScheme == .dark ? 0.045 : 0.03)
                    )
            }
        }
        .overlay {
            RoundedRectangle(cornerRadius: 6.5, style: .continuous)
                .stroke(
                    tab.isSelected
                        ? Color.white.opacity(colorScheme == .dark ? 0.22 : 0.32)
                        : Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.12),
                    lineWidth: 0.75
                )
        }
        .contentShape(Rectangle())
        .onHover { inside in
            hoveredTabId = inside ? tab.id : (hoveredTabId == tab.id ? nil : hoveredTabId)
        }
        .onTapGesture {
            store.selectBuffer(serverId: tab.serverId, bufferName: tab.bufferName)
        }
        .help("\(tab.bufferName) · \(tab.serverName)")
        .contextMenu {
            if tab.kind != .serverConsole {
                Button(tab.kind == .channel ? "Part Channel" : "Close DM") {
                    store.closeTab(serverId: tab.serverId, bufferName: tab.bufferName)
                }
            }
            Button("Mark Read") {
                store.selectBuffer(serverId: tab.serverId, bufferName: tab.bufferName)
            }
            Button("Clear Buffer") {
                store.selectBuffer(serverId: tab.serverId, bufferName: tab.bufferName)
                store.clearCurrentBuffer()
            }
            Divider()
            if let srv = store.servers.first(where: { $0.config.id == tab.serverId }) {
                if srv.phase == .connected {
                    Button("Join Channel…") {
                        joinChannelInput = "#"
                        joinPromptServerId = srv.config.id
                    }
                    Button("Disconnect \(srv.config.name)") {
                        store.disconnectServer(srv.config.id)
                    }
                } else {
                    Button("Connect \(srv.config.name)") {
                        store.connectServer(srv.config.id)
                    }
                }
                Button("Edit Server…") {
                    onEditServer(srv.config)
                }
            }
        }
    }

    @ViewBuilder
    private var trailingMenuCluster: some View {
        HStack(spacing: 4) {
            Button(action: onOpenQuickSwitcher) {
                Image(systemName: "bolt.horizontal.circle")
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
                    .frame(width: 22, height: 22)
            }
            .buttonStyle(.plain)
            .help("Quick Switcher (⌘K)")

            Menu {
                if let srv = store.selectedServer {
                    Button("Join Channel on \(srv.config.name)…") {
                        joinChannelInput = "#"
                        joinPromptServerId = srv.config.id
                    }
                    .disabled(srv.phase != .connected)

                    Button("Edit \(srv.config.name)…") {
                        onEditServer(srv.config)
                    }
                }

                Button("Add IRC Server…") {
                    onAddServer()
                }

                if !store.servers.isEmpty {
                    Divider()
                    ForEach(store.servers) { srv in
                        Button {
                            let target = srv.buffers.first(where: { $0.kind == .channel })?.name
                                ?? srv.buffers.first?.name
                                ?? "*status"
                            store.selectBuffer(serverId: srv.config.id, bufferName: target)
                        } label: {
                            HStack {
                                Text("\(srv.config.name) (\(srv.phase.label))")
                                if srv.config.id == store.selectedServer?.config.id {
                                    Image(systemName: "checkmark")
                                }
                            }
                        }
                    }
                }

                Divider()

                Button(store.isSidebarVisible ? "Hide Network Sidebar" : "Show Network Sidebar") {
                    store.toggleSidebar()
                }
            } label: {
                Image(systemName: "plus")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: 22, height: 22)
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .help("Join Channel, Switch Network, or Add Server")
        }
    }

    private func duplicateBufferTitles(in tabs: [TabDescriptor]) -> Set<String> {
        var seen: Set<String> = []
        var dupes: Set<String> = []
        for tab in tabs where tab.kind != .serverConsole {
            let key = tab.displayTitle.lowercased()
            if !seen.insert(key).inserted {
                dupes.insert(key)
            }
        }
        return dupes
    }
}
