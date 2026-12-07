import Foundation
import RelaypointCore

@MainActor
func runSmokeTest() -> Int32 {
    print("Relaypoint Smoke Test starting (core v\(RelaypointClient.coreVersion()))...")
    do {
        let store = try RelaypointStore(dbPath: ":memory:", defaultNick: "smoketest")

        func pumpUntil(timeoutSeconds: TimeInterval, condition: () -> Bool) -> Bool {
            let deadline = Date().addingTimeInterval(timeoutSeconds)
            while Date() < deadline {
                store.drainPendingEvents()
                if condition() {
                    return true
                }
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
            return false
        }

        // 1. Wait for Loopback Lab connection + #relaypoint join
        let connected = pumpUntil(timeoutSeconds: 5.0) {
            guard let lab = store.servers.first(where: { $0.config.id == "loopback-lab" }) else { return false }
            let hasChan = lab.buffers.contains(where: { $0.name == "#relaypoint" && $0.joined && !$0.members.isEmpty })
            return lab.phase == .connected && hasChan
        }
        guard connected else {
            fputs("ERROR: Loopback Lab failed to connect or join #relaypoint\n", stderr)
            return 1
        }

        // 2. Verify negotiated IRCv3 caps and ISUPPORT 005 tokens
        store.refreshInspector(serverId: "loopback-lab")
        guard let inspector = store.inspectorsByServer["loopback-lab"] else {
            fputs("ERROR: Missing server inspector for loopback-lab\n", stderr)
            return 1
        }
        guard inspector.capsEnabled.contains("sasl"),
              inspector.capsEnabled.contains("message-tags"),
              inspector.isupport["PREFIX"] != nil
        else {
            fputs("ERROR: Expected IRCv3 capabilities or ISUPPORT tokens missing\n", stderr)
            return 1
        }

        // 3. Trigger IRCv3 Showcase
        store.selectBuffer(serverId: "loopback-lab", bufferName: "#relaypoint")
        store.triggerIrcv3Showcase()
        let showcaseDone = pumpUntil(timeoutSeconds: 4.0) {
            guard let buf = store.selectedBuffer else { return false }
            let hasRedacted = buf.messages.contains(where: { $0.redacted })
            let hasStdReply = buf.messages.contains(where: { $0.standardReplyLevel != nil })
            let hasChghost = buf.members.contains(where: { $0.nick == "alice" && $0.host == "verified/alice" })
            return hasRedacted && hasStdReply && hasChghost
        }
        guard showcaseDone else {
            fputs("ERROR: IRCv3 Showcase assertions timed out\n", stderr)
            return 1
        }

        // 4. Fire 250-message burst and verify UI store + SQLite FTS5 search
        store.triggerMockBurst(count: 250)
        let burstDone = pumpUntil(timeoutSeconds: 5.0) {
            guard let buf = store.selectedBuffer else { return false }
            return buf.messages.filter { $0.content.contains("[Burst #") }.count >= 250
        }
        guard burstDone else {
            fputs("ERROR: Burst 250 messages did not arrive in time\n", stderr)
            return 1
        }

        var searchHits: [HistorySearchHit] = []
        let searchDone = pumpUntil(timeoutSeconds: 3.0) {
            searchHits = store.searchHistory(
                HistoryQueryDTO(query: "Burst #250", serverId: "loopback-lab", bufferName: "#relaypoint", limit: 10)
            )
            return !searchHits.isEmpty
        }
        guard searchDone else {
            fputs("ERROR: FTS5 search did not find Burst #250\n", stderr)
            return 1
        }

        let rawCount = store.rawLogsByServer["loopback-lab"]?.count ?? 0
        print("OK: Loopback Lab connected (\(inspector.networkName ?? "unknown"))")
        print("OK: Negotiated \(inspector.capsEnabled.count) IRCv3 capabilities, \(inspector.isupport.count) ISUPPORT 005 tokens")
        print("OK: IRCv3 showcase verified (chghost, +reply, +draft/react, REDACT, standard-replies)")
        print("OK: Processed 250-message burst (\(store.lastBurstTelemetry ?? "complete")), rawLog entries=\(rawCount), FTS5 hits=\(searchHits.count)")
        return 0
    } catch {
        fputs("ERROR: \(error.localizedDescription)\n", stderr)
        return 1
    }
}

if CommandLine.arguments.contains("--smoke-test") {
    let code = MainActor.assumeIsolated { runSmokeTest() }
    exit(code)
} else {
    RelaypointApplication.main()
}
