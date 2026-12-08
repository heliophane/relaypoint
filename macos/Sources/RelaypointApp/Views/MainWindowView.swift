import AppKit
import RelaypointCore
import SwiftUI

struct MainWindowView: View {
    @Bindable var store: RelaypointStore
    @Binding var showQuickSwitcher: Bool
    @Binding var showHistorySearch: Bool
    @Binding var showAddServer: Bool
    @Binding var editingServer: ServerConfig?
    @Binding var showSettings: Bool

    @LocalState private var columnVisibility: NavigationSplitViewVisibility = .all
    @LocalState private var topicDraft: String = ""
    @LocalState private var isEditingTopic: Bool = false
    @LocalState private var dragStartHeight: CGFloat? = nil

    private let classicModeFlags: [(Character, String)] = [
        ("t", "Topic Lock (+t)"),
        ("n", "No External Messages (+n)"),
        ("s", "Secret (+s)"),
        ("i", "Invite Only (+i)"),
        ("p", "Private (+p)"),
        ("m", "Moderated (+m)"),
        ("k", "Channel Key (+k)"),
        ("l", "User Limit (+l)"),
    ]

    var body: some View {
        NavigationSplitView(columnVisibility: $columnVisibility) {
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
                    showSettings = true
                }
            )
            .navigationSplitViewColumnWidth(min: 215, ideal: 238, max: 300)
        } detail: {
            VStack(spacing: 0) {
                topicAndModesBar

                Divider()

                ChatTimelineView(store: store, onOpenSettings: {
                    showSettings = true
                })

                Divider()

                CommandInputBar(store: store)

                if store.isDevToolsVisible {
                    devToolsDrawer
                        .padding(.horizontal, 10)
                        .padding(.bottom, 10)
                        .padding(.top, 4)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .background(Color(nsColor: .textBackgroundColor))
            .navigationTitle(windowTitle)
            .navigationSubtitle(windowSubtitle)
            .inspector(isPresented: $store.isMemberListVisible) {
                MemberListView(store: store)
                    .inspectorColumnWidth(min: 195, ideal: 216, max: 265)
            }
            .toolbar {
                ToolbarItemGroup(placement: .primaryAction) {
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
                    .help("Search Local History (⌘F)")

                    Button {
                        withAnimation(.snappy(duration: 0.2)) {
                            store.isDevToolsVisible.toggle()
                        }
                    } label: {
                        Label("DevTools", systemImage: "wrench.and.screwdriver")
                    }
                    .help("Toggle Protocol DevTools (⌥⌘I)")

                    Button {
                        withAnimation(.snappy(duration: 0.2)) {
                            store.isMemberListVisible.toggle()
                        }
                    } label: {
                        Label("Userlist", systemImage: "sidebar.right")
                    }
                    .help("Toggle User List (⌥⌘U)")
                }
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
        .sheet(isPresented: $showSettings) {
            SettingsView(store: store)
                .presentationBackground(.ultraThinMaterial)
        }
        .onChange(of: store.selectedBuffer?.id) { _, _ in
            isEditingTopic = false
            topicDraft = store.selectedBuffer?.topic ?? ""
        }
    }

    private var windowTitle: String {
        guard let srv = store.selectedServer else { return "Relaypoint" }
        let net = store.selectedInspector?.networkName ?? srv.config.name
        let bufName = store.selectedBuffer?.name ?? "*status"
        return "Relaypoint: \(srv.currentNick) @ \(net) / \(bufName)"
    }

    private var windowSubtitle: String {
        guard let srv = store.selectedServer else { return "" }
        var parts = [srv.phase.label]
        if let modes = store.selectedBuffer?.channelModes, !modes.isEmpty {
            parts.append(modes)
        }
        if let rtt = store.selectedInspector?.latency.lastRttMs {
            parts.append("\(rtt) ms")
        }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder
    private var topicAndModesBar: some View {
        let buffer = store.selectedBuffer
        let server = store.selectedServer

        HStack(spacing: 8) {
            if let buffer, buffer.kind == .channel {
                if isEditingTopic {
                    TextField("Set channel topic…", text: $topicDraft)
                        .textFieldStyle(.roundedBorder)
                        .font(.callout)
                        .onSubmit {
                            store.setTopic(topicDraft)
                            isEditingTopic = false
                        }
                        .onKeyPress(.escape) {
                            isEditingTopic = false
                            return .handled
                        }
                    Button("Save") {
                        store.setTopic(topicDraft)
                        isEditingTopic = false
                    }
                    .controlSize(.small)
                    .fixedSize(horizontal: true, vertical: false)
                    Button("Cancel") {
                        isEditingTopic = false
                    }
                    .controlSize(.small)
                    .fixedSize(horizontal: true, vertical: false)
                } else {
                    Text(buffer.topic ?? "No topic set")
                        .font(.callout)
                        .foregroundStyle(buffer.topic == nil ? .tertiary : .primary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                        .onTapGesture(count: 2) {
                            topicDraft = buffer.topic ?? ""
                            isEditingTopic = true
                        }
                        .help(buffer.topic ?? "Double-click to set topic")
                }

                // Classic HexChat / XChat Aqua Channel Mode Bar (T N S I P M K L)
                HStack(spacing: 2) {
                    ForEach(classicModeFlags, id: \.0) { flag, tooltip in
                        let isActive = buffer.channelModes.contains(flag)
                        Button {
                            store.toggleChannelMode(flag)
                        } label: {
                            Text(String(flag).uppercased())
                                .font(.system(size: 10, weight: isActive ? .bold : .medium, design: .monospaced))
                                .frame(width: 19, height: 19)
                                .background(
                                    isActive ? Color.accentColor.opacity(0.22) : Color.secondary.opacity(0.08),
                                    in: RoundedRectangle(cornerRadius: 4, style: .continuous)
                                )
                                .overlay {
                                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                                        .stroke(isActive ? Color.accentColor.opacity(0.6) : Color.secondary.opacity(0.22), lineWidth: 0.75)
                                }
                                .foregroundStyle(isActive ? Color.accentColor : Color.secondary)
                        }
                        .buttonStyle(.plain)
                        .help(tooltip)
                    }
                }
                .fixedSize(horizontal: true, vertical: false)
            } else if let srv = server {
                Circle()
                    .fill(srv.phase == .connected ? Color.green : (srv.phase == .error ? Color.red : Color.orange))
                    .frame(width: 7, height: 7)
                Text("\(srv.config.name) — \(srv.config.isMock ? "Loopback IRCv3 Test Harness" : "\(srv.config.host):\(srv.config.port)")")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                Spacer()
                Button("Edit / Auth…") {
                    editingServer = srv.config
                    showAddServer = true
                }
                .liquidGlassButton()
                .controlSize(.small)
                .fixedSize(horizontal: true, vertical: false)

                if srv.phase == .disconnected || srv.phase == .error {
                    Button("Connect") {
                        store.connectServer(srv.config.id)
                    }
                    .liquidGlassButton(prominent: true)
                    .controlSize(.small)
                    .fixedSize(horizontal: true, vertical: false)
                } else {
                    Button("Disconnect") {
                        store.disconnectServer(srv.config.id)
                    }
                    .liquidGlassButton()
                    .controlSize(.small)
                    .fixedSize(horizontal: true, vertical: false)
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(.bar)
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
                        let baseline = dragStartHeight ?? store.devToolsHeight
                        if dragStartHeight == nil {
                            dragStartHeight = baseline
                        }
                        let next = baseline - value.translation.height
                        store.devToolsHeight = min(max(next, 190), 480)
                    }
                    .onEnded { _ in
                        dragStartHeight = nil
                    }
            )

            DevToolsView(store: store)
        }
        .frame(height: store.devToolsHeight)
        .liquidGlassRounded(.regular, cornerRadius: 16)
        .shadow(color: Color.black.opacity(0.14), radius: 12, y: 3)
    }
}
