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
                && lab.buffers.contains(where: { $0.name == "#relaypoint" && $0.joined && !$0.members.isEmpty })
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
}
