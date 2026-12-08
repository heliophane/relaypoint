import Foundation
import Testing
@testable import RelaypointCore

@Suite
struct RelaypointCoreTests {
    @Test
    func parseIrcLineViaFFI() throws {
        let line = "@time=2026-12-07T14:00:00.000Z;msgid=m99 :alice!~a@example.org PRIVMSG #relaypoint :hello world"
        let msg = try RelaypointClient.parseIrcLine(line)
        #expect(msg.command == "PRIVMSG")
        #expect(msg.params == ["#relaypoint", "hello world"])
        #expect((msg.tags["msgid"] ?? nil) == "m99")
        if case .user(let nick, let user, let host) = msg.prefix {
            #expect(nick == "alice")
            #expect(user == "~a")
            #expect(host == "example.org")
        } else {
            Issue.record("Expected user prefix")
        }
    }

    @Test
    func nickCompleterAndColors() {
        let members = [
            MemberInfo(nick: "founder", prefixes: "~@", user: nil, host: nil, account: nil, realname: nil, isAway: false, awayMessage: nil),
            MemberInfo(nick: "alice", prefixes: "", user: nil, host: nil, account: nil, realname: nil, isAway: false, awayMessage: nil),
            MemberInfo(nick: "echo-bot", prefixes: "", user: nil, host: nil, account: nil, realname: nil, isAway: false, awayMessage: nil),
        ]
        #expect(NickCompleter.complete(input: "ali", members: members) == "alice: ")
        #expect(NickCompleter.complete(input: "hey ech", members: members) == "hey echo-bot ")
        #expect(NickCompleter.complete(input: "/wh", members: members) == "/whois ")
        #expect(
            NickColor.color(for: "alice", colorScheme: .dark)
                == NickColor.color(for: "alice", colorScheme: .dark)
        )
        let darkNs1 = NickColor.nsColor(for: "alice", isDark: true)
        let darkNs2 = NickColor.nsColor(for: "ALICE", isDark: true)
        let lightNs = NickColor.nsColor(for: "alice", isDark: false)
        #expect(darkNs1 == darkNs2)
        #expect(darkNs1.brightnessComponent > lightNs.brightnessComponent)
    }

    @Test
    @MainActor
    func loopbackLifecycleShowcaseBurstAndFtsSearch() throws {
        let store = try RelaypointStore(dbPath: ":memory:", defaultNick: "swifttest")

        func waitUntil(timeout: TimeInterval, _ predicate: () -> Bool) -> Bool {
            let deadline = Date().addingTimeInterval(timeout)
            while Date() < deadline {
                store.drainPendingEvents()
                if predicate() { return true }
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
            return false
        }

        let connected = waitUntil(timeout: 5.0) {
            guard let lab = store.servers.first(where: { $0.config.id == "loopback-lab" }) else { return false }
            return lab.phase == .connected
                && lab.buffers.contains(where: {
                    $0.name == "#relaypoint"
                        && $0.joined
                        && !$0.members.isEmpty
                        && $0.channelModes.contains("n")
                        && $0.channelModes.contains("t")
                })
        }
        #expect(connected, "Loopback Lab should connect and join #relaypoint")
        #expect(store.selectedServer?.config.id == "loopback-lab")

        store.selectBuffer(serverId: "loopback-lab", bufferName: "#relaypoint")
        store.refreshInspector(serverId: "loopback-lab")
        #expect(store.selectedBuffer?.channelModes.contains("n") == true)
        #expect(store.selectedBuffer?.channelModes.contains("t") == true)

        store.toggleChannelMode("m")
        let modeUpdated = waitUntil(timeout: 3.0) {
            store.selectedBuffer?.channelModes.contains("m") == true
        }
        #expect(modeUpdated, "Toggling channel mode +m should update channelModes")

        let inspector = try #require(store.inspectorsByServer["loopback-lab"])
        #expect(inspector.capsEnabled.contains("sasl"))
        #expect(inspector.capsEnabled.contains("message-tags"))
        #expect(inspector.isupport["PREFIX"] != nil)

        // Trigger IRCv3 Showcase
        store.triggerIrcv3Showcase()
        let showcaseReady = waitUntil(timeout: 4.0) {
            guard let buf = store.selectedBuffer else { return false }
            return buf.messages.contains(where: { $0.redacted })
                && buf.messages.contains(where: { $0.standardReplyLevel != nil })
                && buf.members.contains(where: { $0.nick == "alice" && $0.host == "verified/alice" })
        }
        #expect(showcaseReady, "IRCv3 showcase should deliver chghost, redact, and standard reply")

        // Send message to echo-bot
        store.sendUserInput("ping echo-bot from swift test")
        let botReplied = waitUntil(timeout: 3.0) {
            store.selectedBuffer?.messages.contains(where: { $0.senderNick == "echo-bot" && $0.replyToMsgid != nil }) == true
        }
        #expect(botReplied)

        // Trigger 300-message burst
        store.triggerMockBurst(count: 300)
        let burstDone = waitUntil(timeout: 5.0) {
            (store.selectedBuffer?.messages.filter { $0.content.contains("[Burst #") }.count ?? 0) >= 300
        }
        #expect(burstDone, "300 burst messages should drain cleanly")

        // Verify raw logs captured entries
        let raw = store.rawLogsByServer["loopback-lab"] ?? []
        #expect(!raw.isEmpty)

        // Verify FTS5 search finds burst message
        let searchReady = waitUntil(timeout: 3.0) {
            !store.searchHistory(
                HistoryQueryDTO(query: "Burst #300", serverId: "loopback-lab", bufferName: "#relaypoint", limit: 10)
            ).isEmpty
        }
        #expect(searchReady, "FTS5 search should index and find Burst #300")
    }

    @Test
    @MainActor
    func credentialPreservationNickServAuthAndPersistedPreferences() throws {
        let tempDbUrl = FileManager.default.temporaryDirectory
            .appendingPathComponent("relaypoint-swift-m1-\(UUID().uuidString).sqlite3")
        defer { try? FileManager.default.removeItem(at: tempDbUrl) }

        func waitUntil(_ store: RelaypointStore, timeout: TimeInterval, _ predicate: () -> Bool) -> Bool {
            let deadline = Date().addingTimeInterval(timeout)
            while Date() < deadline {
                store.drainPendingEvents()
                if predicate() { return true }
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
            return false
        }

        do {
            let store = try RelaypointStore(
                dbPath: tempDbUrl.path,
                defaultNick: "swifttest",
                disableOsVault: true
            )

            let mockCfg = ServerConfig(
                id: "swift-nickserv",
                name: "Swift NickServ Lab",
                host: "loopback.relaypoint.local",
                port: 6697,
                useTls: false,
                verifyTls: false,
                nick: "swifttest",
                authMethod: .nickServ,
                saslMechanism: .auto,
                saslUsername: "",
                saslPassword: "relaypoint-demo",
                serverPassword: "bouncer-pw",
                autoConnect: true,
                autoJoin: ["#relaypoint"],
                isMock: true
            )
            store.addOrUpdateServer(mockCfg, isNew: true)

            let authed = waitUntil(store, timeout: 5.0) {
                guard let srv = store.servers.first(where: { $0.config.id == "swift-nickserv" }),
                      let insp = store.inspectorsByServer["swift-nickserv"]
                else { return false }
                return srv.phase == .connected
                    && insp.authenticatedAccount == "swifttest"
                    && insp.authStatus.contains("NickServ")
            }
            #expect(authed, "NickServ mock server should identify using blank-username nick fallback")

            let added = try #require(store.servers.first(where: { $0.config.id == "swift-nickserv" }))
            #expect(added.config.hasSaslPassword)
            #expect(added.config.hasServerPassword)
            #expect(added.config.saslPassword.isEmpty)
            #expect(added.config.serverPassword.isEmpty)
            #expect(store.inspectorsByServer["swift-nickserv"]?.secretBackend == "MemorySecretStore")

            // Update with blank password preserves stored secrets
            var updatePreserve = added.config
            updatePreserve.realname = "Updated Swift User"
            store.addOrUpdateServer(updatePreserve, isNew: false)
            let preserved = waitUntil(store, timeout: 2.0) {
                store.servers.first(where: { $0.config.id == "swift-nickserv" })?.config.realname == "Updated Swift User"
            }
            #expect(preserved)
            #expect(store.servers.first(where: { $0.config.id == "swift-nickserv" })?.config.hasSaslPassword == true)
            #expect(store.servers.first(where: { $0.config.id == "swift-nickserv" })?.config.hasServerPassword == true)

            // Clear SASL password explicitly
            var updateClear = try #require(store.servers.first(where: { $0.config.id == "swift-nickserv" })).config
            updateClear.clearSaslPassword = true
            store.addOrUpdateServer(updateClear, isNew: false)
            let cleared = waitUntil(store, timeout: 2.0) {
                store.servers.first(where: { $0.config.id == "swift-nickserv" })?.config.hasSaslPassword == false
            }
            #expect(cleared)

            // Persist preferences including highlight keywords
            store.preferences.highlightKeywords = ["deploy", "libera"]
            store.savePreferences()
        }

        // Reopen DB in a fresh store and confirm persisted preferences survive restart
        let reopened = try RelaypointStore(
            dbPath: tempDbUrl.path,
            defaultNick: "swifttest",
            disableOsVault: true
        )
        #expect(reopened.preferences.highlightKeywords == ["deploy", "libera"])
    }

    @Test
    func sessionProfileStoreAndRemoteDtos() throws {
        let suiteName = "relaypoint.test.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { UserDefaults.standard.removePersistentDomain(forName: suiteName) }

        let store = SessionProfileStore(defaults: defaults, useKeychain: false)
        let defaultProfile = store.loadProfile()
        #expect(defaultProfile.mode == .local)
        #expect(store.buildRemoteConfig(from: defaultProfile) == nil)

        var remoteProfile = SessionProfile(
            mode: .remote,
            remoteUrl: "wss://debian.tailnet.ts.net:8443/v1/ws",
            verifyTls: true,
            certFingerprintSha256: "AA:BB",
            allowInsecureWs: false,
            clientName: "TestMac"
        )
        store.saveProfile(remoteProfile)
        store.saveToken("rp_test_bearer_token")
        #expect(store.hasToken())
        #expect(store.loadToken() == "rp_test_bearer_token")

        let loaded = store.loadProfile()
        #expect(loaded == remoteProfile)
        let cfg = try #require(store.buildRemoteConfig(from: loaded))
        #expect(cfg.url == "wss://debian.tailnet.ts.net:8443/v1/ws")
        #expect(cfg.authToken == "rp_test_bearer_token")
        #expect(cfg.certFingerprintSha256 == "AA:BB")

        store.deleteToken()
        #expect(!store.hasToken())
        remoteProfile.mode = .local
        store.saveProfile(remoteProfile)
        #expect(store.loadProfile().mode == .local)

        // BufferSnapshot backward-compatibility decode without hasMoreHistory
        let legacyBufJson = """
        {
          "serverId": "srv-1",
          "name": "#general",
          "kind": "channel",
          "topic": null,
          "topicSetBy": null,
          "unreadCount": 0,
          "mentionCount": 0,
          "members": [],
          "messages": [],
          "joined": true
        }
        """
        let decodedBuf = try JSONDecoder().decode(BufferSnapshot.self, from: Data(legacyBufJson.utf8))
        #expect(decodedBuf.hasMoreHistory == false)

        // RemoteStatusChanged + SessionHydrated EngineEvent decoding
        let statusEventJson = """
        {
          "type": "remoteStatusChanged",
          "status": {
            "state": "connected",
            "url": "wss://box.ts.net:8443/v1/ws",
            "rttMs": 14,
            "daemonVersion": "0.1.0",
            "connectedClients": 1,
            "lastError": null,
            "tlsVerified": true,
            "observedFingerprint": null,
            "lastSyncMs": 1700000000000
          }
        }
        """
        let statusEv = try JSONDecoder().decode(EngineEvent.self, from: Data(statusEventJson.utf8))
        if case .remoteStatusChanged(let status) = statusEv {
            #expect(status.state == .connected)
            #expect(status.rttMs == 14)
        } else {
            Issue.record("Expected remoteStatusChanged")
        }

        let hydratedJson = """
        {
          "type": "sessionHydrated",
          "snapshot": {
            "servers": [],
            "version": "0.1.0",
            "preferencesJson": null
          }
        }
        """
        let hydratedEv = try JSONDecoder().decode(EngineEvent.self, from: Data(hydratedJson.utf8))
        if case .sessionHydrated(let snap) = hydratedEv {
            #expect(snap.version == "0.1.0")
        } else {
            Issue.record("Expected sessionHydrated")
        }
    }

    @Test
    @MainActor
    func localBufferHistoryPagination() async throws {
        let tempDbUrl = FileManager.default.temporaryDirectory
            .appendingPathComponent("relaypoint-swift-hist-\(UUID().uuidString).sqlite3")
        defer { try? FileManager.default.removeItem(at: tempDbUrl) }

        func waitUntil(_ store: RelaypointStore, timeout: TimeInterval, _ predicate: () -> Bool) -> Bool {
            let deadline = Date().addingTimeInterval(timeout)
            while Date() < deadline {
                store.drainPendingEvents()
                if predicate() { return true }
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
            return false
        }

        do {
            let store = try RelaypointStore(
                dbPath: tempDbUrl.path,
                defaultNick: "histuser",
                disableOsVault: true
            )
            let connected = waitUntil(store, timeout: 5.0) {
                store.servers.first(where: { $0.config.id == "loopback-lab" })?.phase == .connected
                    && store.servers.first(where: { $0.config.id == "loopback-lab" })?.buffers.contains(where: { $0.name == "#relaypoint" && $0.joined }) == true
            }
            #expect(connected)

            store.selectBuffer(serverId: "loopback-lab", bufferName: "#relaypoint")
            store.triggerMockBurst(count: 250)
            let burstPersisted = waitUntil(store, timeout: 5.0) {
                !store.searchHistory(
                    HistoryQueryDTO(query: "Burst #250", serverId: "loopback-lab", bufferName: "#relaypoint", limit: 5)
                ).isEmpty
            }
            #expect(burstPersisted)
        }

        // Reopen DB: initial snapshot caps at 200 messages and advertises hasMoreHistory
        let reopened = try RelaypointStore(
            dbPath: tempDbUrl.path,
            defaultNick: "histuser",
            disableOsVault: true
        )
        let chan = try #require(
            reopened.servers
                .first(where: { $0.config.id == "loopback-lab" })?
                .buffers
                .first(where: { $0.name == "#relaypoint" })
        )
        let beforeCount = chan.messages.count
        #expect(beforeCount >= 200 && beforeCount < 250)
        #expect(chan.hasMoreHistory == true)

        await reopened.loadOlderHistory(serverId: "loopback-lab", bufferName: "#relaypoint")
        let updated = try #require(
            reopened.servers
                .first(where: { $0.config.id == "loopback-lab" })?
                .buffers
                .first(where: { $0.name == "#relaypoint" })
        )
        #expect(updated.messages.count > beforeCount)
        #expect(Set(updated.messages.map(\.id)).count == updated.messages.count)
        #expect(updated.messages.contains(where: { $0.content.contains("[Burst #1/250]") }))
    }

    @Test
    @MainActor
    func xchatAquaPreferencesBackwardCompatAndRoundTrip() throws {
        let legacyJson = """
        {
          "theme": "dark",
          "compactTypography": true,
          "timestampStyle": "seconds24h",
          "showJoinPartQuit": false,
          "enableNotifications": true,
          "fontStyle": "monospace",
          "highlightKeywords": ["aqua", "azure"]
        }
        """
        let decodedLegacy = try JSONDecoder().decode(UserPreferences.self, from: Data(legacyJson.utf8))
        #expect(decodedLegacy.theme == .dark)
        #expect(decodedLegacy.compactTypography == true)
        #expect(decodedLegacy.timestampStyle == .seconds24h)
        #expect(decodedLegacy.showJoinPartQuit == false)
        #expect(decodedLegacy.fontStyle == .monospace)
        #expect(decodedLegacy.highlightKeywords == ["aqua", "azure"])
        #expect(decodedLegacy.channelSwitcherStyle == .tabs)
        #expect(decodedLegacy.tabBarPosition == .top)
        #expect(decodedLegacy.colorPalette == .xchatAqua)
        #expect(decodedLegacy.glassStyle == .liquidGlass)
        #expect(decodedLegacy.showLagMeters == true)
        #expect(decodedLegacy.eventAlerts.count == AlertEventKind.allCases.count)

        let tempDbUrl = FileManager.default.temporaryDirectory
            .appendingPathComponent("relaypoint-swift-aqua-prefs-\(UUID().uuidString).sqlite3")
        defer { try? FileManager.default.removeItem(at: tempDbUrl) }

        do {
            let store = try RelaypointStore(
                dbPath: tempDbUrl.path,
                defaultNick: "aquatest",
                disableOsVault: true
            )
            store.preferences.channelSwitcherStyle = .tabsAndSidebar
            store.preferences.tabBarPosition = .bottom
            store.preferences.colorPalette = .modernAzure
            store.preferences.glassStyle = .translucent
            store.preferences.fontStyle = .sfMono
            store.preferences.fontSize = 14.0
            store.preferences.nickCompletionSuffix = ", "
            store.preferences.showUserlistPrefixes = true
            store.preferences.alertsOnlyWhenInactive = false
            store.preferences.bounceDockContinuously = true
            if let idx = store.preferences.eventAlerts.firstIndex(where: { $0.kind == .privateMessage }) {
                store.preferences.eventAlerts[idx].soundName = "Ping"
                store.preferences.eventAlerts[idx].bounceDock = false
            }
            store.savePreferences()
        }

        let reopened = try RelaypointStore(
            dbPath: tempDbUrl.path,
            defaultNick: "aquatest",
            disableOsVault: true
        )
        #expect(reopened.preferences.channelSwitcherStyle == .tabsAndSidebar)
        #expect(reopened.preferences.tabBarPosition == .bottom)
        #expect(reopened.preferences.colorPalette == .modernAzure)
        #expect(reopened.preferences.glassStyle == .translucent)
        #expect(reopened.preferences.fontStyle == .sfMono)
        #expect(reopened.preferences.fontSize == 14.0)
        #expect(reopened.preferences.nickCompletionSuffix == ", ")
        #expect(reopened.preferences.showUserlistPrefixes == true)
        #expect(reopened.preferences.alertsOnlyWhenInactive == false)
        #expect(reopened.preferences.bounceDockContinuously == true)
        let dmRule = reopened.preferences.alertRule(for: .privateMessage)
        #expect(dmRule.soundName == "Ping")
        #expect(dmRule.bounceDock == false)
    }

    @Test
    @MainActor
    func openTabsOrderingNickSuffixAndUnreadWatermarks() throws {
        let members = [
            MemberInfo(nick: "alice", prefixes: "@", user: nil, host: nil, account: nil, realname: nil, isAway: false, awayMessage: nil),
        ]
        #expect(NickCompleter.complete(input: "ali", members: members, startOfLineSuffix: ", ") == "alice, ")

        let store = try RelaypointStore(dbPath: ":memory:", defaultNick: "tabtest")
        func waitUntil(timeout: TimeInterval, _ predicate: () -> Bool) -> Bool {
            let deadline = Date().addingTimeInterval(timeout)
            while Date() < deadline {
                store.drainPendingEvents()
                if predicate() { return true }
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
            return false
        }

        let ready = waitUntil(timeout: 5.0) {
            store.openTabs.contains(where: { $0.bufferName == "#relaypoint" && $0.joined })
        }
        #expect(ready)

        let tabs = store.openTabs
        let consoleTab = try #require(tabs.first(where: { $0.kind == .serverConsole }))
        #expect(consoleTab.displayTitle != "*status")

        let beforeSelected = store.selectedBuffer?.name
        store.selectAdjacentTab(delta: 1)
        let afterNext = store.selectedBuffer?.name
        if tabs.count > 1 {
            #expect(afterNext != beforeSelected)
        }

        store.selectBuffer(serverId: "loopback-lab", bufferName: "*status")
        store.selectBuffer(serverId: "loopback-lab", bufferName: "#relaypoint")
        let initialCount = store.selectedBuffer?.messages.count ?? 0
        store.triggerMockMention()
        let gotMention = waitUntil(timeout: 3.0) {
            (store.selectedBuffer?.messages.count ?? 0) > initialCount
        }
        #expect(gotMention)
        #expect(store.unreadMarkerMessageId(for: "loopback-lab", bufferName: "#relaypoint") == nil)

        // Switching away and receiving another message creates a valid unread watermark divider.
        store.selectBuffer(serverId: "loopback-lab", bufferName: "*status")
        store.triggerMockMention()
        let gotNewInChannel = waitUntil(timeout: 3.0) {
            let chan = store.servers.first(where: { $0.config.id == "loopback-lab" })?.buffers.first(where: { $0.name == "#relaypoint" })
            return (chan?.unreadCount ?? 0) > 0 || (chan?.mentionCount ?? 0) > 0
        }
        #expect(gotNewInChannel)
        let marker = store.unreadMarkerMessageId(for: "loopback-lab", bufferName: "#relaypoint")
        #expect(marker != nil)

        // Switching back preserves the divider while viewing, then clears once the user participates.
        store.selectBuffer(serverId: "loopback-lab", bufferName: "#relaypoint")
        #expect(store.unreadMarkerMessageId(for: "loopback-lab", bufferName: "#relaypoint") == marker)
        store.sendUserInput("ack")
        #expect(store.unreadMarkerMessageId(for: "loopback-lab", bufferName: "#relaypoint") == nil)
    }

    @Test
    @MainActor
    func closingChannelAndDmTabsRemovesBuffersAndPreservesStatus() throws {
        let store = try RelaypointStore(dbPath: ":memory:", defaultNick: "closetest")

        func waitUntil(timeout: TimeInterval, _ predicate: () -> Bool) -> Bool {
            let deadline = Date().addingTimeInterval(timeout)
            while Date() < deadline {
                store.drainPendingEvents()
                if predicate() { return true }
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
            return false
        }

        let ready = waitUntil(timeout: 5.0) {
            store.openTabs.contains(where: { $0.bufferName == "#relaypoint" && $0.joined })
        }
        #expect(ready)

        // 1. Select #relaypoint and close it
        store.selectBuffer(serverId: "loopback-lab", bufferName: "#relaypoint")
        store.closeTab(serverId: "loopback-lab", bufferName: "#relaypoint")

        // Immediately gone from openTabs and selection moved off #relaypoint
        #expect(!store.openTabs.contains(where: { $0.serverId == "loopback-lab" && $0.bufferName.caseInsensitiveCompare("#relaypoint") == .orderedSame }))
        #expect(store.selectedBuffer?.name.caseInsensitiveCompare("#relaypoint") != .orderedSame)

        // Pump events so the loopback PART wire exchange finishes; #relaypoint must stay closed
        RunLoop.main.run(until: Date().addingTimeInterval(0.15))
        store.drainPendingEvents()
        #expect(!store.openTabs.contains(where: { $0.serverId == "loopback-lab" && $0.bufferName.caseInsensitiveCompare("#relaypoint") == .orderedSame }))

        // 2. Open DM and close it
        store.openDirectMessage(serverId: "loopback-lab", nick: "alice")
        let dmOpened = waitUntil(timeout: 2.0) {
            store.openTabs.contains(where: { $0.serverId == "loopback-lab" && $0.bufferName.caseInsensitiveCompare("alice") == .orderedSame })
        }
        #expect(dmOpened)

        store.closeTab(serverId: "loopback-lab", bufferName: "alice")
        #expect(!store.openTabs.contains(where: { $0.serverId == "loopback-lab" && $0.bufferName.caseInsensitiveCompare("alice") == .orderedSame }))
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        store.drainPendingEvents()
        #expect(!store.openTabs.contains(where: { $0.serverId == "loopback-lab" && $0.bufferName.caseInsensitiveCompare("alice") == .orderedSame }))

        // 3. *status cannot be closed
        store.closeTab(serverId: "loopback-lab", bufferName: "*status")
        #expect(store.openTabs.contains(where: { $0.serverId == "loopback-lab" && $0.kind == .serverConsole }))
    }

    @Test
    @MainActor
    func addAndConnectDoesNotDoubleConnectOrDropAndDisconnectClearsJoinedState() throws {
        let store = try RelaypointStore(dbPath: ":memory:", defaultNick: "conntest", disableOsVault: true)

        func waitUntil(timeout: TimeInterval, _ predicate: () -> Bool) -> Bool {
            let deadline = Date().addingTimeInterval(timeout)
            while Date() < deadline {
                store.drainPendingEvents()
                if predicate() { return true }
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
            return false
        }

        let newMock = ServerConfig(
            id: "add-connect-lab",
            name: "Add & Connect Lab",
            host: "loopback.relaypoint.local",
            port: 6697,
            useTls: false,
            verifyTls: false,
            nick: "conntest",
            authMethod: .none,
            autoConnect: true,
            autoJoin: ["#relaypoint"],
            isMock: true
        )
        store.addOrUpdateServer(newMock, isNew: true, connectNow: true)

        let connected = waitUntil(timeout: 5.0) {
            guard let srv = store.servers.first(where: { $0.config.id == "add-connect-lab" }) else { return false }
            return srv.phase == .connected
                && srv.buffers.contains(where: { $0.name == "#relaypoint" && $0.joined && !$0.members.isEmpty })
        }
        #expect(connected)

        // Rapidly calling connectServer twice must reconnect cleanly and stay connected
        store.connectServer("add-connect-lab")
        store.connectServer("add-connect-lab")
        let reconnected = waitUntil(timeout: 5.0) {
            guard let srv = store.servers.first(where: { $0.config.id == "add-connect-lab" }) else { return false }
            return srv.phase == .connected
                && srv.buffers.contains(where: { $0.name == "#relaypoint" && $0.joined })
        }
        #expect(reconnected)

        RunLoop.main.run(until: Date().addingTimeInterval(0.12))
        store.drainPendingEvents()
        #expect(store.servers.first(where: { $0.config.id == "add-connect-lab" })?.phase == .connected)

        // Disconnecting clears phase to .disconnected and marks channels unjoined with empty members
        store.disconnectServer("add-connect-lab")
        let disconnected = waitUntil(timeout: 2.0) {
            guard let srv = store.servers.first(where: { $0.config.id == "add-connect-lab" }),
                  let chan = srv.buffers.first(where: { $0.name == "#relaypoint" })
            else { return false }
            return srv.phase == .disconnected && !chan.joined && chan.members.isEmpty
        }
        #expect(disconnected)
    }
}
