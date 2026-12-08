import AppKit
import RelaypointCore
import SwiftUI

struct DevToolsView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                Label("Protocol DevTools", systemImage: "wrench.and.screwdriver.fill")
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)

                Picker("", selection: $store.devToolsTab) {
                    ForEach(DevToolsTab.allCases) { tab in
                        Text(tab.title).tag(tab)
                    }
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .fixedSize()

                Spacer(minLength: 8)

                if let srv = store.selectedServer {
                    HStack(spacing: 5) {
                        Circle()
                            .fill(srv.phase == .connected ? Color.green : Color.orange)
                            .frame(width: 6, height: 6)
                        Text("\(srv.config.name) · \(srv.phase.label)")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(Color.secondary.opacity(0.1), in: Capsule())
                    .fixedSize(horizontal: true, vertical: false)
                }

                Button {
                    withAnimation(.snappy(duration: 0.2)) {
                        store.isDevToolsVisible = false
                    }
                } label: {
                    Image(systemName: "xmark")
                        .font(.caption.weight(.bold))
                }
                .buttonStyle(.borderless)
                .help("Close DevTools (⌥⌘I)")
                .fixedSize(horizontal: true, vertical: false)
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 8)

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            switch store.devToolsTab {
            case .rawConsole:
                RawInspectorView(store: store)
            case .stateInspector:
                StateInspectorView(store: store)
            case .loopbackLab:
                LoopbackLabView(store: store)
            }
        }
    }
}

private enum RawFilterChip: String, CaseIterable, Identifiable {
    case all = "All"
    case cap = "CAP"
    case sasl = "SASL"
    case batch = "BATCH"
    case tags = "Tags"
    case incoming = "In"
    case outgoing = "Out"

    var id: String { rawValue }
}

private struct RawInspectorView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var chip: RawFilterChip = .all
    @LocalState private var searchText: String = ""
    @LocalState private var rawSendText: String = ""
    @LocalState private var selectedEntryId: UInt64? = nil

    var body: some View {
        let allEntries = store.selectedRawLogs
        let filtered = allEntries.filter { entry in
            switch chip {
            case .all: break
            case .cap: if !entry.isCap { return false }
            case .sasl: if !entry.isSasl { return false }
            case .batch: if !entry.isBatch { return false }
            case .tags: if entry.tags.isEmpty { return false }
            case .incoming: if entry.direction != .incoming { return false }
            case .outgoing: if entry.direction != .outgoing { return false }
            }
            if !searchText.isEmpty {
                return entry.rawLine.localizedCaseInsensitiveContains(searchText)
                    || entry.command.localizedCaseInsensitiveContains(searchText)
            }
            return true
        }
        let selectedEntry = filtered.first(where: { $0.seq == selectedEntryId })

        VStack(spacing: 0) {
            HStack(spacing: 8) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 4) {
                        ForEach(RawFilterChip.allCases) { item in
                            let selected = chip == item
                            Button {
                                withAnimation(.snappy(duration: 0.16)) {
                                    chip = item
                                }
                            } label: {
                                Text(item.rawValue)
                                    .font(.caption2.weight(selected ? .bold : .medium))
                                    .lineLimit(1)
                                    .fixedSize(horizontal: true, vertical: false)
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 4)
                                    .background(
                                        selected
                                            ? Color.accentColor.opacity(0.24)
                                            : Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.055),
                                        in: Capsule()
                                    )
                                    .overlay {
                                        Capsule()
                                            .stroke(
                                                selected
                                                    ? Color.accentColor.opacity(0.65)
                                                    : Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.09),
                                                lineWidth: 0.75
                                            )
                                    }
                            }
                            .buttonStyle(.plain)
                            .foregroundStyle(selected ? .primary : .secondary)
                        }
                    }
                }

                HStack(spacing: 5) {
                    Image(systemName: "magnifyingglass")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                    TextField("Filter raw lines…", text: $searchText)
                        .textFieldStyle(.plain)
                        .font(.caption)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .frame(width: 170)
                .background(
                    Color.primary.opacity(colorScheme == .dark ? 0.09 : 0.06),
                    in: Capsule()
                )
                .overlay {
                    Capsule()
                        .stroke(Color.primary.opacity(colorScheme == .dark ? 0.13 : 0.09), lineWidth: 0.75)
                }

                Button(store.isRawLogPaused ? "Resume" : "Pause") {
                    store.isRawLogPaused.toggle()
                }
                .liquidGlassButton(prominent: store.isRawLogPaused)
                .controlSize(.mini)
                .fixedSize(horizontal: true, vertical: false)

                Button("Copy All") {
                    let dump = filtered.map(\.rawLine).joined(separator: "\n")
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(dump, forType: .string)
                }
                .liquidGlassButton()
                .controlSize(.mini)
                .fixedSize(horizontal: true, vertical: false)

                Button("Clear") {
                    if let id = store.selectedServer?.config.id {
                        store.clearRawLog(serverId: id)
                    }
                }
                .liquidGlassButton()
                .controlSize(.mini)
                .fixedSize(horizontal: true, vertical: false)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        ForEach(filtered) { entry in
                            rawRow(entry)
                                .id(entry.seq)
                        }
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                }
                .liquidSoftScrollEdges([.top, .bottom])
                .onChange(of: filtered.last?.seq) { _, seq in
                    if !store.isRawLogPaused, let seq {
                        proxy.scrollTo(seq, anchor: .bottom)
                    }
                }
            }

            if let entry = selectedEntry, !entry.tags.isEmpty {
                Rectangle()
                    .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                    .frame(height: 0.75)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Text("IRCv3 Tags:")
                            .font(.caption2.bold())
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: true, vertical: false)
                        ForEach(entry.tags.keys.sorted(), id: \.self) { key in
                            let val = (entry.tags[key] ?? nil) ?? "(flag)"
                            Text("\(key)=\(val)")
                                .font(.system(size: 10, design: .monospaced))
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2.5)
                                .background(Color.cyan.opacity(0.14), in: Capsule())
                                .fixedSize(horizontal: true, vertical: false)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 5)
                }
            }

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            HStack(spacing: 8) {
                Text("RAW ›")
                    .font(.system(.caption, design: .monospaced).bold())
                    .foregroundStyle(Color.accentColor)
                    .fixedSize(horizontal: true, vertical: false)
                TextField("Send raw IRC line (e.g. CAP LS 302, PING :123, WHOIS alice)", text: $rawSendText)
                    .textFieldStyle(.plain)
                    .font(.system(.caption, design: .monospaced))
                    .onSubmit(sendRaw)
                Button("Send") { sendRaw() }
                    .liquidGlassButton(prominent: true)
                    .controlSize(.mini)
                    .fixedSize(horizontal: true, vertical: false)
                if store.selectedServer?.config.isMock == true {
                    Button("Inject Server Line") {
                        let line = rawSendText.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !line.isEmpty {
                            store.injectRawServerLine(line)
                            rawSendText = ""
                        }
                    }
                    .liquidGlassButton()
                    .controlSize(.mini)
                    .fixedSize(horizontal: true, vertical: false)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
        }
    }

    @ViewBuilder
    private func rawRow(_ entry: RawIrcEntry) -> some View {
        let isSel = selectedEntryId == entry.seq
        HStack(alignment: .top, spacing: 8) {
            Text(TimestampFormatterCache.formatRawMillis(entry.timestampMs))
                .font(.system(size: 10.5, design: .monospaced))
                .foregroundStyle(.tertiary)
                .fixedSize(horizontal: true, vertical: false)

            Text(entry.direction == .incoming ? "IN " : "OUT")
                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                .padding(.horizontal, 5)
                .padding(.vertical, 1.5)
                .background(
                    (entry.direction == .incoming ? Color.blue : Color.green).opacity(0.18),
                    in: Capsule()
                )
                .foregroundStyle(entry.direction == .incoming ? .blue : .green)
                .fixedSize(horizontal: true, vertical: false)

            Text(RawIrcHighlighter.highlight(entry.rawLine, command: entry.command, colorScheme: colorScheme))
                .font(.system(size: 11, design: .monospaced))
                .textSelection(.enabled)

            Spacer(minLength: 4)

            if !entry.tags.isEmpty {
                Text("\(entry.tags.count) tags")
                    .font(.system(size: 9.5, design: .monospaced))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(Color.cyan.opacity(0.12), in: Capsule())
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: true, vertical: false)
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .background(isSel ? Color.accentColor.opacity(0.14) : Color.clear, in: RoundedRectangle(cornerRadius: 6))
        .contentShape(Rectangle())
        .onTapGesture {
            selectedEntryId = (selectedEntryId == entry.seq) ? nil : entry.seq
        }
        .contextMenu {
            Button("Copy Raw Line") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(entry.rawLine, forType: .string)
            }
        }
    }

    private func sendRaw() {
        let line = rawSendText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !line.isEmpty else { return }
        store.sendRawLine(line)
        rawSendText = ""
    }
}

private struct StateInspectorView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var isupportFilter: String = ""

    var body: some View {
        if let insp = store.selectedInspector {
            ScrollView {
                HStack(alignment: .top, spacing: 12) {
                    VStack(alignment: .leading, spacing: 10) {
                        inspectorCard("Connection & Transport") {
                            kvRow("Phase", insp.phase.label)
                            kvRow("Transport", insp.transport)
                            kvRow("Remote", insp.remoteAddress)
                            kvRow("Nick", insp.currentNick)
                            kvRow("Network", insp.networkName ?? "—")
                            kvRow("Auth Status", insp.authStatus)
                            kvRow("Account", insp.authenticatedAccount ?? "Not logged in")
                            kvRow("Credential Vault", insp.secretBackend)
                            kvRow("Traffic", "RX \(insp.rxLines) lines (\(insp.rxBytes) B) · TX \(insp.txLines) lines")
                            kvRow("Throughput", String(format: "%.1f msg/s", insp.msgsPerSec))
                        }

                        inspectorCard("TLS & Certificate Fingerprint") {
                            kvRow("TLS Enabled", insp.tls.enabled ? "Yes" : "No")
                            kvRow("Verified", insp.tls.verified ? "Yes" : "No")
                            if let fp = insp.tls.observedFingerprint {
                                HStack(spacing: 6) {
                                    Text("SHA-256")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                    Spacer()
                                    Text(fp)
                                        .font(.system(size: 10, design: .monospaced))
                                        .lineLimit(1)
                                        .truncationMode(.middle)
                                    Button("Copy") {
                                        NSPasteboard.general.clearContents()
                                        NSPasteboard.general.setString(fp, forType: .string)
                                    }
                                    .liquidGlassButton()
                                    .controlSize(.mini)
                                    .fixedSize(horizontal: true, vertical: false)
                                }
                            }
                            if let note = insp.tls.note {
                                kvRow("Note", note)
                            }
                        }

                        inspectorCard("Latency & Reconnect") {
                            kvRow("Last RTT", insp.latency.lastRttMs.map { "\($0) ms" } ?? "—")
                            kvRow("Avg / Min / Max", "\(insp.latency.avgRttMs.map(String.init) ?? "—") / \(insp.latency.minRttMs.map(String.init) ?? "—") / \(insp.latency.maxRttMs.map(String.init) ?? "—") ms")
                            kvRow("Pings / Pongs", "\(insp.latency.pingsSent) / \(insp.latency.pongsReceived)")
                            kvRow("Reconnect Attempts", "\(insp.reconnect.attempt)")
                            if let err = insp.reconnect.lastError {
                                kvRow("Last Error", err)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .topLeading)

                    VStack(alignment: .leading, spacing: 10) {
                        inspectorCard("IRCv3 Capabilities (\(insp.capsEnabled.count) enabled)") {
                            kvRow("CAP Phase", insp.capPhase.rawValue)
                            if !insp.capsEnabled.isEmpty {
                                FlowTagsView(items: insp.capsEnabled, tint: .green, values: insp.capsAvailable)
                            }
                            if !insp.capsRejected.isEmpty {
                                Text("Rejected:")
                                    .font(.caption2.bold())
                                    .foregroundStyle(.red)
                                FlowTagsView(items: insp.capsRejected, tint: .red, values: insp.capsAvailable)
                            }
                            Text("Available on server: \(insp.capsAvailable.count)")
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                        }

                        inspectorCard("Batches & Labels") {
                            kvRow("Active Batches", "\(insp.activeBatches.count)")
                            kvRow("Completed Batches", "\(insp.completedBatches)")
                            kvRow("Pending Labels", "\(insp.pendingLabels)")
                            ForEach(insp.activeBatches) { b in
                                Text("+\(b.reference) \(b.batchType) (\(b.messageCount) msgs)")
                                    .font(.system(.caption2, design: .monospaced))
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .topLeading)

                    VStack(alignment: .leading, spacing: 8) {
                        inspectorCard("ISUPPORT (005) · \(insp.isupport.count) tokens") {
                            HStack(spacing: 5) {
                                Image(systemName: "magnifyingglass")
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                                TextField("Search 005 tokens…", text: $isupportFilter)
                                    .textFieldStyle(.plain)
                                    .font(.caption)
                            }
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(Color.secondary.opacity(0.1), in: Capsule())

                            let sortedKeys = insp.isupport.keys.sorted().filter {
                                isupportFilter.isEmpty || $0.localizedCaseInsensitiveContains(isupportFilter)
                            }
                            ForEach(sortedKeys, id: \.self) { key in
                                kvRow(key, (insp.isupport[key] ?? nil) ?? "(flag)")
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .topLeading)
                }
                .padding(12)
            }
            .liquidSoftScrollEdges([.top, .bottom])
        } else {
            ContentUnavailableView("No Server Selected", systemImage: "network")
        }
    }

    @ViewBuilder
    private func inspectorCard<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title)
                .font(.caption.weight(.bold))
                .foregroundStyle(.secondary)
            content()
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            Color.primary.opacity(colorScheme == .dark ? 0.055 : 0.04),
            in: RoundedRectangle(cornerRadius: 12, style: .continuous)
        )
        .overlay {
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(
                    colorScheme == .dark ? Color.white.opacity(0.13) : Color.primary.opacity(0.10),
                    lineWidth: 0.75
                )
        }
    }

    @ViewBuilder
    private func kvRow(_ key: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(key)
                .font(.caption)
                .foregroundStyle(.secondary)
            Spacer(minLength: 8)
            Text(value)
                .font(.system(.caption, design: .monospaced))
                .multilineTextAlignment(.trailing)
                .textSelection(.enabled)
        }
    }
}

private struct FlowTagsView: View {
    let items: [String]
    let tint: Color
    let values: [String: String?]

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 115), spacing: 4)], alignment: .leading, spacing: 4) {
            ForEach(items, id: \.self) { cap in
                let capVal = (values[cap] ?? nil)
                Text(cap)
                    .font(.system(size: 10, design: .monospaced))
                    .lineLimit(1)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 3)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(tint.opacity(0.15), in: Capsule())
                    .foregroundStyle(tint)
                    .help(capVal.map { "\(cap)=\($0)" } ?? cap)
            }
        }
    }
}

private struct LoopbackLabView: View {
    @Bindable var store: RelaypointStore

    var body: some View {
        let isMock = store.selectedServer?.config.isMock == true
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                if !isMock {
                    HStack {
                        Image(systemName: "info.circle.fill")
                            .foregroundStyle(.blue)
                        Text("Select 'Relaypoint Loopback Lab' in the sidebar to run offline IRCv3 & burst benchmarks.")
                            .font(.callout)
                        Spacer()
                        if let lab = store.servers.first(where: { $0.config.isMock }) {
                            Button("Switch to Loopback Lab") {
                                store.selectBuffer(serverId: lab.config.id, bufferName: "#relaypoint")
                            }
                            .liquidGlassButton(prominent: true)
                            .controlSize(.small)
                            .fixedSize(horizontal: true, vertical: false)
                        }
                    }
                    .padding(10)
                    .liquidGlassRounded(.regular, tint: .blue, cornerRadius: 12)
                }

                LiquidGlassCluster(spacing: 8) {
                    HStack(spacing: 8) {
                        Button("Burst 100") { store.triggerMockBurst(count: 100) }
                            .liquidGlassButton()
                            .fixedSize(horizontal: true, vertical: false)
                            .disabled(!isMock)
                        Button("Burst 500") { store.triggerMockBurst(count: 500) }
                            .liquidGlassButton()
                            .fixedSize(horizontal: true, vertical: false)
                            .disabled(!isMock)
                        Button("Burst 1,000") { store.triggerMockBurst(count: 1000) }
                            .liquidGlassButton()
                            .fixedSize(horizontal: true, vertical: false)
                            .disabled(!isMock)

                        if let telemetry = store.lastBurstTelemetry {
                            Text(telemetry)
                                .font(.caption.monospacedDigit().weight(.medium))
                                .padding(.horizontal, 9)
                                .padding(.vertical, 4)
                                .background(Color.green.opacity(0.16), in: Capsule())
                                .foregroundStyle(.green)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                    }

                    HStack(spacing: 8) {
                        Button("Emit IRCv3 Feature Showcase") { store.triggerIrcv3Showcase() }
                            .liquidGlassButton(prominent: true)
                            .fixedSize(horizontal: true, vertical: false)
                            .disabled(!isMock)
                        Button("Emit Highlight Mention") { store.triggerMockMention() }
                            .liquidGlassButton()
                            .fixedSize(horizontal: true, vertical: false)
                            .disabled(!isMock)
                        Button("Emit Incoming DM") { store.triggerMockDM() }
                            .liquidGlassButton()
                            .fixedSize(horizontal: true, vertical: false)
                            .disabled(!isMock)
                        Button("Simulate Disconnect / Reconnect") { store.triggerMockDisconnect() }
                            .liquidGlassButton()
                            .fixedSize(horizontal: true, vertical: false)
                            .disabled(!isMock)
                    }
                }

                Text("Emits a `netjoin` BATCH, `CHGHOST`, `SETNAME`, `AWAY`, `ACCOUNT`, `CAP NEW`, `+reply`, `+draft/react`, `REDACT`, and `standard-replies` (`NOTE`/`WARN`) directly over the loopback wire.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(14)
        }
        .liquidSoftScrollEdges([.top, .bottom])
    }
}
