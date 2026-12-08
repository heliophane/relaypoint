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
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    @LocalState private var sidebarWidth: CGFloat = 216
    @LocalState private var sidebarDragStartWidth: CGFloat? = nil
    @LocalState private var userlistWidth: CGFloat = 196
    @LocalState private var userlistDragStartWidth: CGFloat? = nil
    @LocalState private var devToolsDragStartHeight: CGFloat? = nil
    @LocalState private var isHoveringDevToolsHandle: Bool = false
    @LocalState private var bottomChromeHeight: CGFloat = 0

    var body: some View {
        let baseContent = VStack(spacing: 0) {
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
                    .liquidGlassPanel(
                        cornerRadius: 16,
                        glassStyle: store.preferences.glassStyle,
                        reduceTransparency: reduceTransparency
                    )
                    .padding(.leading, 8)
                    .padding(.vertical, 8)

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

                VStack(spacing: 8) {
                    let canvasShape = RoundedRectangle(cornerRadius: 16, style: .continuous)

                    ZStack {
                        GlassSurfacePalette.transcriptCanvasScrim(
                            colorScheme: colorScheme,
                            glassStyle: store.preferences.glassStyle,
                            reduceTransparency: reduceTransparency
                        )

                        VStack(spacing: 0) {
                            TopicModeBar(
                                store: store,
                                onEditServer: { cfg in
                                    editingServer = cfg
                                    showAddServer = true
                                }
                            )

                            Rectangle()
                                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                                .frame(height: 0.75)

                            ChatTimelineView(
                                store: store,
                                topContentInset: 0,
                                bottomContentInset: bottomChromeHeight
                            ) {
                                openPreferences(pane: .remoteDaemon)
                            }
                        }
                    }
                    .clipShape(canvasShape)
                    .overlay {
                        canvasShape
                            .stroke(
                                Color.primary.opacity(colorScheme == .dark ? 0.09 : 0.07),
                                lineWidth: 0.75
                            )
                    }
                    .overlay(alignment: .bottom) {
                        CommandInputBar(store: store)
                            .padding(.horizontal, 10)
                            .padding(.bottom, 10)
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { newHeight in
                                let inset = newHeight > 1 ? newHeight + 10 : 0
                                if abs(bottomChromeHeight - inset) > 0.5 {
                                    bottomChromeHeight = inset
                                }
                            }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .padding(.top, 8)
                    .padding(.bottom, store.isDevToolsVisible ? 0 : 8)
                    .padding(.leading, store.isSidebarVisible ? 0 : 8)
                    .padding(.trailing, store.isMemberListVisible ? 0 : 8)

                    if store.isDevToolsVisible {
                        devToolsDrawer
                            .padding(.bottom, 8)
                            .padding(.leading, store.isSidebarVisible ? 0 : 8)
                            .padding(.trailing, store.isMemberListVisible ? 0 : 8)
                            .transition(.move(edge: .bottom).combined(with: .opacity))
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)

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
                        .liquidGlassPanel(
                            cornerRadius: 16,
                            glassStyle: store.preferences.glassStyle,
                            reduceTransparency: reduceTransparency
                        )
                        .padding(.trailing, 8)
                        .padding(.vertical, 8)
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
        }
        .navigationTitle(windowTitle)
        .navigationSubtitle(windowSubtitle)
        .liquidWindowBackground(store.preferences.glassStyle, reduceTransparency: reduceTransparency)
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

        applyMainToolbar(to: baseContent)
    }

    @ViewBuilder
    private func applyMainToolbar<Content: View>(to content: Content) -> some View {
        if #available(macOS 26.0, *) {
            content.toolbar {
                ToolbarItem(placement: .navigation) {
                    sidebarToolbarButton
                }

                if store.sessionMode == .remote || (store.selectedInspector?.tls.enabled == true) {
                    ToolbarItemGroup(placement: .primaryAction) {
                        if store.sessionMode == .remote {
                            remoteStatusToolbarButton
                        }
                        if let insp = store.selectedInspector, insp.tls.enabled {
                            tlsInspectorToolbarButton(insp)
                        }
                    }

                    ToolbarSpacer(.fixed, placement: .primaryAction)
                }

                ToolbarItemGroup(placement: .primaryAction) {
                    quickSwitcherToolbarButton
                    historySearchToolbarButton
                }

                ToolbarSpacer(.fixed, placement: .primaryAction)

                ToolbarItemGroup(placement: .primaryAction) {
                    devToolsToolbarButton
                    userlistToolbarButton
                    preferencesToolbarButton
                }
            }
        } else {
            content.toolbar {
                ToolbarItem(placement: .navigation) {
                    sidebarToolbarButton
                }

                ToolbarItemGroup(placement: .primaryAction) {
                    if store.sessionMode == .remote {
                        remoteStatusToolbarButton
                    }
                    if let insp = store.selectedInspector, insp.tls.enabled {
                        tlsInspectorToolbarButton(insp)
                    }
                    quickSwitcherToolbarButton
                    historySearchToolbarButton
                    devToolsToolbarButton
                    userlistToolbarButton
                    preferencesToolbarButton
                }
            }
        }
    }

    private var sidebarToolbarButton: some View {
        Button {
            withAnimation(.snappy(duration: 0.18)) {
                store.toggleSidebar()
            }
        } label: {
            Label("Sidebar", systemImage: "sidebar.left")
        }
        .help("Toggle Network Sidebar (⌥⌘S)")
    }

    private func tlsInspectorToolbarButton(_ insp: ServerInspectorSnapshot) -> some View {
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

    private var quickSwitcherToolbarButton: some View {
        Button {
            showQuickSwitcher = true
        } label: {
            Label("Jump", systemImage: "bolt.horizontal.circle")
        }
        .help("Quick Switcher (⌘K)")
    }

    private var historySearchToolbarButton: some View {
        Button {
            showHistorySearch = true
        } label: {
            Label("Search", systemImage: "magnifyingglass")
        }
        .help("Search History (⌘F)")
    }

    private var devToolsToolbarButton: some View {
        Button {
            withAnimation(.snappy(duration: 0.2)) {
                store.isDevToolsVisible.toggle()
            }
        } label: {
            Label("DevTools", systemImage: "wrench.and.screwdriver")
        }
        .help("Toggle Protocol DevTools (⌥⌘I)")
    }

    private var userlistToolbarButton: some View {
        Button {
            withAnimation(.snappy(duration: 0.18)) {
                store.isMemberListVisible.toggle()
            }
        } label: {
            Label("Userlist", systemImage: "sidebar.right")
        }
        .help("Toggle User List (⌥⌘U)")
    }

    private var preferencesToolbarButton: some View {
        Button {
            openPreferences(pane: nil)
        } label: {
            Label("Preferences", systemImage: "gearshape")
        }
        .help("Preferences (⌘,)")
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
                if inside && !isHoveringDevToolsHandle {
                    isHoveringDevToolsHandle = true
                    NSCursor.resizeUpDown.push()
                } else if !inside && isHoveringDevToolsHandle {
                    isHoveringDevToolsHandle = false
                    NSCursor.pop()
                }
            }
            .onDisappear {
                if isHoveringDevToolsHandle {
                    isHoveringDevToolsHandle = false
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
        .liquidGlassPanel(
            cornerRadius: 16,
            glassStyle: store.preferences.glassStyle,
            reduceTransparency: reduceTransparency
        )
    }
}
