import AppKit
import RelaypointCore
import SwiftUI

struct MemberListView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var filterText = ""
    @LocalState private var selectedNick: String? = nil

    var body: some View {
        let members = store.selectedBuffer?.members ?? []
        let filtered = filterText.isEmpty
            ? members
            : members.filter { $0.nick.localizedCaseInsensitiveContains(filterText) }
        let opCount = members.filter {
            $0.prefixes.contains("~") || $0.prefixes.contains("&") || $0.prefixes.contains("@")
        }.count
        let targetMember = selectedNick.flatMap { sel in
            members.first(where: { $0.nick.caseInsensitiveCompare(sel) == .orderedSame })
        }

        VStack(spacing: 0) {
            // HexChat / XChat Aqua top ops + total counter anchored strictly to top
            HStack {
                Text("\(opCount) ops, \(members.count) total")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                Spacer()
            }
            .padding(.horizontal, 10)
            .padding(.top, 8)
            .padding(.bottom, 6)

            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                TextField("Filter nicks…", text: $filterText)
                    .textFieldStyle(.plain)
                    .font(.caption)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(Color.secondary.opacity(0.1), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
            .padding(.horizontal, 8)
            .padding(.bottom, 6)

            Divider().opacity(0.45)

            if filtered.isEmpty {
                VStack(spacing: 6) {
                    Image(systemName: "person.2")
                        .font(.title3)
                        .foregroundStyle(.tertiary)
                    Text(store.selectedBuffer?.kind == .channel ? "No matching users" : "Channel user list")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(.top, 28)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 1) {
                        ForEach(filtered) { member in
                            memberRow(member)
                        }
                    }
                    .padding(.horizontal, 6)
                    .padding(.vertical, 4)
                }
                .scrollContentBackground(.hidden)
                .liquidSoftScrollEdges([.top, .bottom])
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            }

            Divider().opacity(0.45)

            // Classic HexChat 2-column quick action grid anchored to bottom
            let hasChannel = store.selectedBuffer?.kind == .channel
            let nick = targetMember?.nick
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 6), GridItem(.flexible(), spacing: 6)], spacing: 6) {
                quickActionButton("Op", disabled: !hasChannel || nick == nil) {
                    if let chan = store.selectedBuffer?.name, let n = nick {
                        store.sendUserInput("/mode \(chan) +o \(n)")
                    }
                }
                quickActionButton("DeOp", disabled: !hasChannel || nick == nil) {
                    if let chan = store.selectedBuffer?.name, let n = nick {
                        store.sendUserInput("/mode \(chan) -o \(n)")
                    }
                }
                quickActionButton("Kick", disabled: !hasChannel || nick == nil) {
                    if let chan = store.selectedBuffer?.name, let n = nick {
                        store.sendUserInput("/kick \(chan) \(n)")
                    }
                }
                quickActionButton("Whois", disabled: nick == nil) {
                    if let n = nick {
                        store.sendUserInput("/whois \(n)")
                    }
                }
                quickActionButton("Dialog", disabled: nick == nil) {
                    if let srvId = store.selectedServer?.config.id, let n = nick {
                        store.openDirectMessage(serverId: srvId, nick: n)
                    }
                }
                quickActionButton("Copy", disabled: nick == nil) {
                    if let m = targetMember {
                        let mask = (m.user != nil && m.host != nil)
                            ? "\(m.nick)!\(m.user!)@\(m.host!)"
                            : m.nick
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(mask, forType: .string)
                    }
                }
            }
            .padding(8)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .onChange(of: store.selectedBuffer?.id) { _, _ in
            selectedNick = nil
        }
    }

    @ViewBuilder
    private func quickActionButton(_ title: String, disabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.caption)
                .lineLimit(1)
                .frame(maxWidth: .infinity)
        }
        .liquidGlassButton()
        .controlSize(.small)
        .disabled(disabled)
    }

    @ViewBuilder
    private func memberRow(_ member: MemberInfo) -> some View {
        let isSelected = selectedNick?.caseInsensitiveCompare(member.nick) == .orderedSame
        let orbColor = prefixOrbColor(for: member.prefixes)

        HStack(spacing: 6) {
            if let orbColor {
                Circle()
                    .fill(orbColor)
                    .frame(width: 7, height: 7)
            } else {
                Color.clear
                    .frame(width: 7, height: 7)
            }

            if !member.prefixes.isEmpty {
                Text(member.prefixes)
                    .font(.system(.caption2, design: .monospaced).bold())
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: true, vertical: false)
            }

            Text(member.nick)
                .font(.callout)
                .foregroundStyle(
                    isSelected
                        ? Color.white
                        : (member.isAway ? Color.secondary : NickColor.color(for: member.nick, colorScheme: colorScheme))
                )
                .lineLimit(1)

            Spacer(minLength: 4)

            if member.isAway {
                Image(systemName: "moon.zzz.fill")
                    .font(.caption2)
                    .foregroundStyle(isSelected ? .white.opacity(0.85) : .secondary)
            } else if member.account != nil {
                Image(systemName: "checkmark.seal.fill")
                    .font(.caption2)
                    .foregroundStyle(isSelected ? .white.opacity(0.85) : Color.accentColor.opacity(0.65))
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 3.5)
        .background {
            if isSelected {
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(Color.accentColor)
            }
        }
        .contentShape(Rectangle())
        .help(tooltipText(for: member))
        .onTapGesture(count: 2) {
            if let srvId = store.selectedServer?.config.id {
                store.openDirectMessage(serverId: srvId, nick: member.nick)
            }
        }
        .onTapGesture {
            selectedNick = member.nick
        }
        .contextMenu {
            if let srvId = store.selectedServer?.config.id {
                Button("Direct Message \(member.nick)") {
                    store.openDirectMessage(serverId: srvId, nick: member.nick)
                }
                Button("WHOIS \(member.nick)") {
                    store.sendUserInput("/whois \(member.nick)")
                }
                if let chan = store.selectedBuffer?.name, store.selectedBuffer?.kind == .channel {
                    Divider()
                    Button("Op (+o)") { store.sendUserInput("/mode \(chan) +o \(member.nick)") }
                    Button("DeOp (-o)") { store.sendUserInput("/mode \(chan) -o \(member.nick)") }
                    Button("Kick") { store.sendUserInput("/kick \(chan) \(member.nick)") }
                }
                if let u = member.user, let h = member.host {
                    Divider()
                    Button("Copy Hostmask") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString("\(member.nick)!\(u)@\(h)", forType: .string)
                    }
                }
            }
        }
    }

    private func prefixOrbColor(for prefixes: String) -> Color? {
        if prefixes.contains("~") || prefixes.contains("&") { return .purple }
        if prefixes.contains("@") { return .green }
        if prefixes.contains("%") || prefixes.contains("+") { return .blue }
        return nil
    }

    private func tooltipText(for member: MemberInfo) -> String {
        var lines = [member.displayName]
        if let u = member.user, let h = member.host {
            lines.append("\(u)@\(h)")
        }
        if let acc = member.account {
            lines.append("Account: \(acc)")
        }
        if let real = member.realname {
            lines.append("Realname: \(real)")
        }
        if member.isAway {
            lines.append("Away: \(member.awayMessage ?? "Away")")
        }
        return lines.joined(separator: "\n")
    }
}
