import RelaypointCore
import SwiftUI

struct HistorySearchView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme

    @LocalState private var query: String = ""
    @LocalState private var scopeCurrentServer: Bool = true
    @LocalState private var scopeCurrentBuffer: Bool = false
    @LocalState private var hits: [HistorySearchHit] = []
    @LocalState private var isSearching: Bool = false
    @LocalState private var searchTask: Task<Void, Never>? = nil
    @FocusState private var queryFocused: Bool

    private var emptyTitle: String {
        if !query.isEmpty {
            return "No Matching Messages"
        }
        return store.sessionMode == .remote ? "Search Server History" : "Search Local History"
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(Color.accentColor)
                TextField(
                    store.sessionMode == .remote
                        ? "Search remote daemon SQLite FTS5 history…"
                        : "Search SQLite FTS5 message history…",
                    text: $query
                )
                .textFieldStyle(.plain)
                .font(.title3)
                .focused($queryFocused)
                .onSubmit { runSearch(immediate: true) }

                if isSearching {
                    ProgressView()
                        .controlSize(.small)
                }

                LiquidGlassCluster(spacing: 8) {
                    HStack(spacing: 8) {
                        Button("Search") { runSearch(immediate: true) }
                            .liquidGlassButton(prominent: true)
                            .controlSize(.small)
                        Button("Done") { dismiss() }
                            .liquidGlassButton()
                            .controlSize(.small)
                    }
                }
            }
            .padding(14)

            HStack(spacing: 16) {
                Toggle("Current Server Only", isOn: $scopeCurrentServer)
                Toggle("Current Buffer Only", isOn: $scopeCurrentBuffer)
                Spacer()
                Text("\(hits.count) results")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 14)
            .padding(.bottom, 8)

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            if hits.isEmpty {
                ContentUnavailableView(
                    emptyTitle,
                    systemImage: "text.magnifyingglass",
                    description: Text("Full-text search across persisted channels, nicks, and messages.")
                )
            } else {
                List(hits) { hit in
                    VStack(alignment: .leading, spacing: 3) {
                        HStack {
                            Text(hit.bufferName)
                                .font(.caption.bold())
                                .foregroundStyle(Color.accentColor)
                            Text(hit.senderNick)
                                .font(.caption.weight(.semibold))
                            Spacer()
                            Text(TimestampFormatterCache.formatDateTime(hit.timestampMs))
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        Text(hit.content)
                            .font(.callout)
                            .lineLimit(2)
                    }
                    .padding(.vertical, 3)
                    .contentShape(Rectangle())
                    .onTapGesture {
                        store.selectBuffer(serverId: hit.serverId, bufferName: hit.bufferName)
                        dismiss()
                    }
                }
                .listStyle(.plain)
                .scrollContentBackground(.hidden)
                .liquidSoftScrollEdges([.top, .bottom])
            }
        }
        .frame(width: 640, height: 480)
        .onAppear {
            queryFocused = true
        }
        .onDisappear {
            searchTask?.cancel()
        }
        .onChange(of: query) { _, _ in runSearch(immediate: false) }
        .onChange(of: scopeCurrentServer) { _, _ in runSearch(immediate: true) }
        .onChange(of: scopeCurrentBuffer) { _, _ in runSearch(immediate: true) }
    }

    private func runSearch(immediate: Bool) {
        searchTask?.cancel()
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            hits = []
            isSearching = false
            return
        }
        let srvId = scopeCurrentServer ? store.selectedServer?.config.id : nil
        let bufName = scopeCurrentBuffer ? store.selectedBuffer?.name : nil
        let dto = HistoryQueryDTO(query: trimmed, serverId: srvId, bufferName: bufName, limit: 150)

        isSearching = true
        searchTask = Task {
            if !immediate {
                try? await Task.sleep(nanoseconds: 120_000_000)
            }
            guard !Task.isCancelled else { return }
            let results = await store.searchHistoryAsync(dto)
            guard !Task.isCancelled else { return }
            hits = results
            isSearching = false
        }
    }
}
