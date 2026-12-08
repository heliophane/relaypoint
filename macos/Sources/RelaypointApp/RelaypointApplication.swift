import AppKit
import RelaypointCore
import SwiftUI

final class RelaypointAppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}

struct RelaypointApplication: App {
    @NSApplicationDelegateAdaptor(RelaypointAppDelegate.self) private var appDelegate
    @Environment(\.openWindow) private var openWindow

    @LocalState private var store: RelaypointStore = {
        do {
            return try RelaypointStore(profileStore: SessionProfileStore.shared)
        } catch {
            fatalError("Failed to initialize RelaypointStore: \(error)")
        }
    }()

    @LocalState private var showQuickSwitcher = false
    @LocalState private var showHistorySearch = false
    @LocalState private var showAddServer = false
    @LocalState private var editingServer: ServerConfig? = nil

    var body: some Scene {
        WindowGroup("Relaypoint") {
            MainWindowView(
                store: store,
                showQuickSwitcher: $showQuickSwitcher,
                showHistorySearch: $showHistorySearch,
                showAddServer: $showAddServer,
                editingServer: $editingServer
            )
            .frame(minWidth: 820, minHeight: 540)
            .preferredColorScheme(store.preferences.theme.colorScheme)
        }
        .windowToolbarStyle(.unified)
        .defaultSize(width: 1180, height: 760)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Add Server…") {
                    editingServer = nil
                    showAddServer = true
                }
                .keyboardShortcut("n", modifiers: .command)
            }

            CommandGroup(replacing: .appSettings) {
                Button("Preferences…") {
                    openWindow(id: "preferences")
                }
                .keyboardShortcut(",", modifiers: .command)
            }

            CommandMenu("Navigate") {
                Button("Quick Switcher…") {
                    showQuickSwitcher = true
                }
                .keyboardShortcut("k", modifiers: .command)

                Button("Search Local History…") {
                    showHistorySearch = true
                }
                .keyboardShortcut("f", modifiers: .command)

                Divider()

                Button("Previous Tab") {
                    store.selectAdjacentTab(delta: -1)
                }
                .keyboardShortcut("[", modifiers: [.command, .shift])

                Button("Next Tab") {
                    store.selectAdjacentTab(delta: 1)
                }
                .keyboardShortcut("]", modifiers: [.command, .shift])

                Button("Close Active Channel / DM Tab") {
                    if let srv = store.selectedServer, let buf = store.selectedBuffer, buf.kind != .serverConsole {
                        store.closeTab(serverId: srv.config.id, bufferName: buf.name)
                    }
                }
                .keyboardShortcut("w", modifiers: [.command, .shift])
                .disabled(store.selectedBuffer?.kind == .serverConsole)

                Divider()

                ForEach(1...9, id: \.self) { index in
                    Button("Tab \(index)") {
                        store.selectTab(at: index - 1)
                    }
                    .keyboardShortcut(KeyEquivalent(Character("\(index)")), modifiers: .command)
                }
            }

            CommandMenu("View") {
                Button(store.isSidebarVisible ? "Hide Network Sidebar" : "Show Network Sidebar") {
                    withAnimation(.snappy(duration: 0.18)) {
                        store.toggleSidebar()
                    }
                }
                .keyboardShortcut("s", modifiers: [.command, .option])

                Button(store.isMemberListVisible ? "Hide User List" : "Show User List") {
                    withAnimation(.snappy(duration: 0.18)) {
                        store.isMemberListVisible.toggle()
                    }
                }
                .keyboardShortcut("u", modifiers: [.command, .option])

                Divider()

                Button(store.preferences.tabBarPosition == .top ? "Move Tabs to Bottom" : "Move Tabs to Top") {
                    store.preferences.tabBarPosition = store.preferences.tabBarPosition == .top ? .bottom : .top
                    store.savePreferences()
                }

                Button(store.preferences.showModeBar ? "Hide Channel Mode Bar" : "Show Channel Mode Bar") {
                    store.preferences.showModeBar.toggle()
                    store.savePreferences()
                }

                Divider()

                Button(store.isDevToolsVisible ? "Hide DevTools Inspector" : "Show DevTools Inspector") {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible.toggle()
                    }
                }
                .keyboardShortcut("i", modifiers: [.command, .option])
            }

            CommandMenu("Developer") {
                Button("Raw IRC Console") {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible = true
                        store.devToolsTab = .rawConsole
                    }
                }
                Button("Connection & State Inspector") {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible = true
                        store.devToolsTab = .stateInspector
                    }
                }
                Button("Loopback Test Lab") {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible = true
                        store.devToolsTab = .loopbackLab
                    }
                }
            }
        }

        Window("Relaypoint: Preferences", id: "preferences") {
            SettingsView(
                store: store,
                onAddServer: {
                    editingServer = nil
                    showAddServer = true
                },
                onEditServer: { cfg in
                    editingServer = cfg
                    showAddServer = true
                }
            )
            .preferredColorScheme(store.preferences.theme.colorScheme)
        }
        .windowResizability(.contentSize)
        .defaultSize(width: 740, height: 550)
    }
}
