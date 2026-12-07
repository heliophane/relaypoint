import RelaypointCore
import SwiftUI

struct HistorySearchView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.dismiss) private var dismiss

    @LocalState private var query: String = ""
    @LocalState private var scopeCurrentServer: Bool = true
    @LocalState private var scopeCurrentBuffer: Bool = false
    @LocalState private var hits: [HistorySearchHit] = []
    @FocusState private var queryFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(Color.accentColor)
                TextField("Search SQLite FTS5 message history…", text: $query)
                    .textFieldStyle(.plain)
                    .font(.title3)
                    .focused($queryFocused)
                    .onSubmit(runSearch)
                Button("Search", action: runSearch)
                    .liquidGlassButton(prominent: true)
                    .controlSize(.small)
                Button("Done") { dismiss() }
                    .liquidGlassButton()
                    .controlSize(.small)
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

            Divider().opacity(0.45)

            if hits.isEmpty {
                ContentUnavailableView(
                    query.isEmpty ? "Search Local History" : "No Matching Messages",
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
            }
        }
        .frame(width: 640, height: 480)
        .onAppear {
            queryFocused = true
        }
        .onChange(of: query) { _, _ in runSearch() }
        .onChange(of: scopeCurrentServer) { _, _ in runSearch() }
        .onChange(of: scopeCurrentBuffer) { _, _ in runSearch() }
    }

    private func runSearch() {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            hits = []
            return
        }
        let srvId = scopeCurrentServer ? store.selectedServer?.config.id : nil
        let bufName = scopeCurrentBuffer ? store.selectedBuffer?.name : nil
        hits = store.searchHistory(
            HistoryQueryDTO(query: trimmed, serverId: srvId, bufferName: bufName, limit: 150)
        )
    }
}
