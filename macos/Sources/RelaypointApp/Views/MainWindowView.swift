import AppKit
import RelaypointCore
import SwiftUI

struct MainWindowView: View {
    @Bindable var store: RelaypointStore
    @Binding var showQuickSwitcher: Bool
    @Binding var showHistorySearch: Bool
    @Binding var showAddServer: Bool
    @Binding var editingServer: ServerConfig?

    @Environment(\.openWindow) private var openWindow

    @LocalState private var sidebarWidth: CGFloat = 216
    @LocalState private var sidebarDragStartWidth: CGFloat? = nil
    @LocalState private var userlistWidth: CGFloat = 196
    @LocalState private var userlistDragStartWidth: CGFloat? = nil
    @LocalState private var devToolsDragStartHeight: CGFloat? = nil

    var body: some View {
        HStack(spacing: 0) {
            if store.isSidebarVisible {
                ServerSidebarView(
                    store: store,
                    onAddServer: {
                        editingServer = nil
                        showAddServer = true
                    },
                    onEditServer: { cfg in
                        editingServer = cfg
                        showAddServer = true
                    },
                    onOpenQuickSwitcher: {
                        showQuickSwitcher = true
                    },
                    onOpenSettings: {
                        openPreferences(pane: .remoteDaemon)
                    }
                )
                .frame(width: sidebarWidth)
                .background(.ultraThinMaterial)

                AquaSplitDivider(
                    onDragChanged: { delta in
                        let baseline = sidebarDragStartWidth ?? sidebarWidth
                        if sidebarDragStartWidth == nil {
                            sidebarDragStartWidth = baseline
                        }
                        sidebarWidth = min(max(baseline + delta, 175), 310)
                    },
                    onDragEnded: {
                        sidebarDragStartWidth = nil
                    }
                )
            }

            VStack(spacing: 0) {
                if store.isTabBarVisible && store.preferences.tabBarPosition == .top {
                    ChannelTabBar(
                        store: store,
                        position: .top,
                        onAddServer: {
                            editingServer = nil
                            showAddServer = true
                        },
                        onEditServer: { cfg in
                            editingServer = cfg
                            showAddServer = true
                        },
                        onOpenQuickSwitcher: {
                            showQuickSwitcher = true
                        }
                    )
                }

                TopicModeBar(
                    store: store,
                    onEditServer: { cfg in
                        editingServer = cfg
                        showAddServer = true
                    }
                )

                Divider()

                HStack(spacing: 0) {
                    VStack(spacing: 0) {
                        ChatTimelineView(store: store) {
                            openPreferences(pane: .remoteDaemon)
                        }

                        Divider()

                        CommandInputBar(store: store)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Color(nsColor: .textBackgroundColor))

                    if store.isMemberListVisible {
                        AquaSplitDivider(
                            onDragChanged: { delta in
                                let baseline = userlistDragStartWidth ?? userlistWidth
                                if userlistDragStartWidth == nil {
                                    userlistDragStartWidth = baseline
                                }
                                userlistWidth = min(max(baseline - delta, 165), 290)
                            },
                            onDragEnded: {
                                userlistDragStartWidth = nil
                            }
                        )

                        MemberListView(store: store)
                            .frame(width: userlistWidth)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)

                if store.isTabBarVisible && store.preferences.tabBarPosition == .bottom {
                    ChannelTabBar(
                        store: store,
                        position: .bottom,
                        onAddServer: {
                            editingServer = nil
                            showAddServer = true
                        },
                        onEditServer: { cfg in
                            editingServer = cfg
                            showAddServer = true
                        },
                        onOpenQuickSwitcher: {
                            showQuickSwitcher = true
                        }
                    )
                }

                if store.isDevToolsVisible {
                    devToolsDrawer
                        .padding(.horizontal, 10)
                        .padding(.bottom, 10)
                        .padding(.top, 6)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .navigationTitle(windowTitle)
        .navigationSubtitle(windowSubtitle)
        .toolbar {
            ToolbarItem(placement: .navigation) {
                Button {
                    withAnimation(.snappy(duration: 0.18)) {
                        store.toggleSidebar()
                    }
                } label: {
                    Label("Sidebar", systemImage: "sidebar.left")
                }
                .help("Toggle Network Sidebar (⌥⌘S)")
            }

            ToolbarItemGroup(placement: .primaryAction) {
                if store.sessionMode == .remote {
                    remoteStatusToolbarButton
                }

                if let insp = store.selectedInspector, insp.tls.enabled {
                    Button {
                        withAnimation(.snappy(duration: 0.2)) {
                            store.isDevToolsVisible = true
                            store.devToolsTab = .stateInspector
                        }
                    } label: {
                        Image(systemName: insp.tls.verified ? "lock.shield.fill" : "lock.trianglebadge.exclamationmark")
                            .foregroundStyle(insp.tls.verified ? .green : .orange)
                    }
                    .help(insp.tls.verified ? "TLS Verified — Open Connection Inspector" : "TLS Unverified — Open Connection Inspector")
                }

                Button {
                    showQuickSwitcher = true
                } label: {
                    Label("Jump", systemImage: "bolt.horizontal.circle")
                }
                .help("Quick Switcher (⌘K)")

                Button {
                    showHistorySearch = true
                } label: {
                    Label("Search", systemImage: "magnifyingglass")
                }
                .help("Search History (⌘F)")

                Button {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible.toggle()
                    }
                } label: {
                    Label("DevTools", systemImage: "wrench.and.screwdriver")
                }
                .help("Toggle Protocol DevTools (⌥⌘I)")

                Button {
                    withAnimation(.snappy(duration: 0.18)) {
                        store.isMemberListVisible.toggle()
                    }
                } label: {
                    Label("Userlist", systemImage: "sidebar.right")
                }
                .help("Toggle User List (⌥⌘U)")

                Button {
                    openPreferences(pane: nil)
                } label: {
                    Label("Preferences", systemImage: "gearshape")
                }
                .help("Preferences (⌘,)")
            }
        }
        .sheet(isPresented: $showQuickSwitcher) {
            QuickSwitcherView(store: store)
                .presentationBackground(.ultraThinMaterial)
        }
        .sheet(isPresented: $showHistorySearch) {
            HistorySearchView(store: store)
                .presentationBackground(.ultraThinMaterial)
        }
        .sheet(isPresented: $showAddServer) {
            ServerConfigSheet(store: store, existingConfig: editingServer)
                .presentationBackground(.ultraThinMaterial)
        }
    }

    private func openPreferences(pane: PreferencesPane?) {
        if let pane {
            store.selectedPreferencesPane = pane
        }
        openWindow(id: "preferences")
    }

    private var windowTitle: String {
        guard let srv = store.selectedServer else { return "Relaypoint" }
        let net = srv.config.isMock
            ? (store.selectedInspector?.networkName ?? srv.config.name)
            : (store.selectedInspector?.networkName ?? srv.config.host)
        let bufName = store.selectedBuffer?.kind == .serverConsole
            ? "*status"
            : (store.selectedBuffer?.name ?? "*status")
        return "\(net) / \(bufName)"
    }

    private var windowSubtitle: String {
        guard let srv = store.selectedServer else { return "" }
        var parts = [srv.currentNick]
        if srv.phase != .connected {
            parts.append(srv.phase.label)
        }
        if let modes = store.selectedBuffer?.channelModes, !modes.isEmpty {
            parts.append(modes)
        }
        if let rtt = store.selectedInspector?.latency.lastRttMs {
            parts.append("\(rtt) ms")
        }
        if store.sessionMode == .remote {
            parts.append("Remote")
        }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder
    private var remoteStatusToolbarButton: some View {
        let state = store.remoteStatus?.state ?? .connecting
        let dotColor: Color = {
            switch state {
            case .connected: return .green
            case .connecting, .authenticating, .reconnecting: return .orange
            case .authFailed, .error, .disconnected: return .red
            }
        }()

        Button {
            openPreferences(pane: .remoteDaemon)
        } label: {
            HStack(spacing: 5) {
                Circle()
                    .fill(dotColor)
                    .frame(width: 6.5, height: 6.5)
                Text(state == .connected ? (store.remoteStatus?.rttMs.map { "Remote \($0)ms" } ?? "Remote") : state.label)
                    .font(.caption.weight(.medium))
            }
        }
        .help("Remote Daemon Settings")
    }

    @ViewBuilder
    private var devToolsDrawer: some View {
        VStack(spacing: 0) {
            ZStack {
                Capsule()
                    .fill(Color.secondary.opacity(0.35))
                    .frame(width: 40, height: 4)
            }
            .frame(maxWidth: .infinity)
            .frame(height: 12)
            .contentShape(Rectangle())
            .onHover { inside in
                if inside {
                    NSCursor.resizeUpDown.push()
                } else {
                    NSCursor.pop()
                }
            }
            .gesture(
                DragGesture(minimumDistance: 1)
                    .onChanged { value in
                        let baseline = devToolsDragStartHeight ?? store.devToolsHeight
                        if devToolsDragStartHeight == nil {
                            devToolsDragStartHeight = baseline
                        }
                        let next = baseline - value.translation.height
                        store.devToolsHeight = min(max(next, 190), 480)
                    }
                    .onEnded { _ in
                        devToolsDragStartHeight = nil
                    }
            )

            DevToolsView(store: store)
        }
        .frame(height: store.devToolsHeight)
        .liquidGlassRounded(.regular, cornerRadius: 16)
        .shadow(color: Color.black.opacity(0.14), radius: 12, y: 3)
    }
}
