import RelaypointCore
import SwiftUI

struct QuickSwitcherItem: Identifiable, Hashable {
    var id: String { "\(serverId)::\(bufferName)" }
    let serverId: String
    let serverName: String
    let bufferName: String
    let kind: BufferKind
    let unreadCount: UInt32
    let mentionCount: UInt32
}

struct QuickSwitcherView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var query: String = ""
    @LocalState private var selectedIndex: Int = 0
    @FocusState private var queryFocused: Bool

    var body: some View {
        let items = filteredItems()
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "bolt.horizontal.circle.fill")
                    .font(.title3)
                    .foregroundStyle(Color.accentColor)
                TextField("Jump to channel, DM, or server…", text: $query)
                    .textFieldStyle(.plain)
                    .font(.title3)
                    .focused($queryFocused)
                    .onSubmit {
                        if let target = items[safe: selectedIndex] ?? items.first {
                            select(target)
                        }
                    }
                    .onKeyPress(.upArrow) {
                        selectedIndex = max(0, selectedIndex - 1)
                        return .handled
                    }
                    .onKeyPress(.downArrow) {
                        if !items.isEmpty {
                            selectedIndex = min(items.count - 1, selectedIndex + 1)
                        }
                        return .handled
                    }
                    .onKeyPress(.escape) {
                        dismiss()
                        return .handled
                    }
            }
            .padding(14)

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            List(Array(items.enumerated()), id: \.element.id) { idx, item in
                HStack(spacing: 8) {
                    Image(systemName: item.kind == .channel ? "number" : (item.kind == .directMessage ? "person.crop.circle" : "terminal"))
                        .foregroundStyle(idx == selectedIndex ? Color.accentColor : Color.secondary)
                    Text(item.bufferName)
                        .font(.body.weight(.medium))
                    Text("in \(item.serverName)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Spacer()
                    if item.mentionCount > 0 {
                        Text("\(item.mentionCount)")
                            .font(.caption2.bold())
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(Color.red, in: Capsule())
                            .foregroundStyle(.white)
                    } else if item.unreadCount > 0 {
                        Text("\(item.unreadCount)")
                            .font(.caption2)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(Color.secondary.opacity(0.2), in: Capsule())
                    }
                }
                .padding(.vertical, 4)
                .padding(.horizontal, 6)
                .listRowBackground(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(idx == selectedIndex ? Color.accentColor.opacity(0.18) : Color.clear)
                )
                .contentShape(Rectangle())
                .onTapGesture {
                    select(item)
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .liquidSoftScrollEdges([.top, .bottom])

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

            HStack {
                Text("↑↓ Navigate   ·   ↵ Open   ·   Esc Close")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                Spacer()
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
        }
        .frame(width: 500, height: 370)
        .onAppear {
            queryFocused = true
        }
        .onChange(of: query) { _, _ in
            selectedIndex = 0
        }
    }

    private func filteredItems() -> [QuickSwitcherItem] {
        var all: [QuickSwitcherItem] = []
        for srv in store.servers {
            for buf in srv.buffers {
                all.append(QuickSwitcherItem(
                    serverId: srv.config.id,
                    serverName: srv.config.name,
                    bufferName: buf.name,
                    kind: buf.kind,
                    unreadCount: buf.unreadCount,
                    mentionCount: buf.mentionCount
                ))
            }
        }
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if q.isEmpty { return all }
        return all.filter {
            $0.bufferName.localizedCaseInsensitiveContains(q)
                || $0.serverName.localizedCaseInsensitiveContains(q)
        }
    }

    private func select(_ item: QuickSwitcherItem) {
        store.selectBuffer(serverId: item.serverId, bufferName: item.bufferName)
        dismiss()
    }
}

private extension Array {
    subscript(safe index: Int) -> Element? {
        indices.contains(index) ? self[index] : nil
    }
}
