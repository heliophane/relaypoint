import AppKit
import RelaypointCore
import SwiftUI

struct ChatTimelineView: View {
    @Bindable var store: RelaypointStore

    @Environment(\.colorScheme) private var colorScheme
    @LocalState private var hoveredMessageId: String? = nil
    @LocalState private var stickToBottom: Bool = true

    private var gutterWidth: CGFloat {
        store.preferences.compactTypography ? 174 : 192
    }

    var body: some View {
        let buffer = store.selectedBuffer
        let messages = visibleMessages(buffer?.messages ?? [])

        VStack(spacing: 0) {
            if let err = store.lastBannerError {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
                    Text(err)
                        .font(.caption)
                        .lineLimit(2)
                    Spacer()
                    Button("Dismiss") { store.lastBannerError = nil }
                        .liquidGlassButton()
                        .controlSize(.mini)
                        .fixedSize(horizontal: true, vertical: false)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .liquidGlassRounded(.regular, tint: .orange, cornerRadius: 10)
                .padding(.horizontal, 12)
                .padding(.top, 6)
            }

            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: store.preferences.compactTypography ? 1 : 3) {
                        ForEach(messages) { msg in
                            messageRow(msg)
                                .id(msg.id)
                        }
                        Color.clear
                            .frame(height: 1)
                            .id("bottom-anchor")
                    }
                    .padding(.vertical, 6)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(alignment: .leading) {
                    // Continuous HexChat / XChat Aqua vertical gutter separator
                    Rectangle()
                        .fill(IrcEventPalette.dividerColor(colorScheme))
                        .frame(width: 1)
                        .padding(.leading, gutterWidth)
                }
                .liquidSoftScrollEdges([.top, .bottom])
                .onChange(of: messages.last?.id) { _, _ in
                    if stickToBottom {
                        proxy.scrollTo("bottom-anchor", anchor: .bottom)
                    }
                }
                .onChange(of: buffer?.id) { _, _ in
                    stickToBottom = true
                    proxy.scrollTo("bottom-anchor", anchor: .bottom)
                }
                .overlay(alignment: .bottomTrailing) {
                    if messages.count > 30 {
                        Button {
                            stickToBottom = true
                            withAnimation(.snappy(duration: 0.2)) {
                                proxy.scrollTo("bottom-anchor", anchor: .bottom)
                            }
                        } label: {
                            Label("Latest", systemImage: "arrow.down")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                        .buttonStyle(.plain)
                        .liquidGlassCapsule(interactive: true)
                        .padding(.trailing, 14)
                        .padding(.bottom, 10)
                    }
                }
            }
        }
    }

    private func visibleMessages(_ raw: [ChatMessage]) -> [ChatMessage] {
        if store.preferences.showJoinPartQuit {
            return raw
        }
        return raw.filter {
            $0.kind != .join && $0.kind != .part && $0.kind != .quit
        }
    }

    private var bodyFont: Font {
        let size: CGFloat = store.preferences.compactTypography ? 11.5 : 12.5
        switch store.preferences.fontStyle {
        case .monospace:
            return .system(size: size, design: .monospaced)
        case .system:
            return .system(size: size + 0.5, design: .default)
        }
    }

    private var gutterFont: Font {
        let size: CGFloat = store.preferences.compactTypography ? 11.0 : 12.0
        return .system(size: size, design: .monospaced)
    }

    @ViewBuilder
    private func messageRow(_ msg: ChatMessage) -> some View {
        let isHovered = hoveredMessageId == msg.id
        let formattedTime = TimestampFormatterCache.formatChat(msg.timestampMs, style: store.preferences.timestampStyle)

        HStack(alignment: .firstTextBaseline, spacing: 0) {
            // Left Gutter: Timestamp + Right-aligned Nick / Event Symbol
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text("[\(formattedTime)]")
                    .font(gutterFont)
                    .foregroundStyle(.tertiary)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)

                Spacer(minLength: 4)

                gutterNickLabel(msg)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .padding(.leading, 10)
            .padding(.trailing, 10)
            .frame(width: gutterWidth, alignment: .trailing)

            // Right Column: Message Body + Reply Quote + Reactions
            VStack(alignment: .leading, spacing: 3) {
                if let replyNick = msg.replyPreviewNick ?? msg.replyToMsgid {
                    HStack(spacing: 5) {
                        RoundedRectangle(cornerRadius: 1)
                            .fill(Color.accentColor.opacity(0.7))
                            .frame(width: 2, height: 12)
                        Text("↩ \(replyNick):")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(Color.accentColor)
                        if let preview = msg.replyPreviewText {
                            Text(preview)
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                }

                messageBodyContent(msg)

                if !msg.reactions.isEmpty {
                    LiquidGlassCluster(spacing: 4) {
                        HStack(spacing: 5) {
                            ForEach(msg.reactions) { reaction in
                                Button {
                                    store.sendReaction(to: msg, emoji: reaction.emoji)
                                } label: {
                                    HStack(spacing: 3) {
                                        Text(reaction.emoji).font(.caption2)
                                        Text("\(reaction.nicks.count)")
                                            .font(.caption2.monospacedDigit().weight(.semibold))
                                    }
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .fixedSize(horizontal: true, vertical: false)
                                }
                                .buttonStyle(.plain)
                                .liquidGlassCapsule(tint: .accentColor, interactive: true)
                                .help(reaction.nicks.joined(separator: ", "))
                            }
                        }
                    }
                    .padding(.top, 1)
                }
            }
            .padding(.leading, 12)
            .padding(.trailing, 14)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, store.preferences.compactTypography ? 1 : 2)
        .background(rowBackground(msg, isHovered: isHovered))
        .overlay(alignment: .trailing) {
            if isHovered, msg.msgid != nil, !msg.redacted {
                hoverActions(for: msg)
                    .padding(.trailing, 10)
            }
        }
        .onHover { inside in
            hoveredMessageId = inside ? msg.id : (hoveredMessageId == msg.id ? nil : hoveredMessageId)
        }
    }

    @ViewBuilder
    private func gutterNickLabel(_ msg: ChatMessage) -> some View {
        switch msg.kind {
        case .privmsg:
            HStack(spacing: 2) {
                if !msg.senderPrefixes.isEmpty {
                    Text(msg.senderPrefixes)
                        .font(gutterFont.bold())
                        .foregroundStyle(.orange)
                }
                Text(msg.senderNick)
                    .font(gutterFont.weight(msg.isSelf ? .bold : .semibold))
                    .foregroundStyle(
                        msg.isSelf
                            ? Color.accentColor
                            : NickColor.color(for: msg.senderNick, colorScheme: colorScheme)
                    )
            }
        case .notice:
            Text("-\(msg.senderNick)-")
                .font(gutterFont.weight(.semibold))
                .foregroundStyle(.orange)
        case .action, .join, .part, .quit, .nick, .topic, .mode, .system, .standardReply:
            Text("*")
                .font(gutterFont.bold())
                .foregroundStyle(eventTextColor(for: msg))
        }
    }

    @ViewBuilder
    private func messageBodyContent(_ msg: ChatMessage) -> some View {
        switch msg.kind {
        case .privmsg, .notice:
            Text(msg.content)
                .font(bodyFont)
                .italic(msg.redacted)
                .foregroundStyle(msg.redacted ? .secondary : .primary)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)

        case .action:
            (Text("\(msg.senderNick) ")
                .font(bodyFont.weight(.semibold))
                .foregroundStyle(NickColor.color(for: msg.senderNick, colorScheme: colorScheme))
             + Text(msg.content)
                .font(bodyFont))
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)

        case .standardReply:
            let badgeColor: Color = switch msg.standardReplyLevel {
            case .fail: .red
            case .warn: .orange
            default: .blue
            }
            HStack(spacing: 6) {
                Text((msg.standardReplyLevel?.rawValue ?? "note").uppercased())
                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1.5)
                    .background(badgeColor.opacity(0.2), in: Capsule())
                    .foregroundStyle(badgeColor)
                    .fixedSize(horizontal: true, vertical: false)
                Text(msg.content)
                    .font(bodyFont)
                    .textSelection(.enabled)
            }

        case .join, .part, .quit, .nick, .topic, .mode, .system:
            Text(msg.content)
                .font(bodyFont)
                .foregroundStyle(eventTextColor(for: msg))
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func eventTextColor(for msg: ChatMessage) -> Color {
        switch msg.kind {
        case .join: return IrcEventPalette.joinColor(colorScheme)
        case .part, .quit: return IrcEventPalette.partQuitColor(colorScheme)
        case .nick: return IrcEventPalette.nickColor(colorScheme)
        case .mode, .topic: return IrcEventPalette.modeTopicColor(colorScheme)
        case .standardReply: return .blue
        default: return .secondary
        }
    }

    @ViewBuilder
    private func hoverActions(for msg: ChatMessage) -> some View {
        LiquidGlassCluster(spacing: 4) {
            HStack(spacing: 3) {
                Button {
                    store.replyTargetMessage = msg
                } label: {
                    Image(systemName: "arrowshape.turn.up.left")
                        .font(.caption2)
                }
                .buttonStyle(.borderless)
                .help("Reply (+reply)")

                Button {
                    store.sendReaction(to: msg, emoji: "👍")
                } label: {
                    Text("👍").font(.caption2)
                }
                .buttonStyle(.borderless)
                .help("React 👍")

                Button {
                    store.sendReaction(to: msg, emoji: "🚀")
                } label: {
                    Text("🚀").font(.caption2)
                }
                .buttonStyle(.borderless)
                .help("React 🚀")

                if msg.isSelf {
                    Button {
                        store.redactMessage(msg)
                    } label: {
                        Image(systemName: "trash")
                            .font(.caption2)
                    }
                    .buttonStyle(.borderless)
                    .help("Redact Message")
                }

                if let msgid = msg.msgid {
                    Button {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(msgid, forType: .string)
                    } label: {
                        Image(systemName: "doc.on.doc")
                            .font(.caption2)
                    }
                    .buttonStyle(.borderless)
                    .help("Copy msgid: \(msgid)")
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .liquidGlassCapsule(interactive: true)
            .shadow(color: Color.black.opacity(0.12), radius: 5, y: 1)
        }
    }

    private func rowBackground(_ msg: ChatMessage, isHovered: Bool) -> Color {
        if msg.isHighlight {
            return IrcEventPalette.highlightBackground(colorScheme)
        }
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.04 : 0.03)
        }
        return Color.clear
    }
}
