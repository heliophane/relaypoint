import AppKit
import RelaypointCore
import SwiftUI

struct MemberListView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var showFilter: Bool = false
    @LocalState private var filterText: String = ""
    @LocalState private var selectedNick: String? = nil
    @LocalState private var hoveredNick: String? = nil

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
            // Classic XChat Aqua top ops + total counter header with subtle filter toggle
            HStack(spacing: 4) {
                Text("\(opCount) ops, \(members.count) total")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)

                Spacer()

                Button {
                    withAnimation(.snappy(duration: 0.14)) {
                        showFilter.toggle()
                        if !showFilter {
                            filterText = ""
                        }
                    }
                } label: {
                    Image(systemName: showFilter ? "xmark.circle.fill" : "magnifyingglass")
                        .font(.system(size: 10.5))
                        .foregroundStyle(showFilter ? Color.accentColor : Color.secondary)
                }
                .buttonStyle(.plain)
                .help(showFilter ? "Hide Nick Filter" : "Filter Channel Users")
            }
            .padding(.horizontal, 10)
            .frame(height: 30)

            if showFilter {
                HStack(spacing: 5) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 10))
                        .foregroundStyle(.secondary)
                    TextField("Filter nicks…", text: $filterText)
                        .textFieldStyle(.plain)
                        .font(.caption)
                }
                .padding(.horizontal, 9)
                .padding(.vertical, 4.5)
                .background(
                    Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.065),
                    in: Capsule()
                )
                .overlay {
                    Capsule()
                        .stroke(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10), lineWidth: 0.75)
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 6)
            }

            Rectangle()
                .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                .frame(height: 0.75)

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

            if store.preferences.showLagMeters || store.preferences.showUserlistButtons {
                Rectangle()
                    .fill(GlassSurfacePalette.panelSubtleDivider(colorScheme))
                    .frame(height: 0.75)
            }

            if store.preferences.showLagMeters {
                lagAndActivityMeters
                    .padding(.horizontal, 8)
                    .padding(.top, 6)
                    .padding(.bottom, store.preferences.showUserlistButtons ? 4 : 8)
            }

            if store.preferences.showUserlistButtons {
                // Classic XChat Aqua 2x3 action button grid (Clear / Dialog / Ban / Kick / Op / DeOp)
                let hasChannel = store.selectedBuffer?.kind == .channel
                let hasBuffer = store.selectedBuffer != nil
                let nick = targetMember?.nick
                LazyVGrid(
                    columns: [GridItem(.flexible(), spacing: 5), GridItem(.flexible(), spacing: 5)],
                    spacing: 5
                ) {
                    quickActionButton("Clear", disabled: !hasBuffer) {
                        store.clearCurrentBuffer()
                    }
                    quickActionButton("Dialog", disabled: nick == nil) {
                        if let srvId = store.selectedServer?.config.id, let n = nick {
                            store.openDirectMessage(serverId: srvId, nick: n)
                        }
                    }
                    quickActionButton("Ban", disabled: !hasChannel || targetMember == nil) {
                        if let member = targetMember {
                            store.banMember(member)
                        }
                    }
                    quickActionButton("Kick", disabled: !hasChannel || nick == nil) {
                        if let chan = store.selectedBuffer?.name, let n = nick {
                            store.sendUserInput("/kick \(chan) \(n)")
                        }
                    }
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
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 8)
                .padding(.top, store.preferences.showLagMeters ? 2 : 8)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .onChange(of: store.selectedBuffer?.id) { _, _ in
            selectedNick = nil
            hoveredNick = nil
        }
    }

    @ViewBuilder
    private var lagAndActivityMeters: some View {
        let insp = store.selectedInspector
        let lastRtt = insp?.latency.lastRttMs
        let avgRtt = insp?.latency.avgRttMs
        let lagFraction: Double = {
            guard let rtt = lastRtt else { return 0.0 }
            // Logarithmic scale from 1ms..2000ms so typical IRC RTT (10-120ms) stays clearly legible.
            return min(1.0, max(0.08, log10(Double(max(1, rtt))) / log10(2000.0)))
        }()
        let lagColor: Color = {
            guard let rtt = lastRtt else { return .secondary.opacity(0.3) }
            if rtt < 120 { return .green }
            if rtt < 350 { return .orange }
            return .red
        }()
        let lagHelp: String = {
            if let rtt = lastRtt {
                if let avg = avgRtt {
                    return "Lagometer: \(rtt) ms (avg \(avg) ms)"
                }
                return "Lagometer: \(rtt) ms"
            }
            return "Lagometer: Waiting for server PING/PONG"
        }()

        let mps = insp?.msgsPerSec ?? 0
        let activityFraction = min(1.0, max(mps > 0 ? 0.08 : 0.0, mps / 25.0))
        let activityHelp = String(
            format: "Channel/Server Activity: %.1f msg/s (RX %llu / TX %llu lines)",
            mps,
            insp?.rxLines ?? 0,
            insp?.txLines ?? 0
        )

        VStack(spacing: 4) {
            aquaMeterBar(fraction: lagFraction, fillColor: lagColor)
                .help(lagHelp)

            aquaMeterBar(fraction: activityFraction, fillColor: Color.accentColor)
                .help(activityHelp)
        }
    }

    @ViewBuilder
    private func aquaMeterBar(fraction: Double, fillColor: Color) -> some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule()
                    .fill(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09))

                if fraction > 0 {
                    Capsule()
                        .fill(
                            LinearGradient(
                                colors: [fillColor.opacity(0.85), fillColor],
                                startPoint: .top,
                                endPoint: .bottom
                            )
                        )
                        .frame(width: max(5, geo.size.width * fraction))
                }
            }
            .overlay {
                Capsule()
                    .stroke(Color.primary.opacity(colorScheme == .dark ? 0.16 : 0.12), lineWidth: 0.75)
            }
        }
        .frame(height: 6.5)
    }

    @ViewBuilder
    private func quickActionButton(_ title: String, disabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 11, weight: .medium))
                .lineLimit(1)
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(AquaBevelButtonStyle())
        .disabled(disabled)
    }

    @ViewBuilder
    private func memberRow(_ member: MemberInfo) -> some View {
        let isSelected = selectedNick?.caseInsensitiveCompare(member.nick) == .orderedSame
        let isHovered = hoveredNick?.caseInsensitiveCompare(member.nick) == .orderedSame

        let textColor: Color = {
            if isSelected { return .white }
            if member.isAway { return .secondary }
            if store.preferences.colorizeUserlistNicks {
                return NickColor.color(for: member.nick, colorScheme: colorScheme)
            }
            return .primary
        }()

        HStack(spacing: 5) {
            if store.preferences.showUserlistOrbs {
                AquaStatusOrb(prefixes: member.prefixes, size: 8.5)
            }

            if store.preferences.showUserlistPrefixes && !member.prefixes.isEmpty {
                Text(member.prefixes)
                    .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(isSelected ? Color.white.opacity(0.9) : Color.secondary)
                    .fixedSize(horizontal: true, vertical: false)
            }

            Text(member.nick)
                .font(.system(size: 12))
                .foregroundStyle(textColor)
                .lineLimit(1)

            Spacer(minLength: 3)

            if member.isAway {
                Image(systemName: "moon.zzz.fill")
                    .font(.system(size: 9))
                    .foregroundStyle(isSelected ? .white.opacity(0.85) : .secondary.opacity(0.7))
            } else if member.account != nil {
                Image(systemName: "checkmark.seal.fill")
                    .font(.system(size: 9))
                    .foregroundStyle(isSelected ? .white.opacity(0.85) : Color.accentColor.opacity(0.55))
            }
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 3)
        .background {
            if isSelected {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(AquaAccent.activeTabGradient)
            } else if isHovered {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(Color.primary.opacity(colorScheme == .dark ? 0.09 : 0.055))
            }
        }
        .overlay {
            if isSelected {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .stroke(Color.white.opacity(colorScheme == .dark ? 0.22 : 0.34), lineWidth: 0.75)
            }
        }
        .contentShape(Rectangle())
        .onHover { inside in
            if inside {
                hoveredNick = member.nick
            } else if isHovered {
                hoveredNick = nil
            }
        }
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
                    Button("Voice (+v)") { store.sendUserInput("/mode \(chan) +v \(member.nick)") }
                    Button("DeVoice (-v)") { store.sendUserInput("/mode \(chan) -v \(member.nick)") }
                    Divider()
                    Button("Kick") { store.sendUserInput("/kick \(chan) \(member.nick)") }
                    Button("Ban (+b)") { store.banMember(member) }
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
