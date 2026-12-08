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
    @LocalState private var showSettings = false

    var body: some Scene {
        WindowGroup("Relaypoint") {
            MainWindowView(
                store: store,
                showQuickSwitcher: $showQuickSwitcher,
                showHistorySearch: $showHistorySearch,
                showAddServer: $showAddServer,
                editingServer: $editingServer,
                showSettings: $showSettings
            )
            .frame(minWidth: 1000, minHeight: 640)
            .preferredColorScheme(store.preferences.theme.colorScheme)
        }
        .windowToolbarStyle(.unified)
        .defaultSize(width: 1360, height: 840)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Add Server…") {
                    editingServer = nil
                    showAddServer = true
                }
                .keyboardShortcut("n", modifiers: .command)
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

                ForEach(1...9, id: \.self) { index in
                    Button("Channel \(index)") {
                        jumpToBuffer(at: index - 1)
                    }
                    .keyboardShortcut(KeyEquivalent(Character("\(index)")), modifiers: .command)
                }
            }
            CommandMenu("Developer") {
                Button(store.isDevToolsVisible ? "Hide DevTools Inspector" : "Show DevTools Inspector") {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible.toggle()
                    }
                }
                .keyboardShortcut("i", modifiers: [.command, .option])

                Button(store.isMemberListVisible ? "Hide User List" : "Show User List") {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isMemberListVisible.toggle()
                    }
                }
                .keyboardShortcut("u", modifiers: [.command, .option])

                Divider()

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
            CommandGroup(replacing: .appSettings) {
                Button("Settings…") {
                    showSettings = true
                }
                .keyboardShortcut(",", modifiers: .command)
            }
        }
    }

    private func jumpToBuffer(at index: Int) {
        guard let srv = store.selectedServer, index < srv.buffers.count else { return }
        store.selectBuffer(serverId: srv.config.id, bufferName: srv.buffers[index].name)
    }
}
