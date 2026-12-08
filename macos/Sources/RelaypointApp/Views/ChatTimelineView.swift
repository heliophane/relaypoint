import AppKit
import RelaypointCore
import SwiftUI

private extension NSAttributedString.Key {
    static let relaypointMessageId = NSAttributedString.Key("RelaypointMessageId")
    static let relaypointHighlight = NSAttributedString.Key("RelaypointHighlight")
}

struct ChatTimelineView: View {
    @Bindable var store: RelaypointStore
    var topContentInset: CGFloat = 0
    var bottomContentInset: CGFloat = 0
    var onOpenSettings: () -> Void = {}

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @LocalState private var isAtBottom: Bool = true
    @LocalState private var scrollToBottomTrigger: Int = 0
    @LocalState private var topOverlayHeight: CGFloat = 0

    var body: some View {
        let buffer = store.selectedBuffer
        let messages = visibleMessages(buffer?.messages ?? [])
        let bufferKey = buffer.map { "\($0.serverId)\0\($0.name)" } ?? ""
        let unreadMarkerId = buffer.flatMap {
            store.preferences.showUnreadMarker
                ? store.unreadMarkerMessageId(for: $0.serverId, bufferName: $0.name)
                : nil
        }

        ZStack {
            IrcTranscriptView(
                bufferKey: bufferKey,
                messages: messages,
                colorScheme: colorScheme,
                prefs: store.preferences,
                unreadMarkerMessageId: unreadMarkerId,
                scrollToBottomTrigger: scrollToBottomTrigger,
                topContentInset: topContentInset + topOverlayHeight,
                bottomContentInset: bottomContentInset,
                isAtBottom: $isAtBottom,
                onReply: { msg in
                    store.replyTargetMessage = msg
                },
                onReact: { msg, emoji in
                    store.sendReaction(to: msg, emoji: emoji)
                },
                onRedact: { msg in
                    store.redactMessage(msg)
                },
                onCommitNickColumnWidth: { width in
                    store.preferences.nickColumnWidth = Double(width)
                    store.savePreferences()
                }
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .liquidSoftScrollEdges([.top, .bottom])
        }
        .overlay(alignment: .top) {
            VStack(spacing: 6) {
                if store.sessionMode == .remote, let status = store.remoteStatus, status.state != .connected {
                    HStack(spacing: 8) {
                        Image(systemName: status.state == .authFailed || status.state == .error ? "exclamationmark.octagon.fill" : "antenna.radiowaves.left.and.right")
                            .foregroundStyle(status.state == .authFailed || status.state == .error ? .red : .orange)
                        Text(status.lastError ?? "Remote daemon: \(status.state.label)")
                            .font(.caption)
                            .lineLimit(2)
                        Spacer()
                        if status.state == .authFailed || status.state == .error {
                            Button("Settings…") { onOpenSettings() }
                                .liquidGlassButton()
                                .controlSize(.mini)
                                .fixedSize(horizontal: true, vertical: false)
                        } else {
                            Button("Reconnect") { store.reconnectRemote() }
                                .liquidGlassButton()
                                .controlSize(.mini)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                    .liquidGlassBar(
                        cornerRadius: 12,
                        glassStyle: store.preferences.glassStyle,
                        reduceTransparency: reduceTransparency,
                        tint: status.state == .authFailed || status.state == .error ? .red : .orange
                    )
                }

                if let err = store.lastBannerError,
                   store.lastBannerErrorServerId == nil || store.lastBannerErrorServerId == store.selectedServer?.config.id
                {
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
                    .liquidGlassBar(
                        cornerRadius: 12,
                        glassStyle: store.preferences.glassStyle,
                        reduceTransparency: reduceTransparency,
                        tint: .orange
                    )
                }

                if let buffer, buffer.hasMoreHistory {
                    Button {
                        Task {
                            await store.loadOlderHistory(serverId: buffer.serverId, bufferName: buffer.name)
                        }
                    } label: {
                        Group {
                            if store.isLoadingOlderHistory {
                                HStack(spacing: 6) {
                                    ProgressView()
                                        .controlSize(.mini)
                                    Text("Loading older messages…")
                                }
                            } else {
                                Label("Load older messages", systemImage: "clock.arrow.circlepath")
                            }
                        }
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 5)
                        .fixedSize(horizontal: true, vertical: false)
                    }
                    .buttonStyle(.plain)
                    .liquidGlassCapsuleAware(
                        glassStyle: store.preferences.glassStyle,
                        reduceTransparency: reduceTransparency,
                        interactive: true
                    )
                    .disabled(store.isLoadingOlderHistory)
                }
            }
            .padding(.horizontal, 12)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { newHeight in
                let padded = newHeight > 1 ? newHeight + 8 : 0
                if abs(topOverlayHeight - padded) > 0.5 {
                    topOverlayHeight = padded
                }
            }
            .padding(.top, topContentInset + 6)
        }
        .overlay(alignment: .bottomTrailing) {
            if !isAtBottom && !messages.isEmpty {
                Button {
                    isAtBottom = true
                    scrollToBottomTrigger &+= 1
                } label: {
                    Label("Latest", systemImage: "arrow.down")
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .fixedSize(horizontal: true, vertical: false)
                }
                .buttonStyle(.plain)
                .liquidGlassCapsuleAware(
                    glassStyle: store.preferences.glassStyle,
                    reduceTransparency: reduceTransparency,
                    interactive: true
                )
                .padding(.trailing, 16)
                .padding(.bottom, bottomContentInset + 10)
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
}

struct TranscriptRenderStyle: Equatable {
    let isDark: Bool
    let compactTypography: Bool
    let timestampStyle: TimestampFormatStyle
    let showJoinPartQuit: Bool
    let fontStyle: TranscriptFontStyle
    let fontSize: Double
    let colorPalette: AquaColorPalette
    let showTimestamps: Bool
    let coloredNicks: Bool
    let indentNicks: Bool
    let showSeparatorLine: Bool
    let nickColumnWidth: Double

    init(isDark: Bool, prefs: UserPreferences) {
        self.isDark = isDark
        self.compactTypography = prefs.compactTypography
        self.timestampStyle = prefs.timestampStyle
        self.showJoinPartQuit = prefs.showJoinPartQuit
        self.fontStyle = prefs.fontStyle
        self.fontSize = prefs.fontSize
        self.colorPalette = prefs.colorPalette
        self.showTimestamps = prefs.showTimestamps
        self.coloredNicks = prefs.coloredNicks
        self.indentNicks = prefs.indentNicks
        self.showSeparatorLine = prefs.showSeparatorLine
        self.nickColumnWidth = prefs.nickColumnWidth
    }

    var gutterWidth: CGFloat {
        let base = CGFloat(min(max(nickColumnWidth, 130), 280))
        if !showTimestamps {
            return max(95, base - 58)
        }
        return compactTypography ? max(130, base - 10) : base
    }
}

private struct MessageFingerprint: Equatable {
    let id: String
    let redacted: Bool
    let isHighlight: Bool
    let reactionSignature: String

    init(_ msg: ChatMessage) {
        self.id = msg.id
        self.redacted = msg.redacted
        self.isHighlight = msg.isHighlight
        if msg.reactions.isEmpty {
            self.reactionSignature = ""
        } else {
            self.reactionSignature = msg.reactions
                .map { "\($0.emoji):\($0.nicks.count)" }
                .joined(separator: ",")
        }
    }
}

private struct IrcTranscriptView: NSViewRepresentable {
    let bufferKey: String
    let messages: [ChatMessage]
    let colorScheme: ColorScheme
    let prefs: UserPreferences
    let unreadMarkerMessageId: String?
    let scrollToBottomTrigger: Int
    let topContentInset: CGFloat
    let bottomContentInset: CGFloat
    @Binding var isAtBottom: Bool

    let onReply: (ChatMessage) -> Void
    let onReact: (ChatMessage, String) -> Void
    let onRedact: (ChatMessage) -> Void
    let onCommitNickColumnWidth: (CGFloat) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    func makeNSView(context: Context) -> NSScrollView {
        let scrollView = NSScrollView()
        scrollView.hasVerticalScroller = true
        scrollView.hasHorizontalScroller = false
        scrollView.autohidesScrollers = true
        scrollView.borderType = .noBorder
        scrollView.drawsBackground = false
        scrollView.backgroundColor = .clear
        scrollView.automaticallyAdjustsContentInsets = false
        let initialInsets = NSEdgeInsets(
            top: topContentInset,
            left: 0,
            bottom: bottomContentInset,
            right: 0
        )
        scrollView.contentInsets = initialInsets
        scrollView.scrollerInsets = initialInsets

        // Explicit TextKit 1 stack so layoutManager and background drawing remain predictable.
        let textStorage = NSTextStorage()
        let layoutManager = NSLayoutManager()
        textStorage.addLayoutManager(layoutManager)
        let textContainer = NSTextContainer(
            size: NSSize(width: 600, height: CGFloat.greatestFiniteMagnitude)
        )
        textContainer.widthTracksTextView = true
        textContainer.heightTracksTextView = false
        textContainer.lineFragmentPadding = 0
        layoutManager.addTextContainer(textContainer)

        let textView = IrcTranscriptTextView(frame: .zero, textContainer: textContainer)
        textView.isEditable = false
        textView.isSelectable = true
        textView.isRichText = true
        textView.allowsUndo = false
        textView.drawsBackground = true
        textView.backgroundColor = .clear
        textView.usesFindBar = true
        textView.isIncrementalSearchingEnabled = true
        textView.isAutomaticLinkDetectionEnabled = false
        textView.textContainerInset = NSSize(width: 0, height: 6)
        textView.minSize = NSSize(width: 0, height: 0)
        textView.maxSize = NSSize(
            width: CGFloat.greatestFiniteMagnitude,
            height: CGFloat.greatestFiniteMagnitude
        )
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.linkTextAttributes = [
            .foregroundColor: NSColor.linkColor,
            .underlineStyle: NSUnderlineStyle.single.rawValue,
            .cursor: NSCursor.pointingHand,
        ]
        textView.actionDelegate = context.coordinator

        scrollView.documentView = textView
        context.coordinator.attach(scrollView: scrollView, textView: textView)
        context.coordinator.update(from: self, scrollView: scrollView, textView: textView)
        return scrollView
    }

    func updateNSView(_ scrollView: NSScrollView, context: Context) {
        context.coordinator.parent = self
        guard let textView = scrollView.documentView as? IrcTranscriptTextView else { return }

        let contentWidth = scrollView.contentSize.width
        if contentWidth > 10, abs(textView.frame.width - contentWidth) > 0.5 {
            textView.setFrameSize(NSSize(width: contentWidth, height: textView.frame.height))
            textView.textContainer?.containerSize = NSSize(
                width: contentWidth,
                height: CGFloat.greatestFiniteMagnitude
            )
        }

        context.coordinator.update(from: self, scrollView: scrollView, textView: textView)
    }

    @MainActor
    final class Coordinator: NSObject {
        var parent: IrcTranscriptView
        weak var scrollView: NSScrollView?
        weak var textView: IrcTranscriptTextView?

        private var renderedBufferKey: String?
        private var renderedStyle: TranscriptRenderStyle?
        private var renderedFingerprints: [MessageFingerprint] = []
        private var messageLookup: [String: ChatMessage] = [:]
        private var lastScrollTrigger: Int = 0
        private var renderedTopInset: CGFloat = -1
        private var renderedBottomInset: CGFloat = -1
        private var contextTargetMessage: ChatMessage?

        nonisolated(unsafe) private var boundsObserver: NSObjectProtocol?

        init(parent: IrcTranscriptView) {
            self.parent = parent
        }

        deinit {
            if let boundsObserver {
                NotificationCenter.default.removeObserver(boundsObserver)
            }
        }

        func attach(scrollView: NSScrollView, textView: IrcTranscriptTextView) {
            self.scrollView = scrollView
            self.textView = textView
            scrollView.contentView.postsBoundsChangedNotifications = true
            boundsObserver = NotificationCenter.default.addObserver(
                forName: NSView.boundsDidChangeNotification,
                object: scrollView.contentView,
                queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.syncAtBottomState()
                }
            }
        }

        func message(withId id: String) -> ChatMessage? {
            messageLookup[id]
        }

        func commitNickColumnWidth(_ gutterWidth: CGFloat) {
            let stored = parent.prefs.showTimestamps ? gutterWidth : gutterWidth + 58
            let clamped = min(max(stored, 130), 280)
            parent.onCommitNickColumnWidth(clamped)
        }

        func buildContextMenu(for msg: ChatMessage?, in textView: IrcTranscriptTextView) -> NSMenu? {
            contextTargetMessage = msg
            let menu = NSMenu()

            if textView.selectedRange().length > 0 {
                let copyItem = NSMenuItem(title: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
                copyItem.target = textView
                menu.addItem(copyItem)
            }

            if let msg {
                let copyText = NSMenuItem(
                    title: "Copy Message Text",
                    action: #selector(copyMessageTextAction),
                    keyEquivalent: ""
                )
                copyText.target = self
                menu.addItem(copyText)

                let copyLine = NSMenuItem(
                    title: "Copy Full Line",
                    action: #selector(copyFullLineAction),
                    keyEquivalent: ""
                )
                copyLine.target = self
                menu.addItem(copyLine)

                if msg.msgid != nil {
                    let copyMsgId = NSMenuItem(
                        title: "Copy Message ID",
                        action: #selector(copyMessageIdAction),
                        keyEquivalent: ""
                    )
                    copyMsgId.target = self
                    menu.addItem(copyMsgId)
                }

                menu.addItem(.separator())

                let replyItem = NSMenuItem(
                    title: "Reply (+reply)",
                    action: #selector(replyToMessageAction),
                    keyEquivalent: ""
                )
                replyItem.target = self
                menu.addItem(replyItem)

                if msg.msgid != nil && !msg.redacted {
                    let reactThumb = NSMenuItem(
                        title: "React 👍",
                        action: #selector(reactThumbAction),
                        keyEquivalent: ""
                    )
                    reactThumb.target = self
                    menu.addItem(reactThumb)

                    let reactRocket = NSMenuItem(
                        title: "React 🚀",
                        action: #selector(reactRocketAction),
                        keyEquivalent: ""
                    )
                    reactRocket.target = self
                    menu.addItem(reactRocket)

                    let reactHeart = NSMenuItem(
                        title: "React ❤️",
                        action: #selector(reactHeartAction),
                        keyEquivalent: ""
                    )
                    reactHeart.target = self
                    menu.addItem(reactHeart)

                    if msg.isSelf {
                        menu.addItem(.separator())
                        let redactItem = NSMenuItem(
                            title: "Redact Message",
                            action: #selector(redactMessageAction),
                            keyEquivalent: ""
                        )
                        redactItem.target = self
                        menu.addItem(redactItem)
                    }
                }
            }

            menu.addItem(.separator())
            let selectAllItem = NSMenuItem(title: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
            selectAllItem.target = textView
            menu.addItem(selectAllItem)

            return menu
        }

        @objc private func copyMessageTextAction() {
            guard let msg = contextTargetMessage else { return }
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(msg.content, forType: .string)
        }

        @objc private func copyFullLineAction() {
            guard let msg = contextTargetMessage else { return }
            let time = TimestampFormatterCache.formatChat(msg.timestampMs, style: parent.prefs.timestampStyle)
            let nick = TranscriptFormatter.plainNickLabel(for: msg)
            let line = "[\(time)] \(nick) \(msg.content)"
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(line, forType: .string)
        }

        @objc private func copyMessageIdAction() {
            guard let msgid = contextTargetMessage?.msgid else { return }
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(msgid, forType: .string)
        }

        @objc private func replyToMessageAction() {
            guard let msg = contextTargetMessage else { return }
            parent.onReply(msg)
        }

        @objc private func reactThumbAction() {
            guard let msg = contextTargetMessage else { return }
            parent.onReact(msg, "👍")
        }

        @objc private func reactRocketAction() {
            guard let msg = contextTargetMessage else { return }
            parent.onReact(msg, "🚀")
        }

        @objc private func reactHeartAction() {
            guard let msg = contextTargetMessage else { return }
            parent.onReact(msg, "❤️")
        }

        @objc private func redactMessageAction() {
            guard let msg = contextTargetMessage else { return }
            parent.onRedact(msg)
        }

        func update(from view: IrcTranscriptView, scrollView: NSScrollView, textView: IrcTranscriptTextView) {
            let style = TranscriptRenderStyle(
                isDark: view.colorScheme == .dark,
                prefs: view.prefs
            )

            let dividerVisible = style.indentNicks && style.showSeparatorLine
            let appearanceChanged = textView.isDarkTheme != style.isDark
                || textView.gutterWidth != style.gutterWidth
                || textView.showSeparatorLine != dividerVisible
                || textView.colorPalette != style.colorPalette
                || textView.unreadMarkerMessageId != view.unreadMarkerMessageId
            textView.isDarkTheme = style.isDark
            textView.colorPalette = style.colorPalette
            textView.showSeparatorLine = dividerVisible
            textView.unreadMarkerMessageId = view.unreadMarkerMessageId
            if !textView.isDraggingSeparator {
                textView.gutterWidth = style.gutterWidth
            }
            if appearanceChanged {
                textView.window?.invalidateCursorRects(for: textView)
                textView.needsDisplay = true
            }

            let bufferChanged = renderedBufferKey != view.bufferKey
            let styleChanged = renderedStyle != style
            let newFingerprints = view.messages.map(MessageFingerprint.init)
            let wasAtBottom = computeIsAtBottom(scrollView: scrollView, textView: textView)

            var insetsChanged = false
            if abs(renderedTopInset - view.topContentInset) > 0.5
                || abs(renderedBottomInset - view.bottomContentInset) > 0.5
            {
                let insets = NSEdgeInsets(
                    top: view.topContentInset,
                    left: 0,
                    bottom: view.bottomContentInset,
                    right: 0
                )
                scrollView.contentInsets = insets
                scrollView.scrollerInsets = insets
                renderedTopInset = view.topContentInset
                renderedBottomInset = view.bottomContentInset
                insetsChanged = true
            }

            var needsScrollToBottom = false
            if view.scrollToBottomTrigger != lastScrollTrigger {
                lastScrollTrigger = view.scrollToBottomTrigger
                needsScrollToBottom = true
            }

            if !bufferChanged && !styleChanged && newFingerprints == renderedFingerprints {
                if needsScrollToBottom || (insetsChanged && wasAtBottom) {
                    scrollToBottom(scrollView: scrollView, textView: textView)
                    updateIsAtBottomBinding(true)
                } else if insetsChanged {
                    syncAtBottomState()
                }
                return
            }

            messageLookup = Dictionary(
                view.messages.map { ($0.id, $0) },
                uniquingKeysWith: { _, latest in latest }
            )

            let canIncrementalAppend = !bufferChanged
                && !styleChanged
                && newFingerprints.count > renderedFingerprints.count
                && Array(newFingerprints.prefix(renderedFingerprints.count)) == renderedFingerprints

            if canIncrementalAppend, let storage = textView.textStorage {
                let appendedMessages = view.messages[renderedFingerprints.count...]
                let chunk = NSMutableAttributedString()
                if storage.length > 0 {
                    chunk.append(NSAttributedString(string: "\n"))
                }
                for (offset, msg) in appendedMessages.enumerated() {
                    if offset > 0 {
                        chunk.append(NSAttributedString(string: "\n"))
                    }
                    chunk.append(TranscriptFormatter.format(message: msg, style: style))
                }
                storage.beginEditing()
                storage.append(chunk)
                storage.endEditing()

                if (wasAtBottom && NSEvent.pressedMouseButtons == 0) || needsScrollToBottom {
                    scrollToBottom(scrollView: scrollView, textView: textView)
                    updateIsAtBottomBinding(true)
                } else {
                    syncAtBottomState()
                }
            } else if let storage = textView.textStorage {
                let savedSelection = bufferChanged ? [] : textView.selectedRanges
                let savedClipOrigin = scrollView.contentView.bounds.origin
                let isPrepend = !bufferChanged
                    && !styleChanged
                    && !renderedFingerprints.isEmpty
                    && newFingerprints.count > renderedFingerprints.count
                    && Array(newFingerprints.suffix(renderedFingerprints.count)) == renderedFingerprints
                if isPrepend, let container = textView.textContainer {
                    textView.layoutManager?.ensureLayout(for: container)
                }
                let oldDocHeight = textView.frame.height

                let rebuilt = TranscriptFormatter.formatAll(messages: view.messages, style: style)
                storage.beginEditing()
                storage.setAttributedString(rebuilt)
                storage.endEditing()

                if isPrepend {
                    if let container = textView.textContainer {
                        textView.layoutManager?.ensureLayout(for: container)
                    }
                    let deltaHeight = max(0, textView.frame.height - oldDocHeight)
                    let adjustedOrigin = NSPoint(x: savedClipOrigin.x, y: savedClipOrigin.y + deltaHeight)
                    scrollView.contentView.scroll(to: adjustedOrigin)
                    scrollView.reflectScrolledClipView(scrollView.contentView)
                    syncAtBottomState()
                } else if bufferChanged || wasAtBottom || needsScrollToBottom {
                    if bufferChanged {
                        textView.setSelectedRange(NSRange(location: 0, length: 0))
                    } else {
                        restoreSelection(savedSelection, in: textView, maxLength: storage.length)
                    }
                    scrollToBottom(scrollView: scrollView, textView: textView)
                    updateIsAtBottomBinding(true)
                    if bufferChanged {
                        let expectedKey = view.bufferKey
                        DispatchQueue.main.async { [weak self, weak scrollView, weak textView] in
                            guard let self, let scrollView, let textView else { return }
                            guard self.renderedBufferKey == expectedKey else { return }
                            self.scrollToBottom(scrollView: scrollView, textView: textView)
                            self.updateIsAtBottomBinding(true)
                        }
                    }
                } else {
                    restoreSelection(savedSelection, in: textView, maxLength: storage.length)
                    scrollView.contentView.scroll(to: savedClipOrigin)
                    scrollView.reflectScrolledClipView(scrollView.contentView)
                    syncAtBottomState()
                }
            }

            renderedBufferKey = view.bufferKey
            renderedStyle = style
            renderedFingerprints = newFingerprints
        }

        private func restoreSelection(_ ranges: [NSValue], in textView: NSTextView, maxLength: Int) {
            guard !ranges.isEmpty, maxLength > 0 else { return }
            let clamped: [NSValue] = ranges.compactMap { val in
                let r = val.rangeValue
                let loc = min(r.location, maxLength)
                let len = min(r.length, maxLength - loc)
                return len > 0 ? NSValue(range: NSRange(location: loc, length: len)) : nil
            }
            if !clamped.isEmpty {
                textView.setSelectedRanges(clamped, affinity: .downstream, stillSelecting: false)
            }
        }

        private func computeIsAtBottom(scrollView: NSScrollView, textView: NSTextView) -> Bool {
            if let container = textView.textContainer {
                textView.layoutManager?.ensureLayout(for: container)
            }
            let docHeight = textView.frame.height
            let clipBounds = scrollView.contentView.bounds
            let insets = scrollView.contentInsets
            let visibleHeight = max(0, clipBounds.height - insets.top - insets.bottom)
            if docHeight <= visibleHeight + 8 {
                return true
            }
            return (clipBounds.maxY - insets.bottom) >= docHeight - 28
        }

        private func scrollToBottom(scrollView: NSScrollView, textView: NSTextView) {
            if let container = textView.textContainer {
                textView.layoutManager?.ensureLayout(for: container)
            }
            let docHeight = textView.frame.height
            let clipHeight = scrollView.contentView.bounds.height
            let insets = scrollView.contentInsets
            let targetY = max(-insets.top, docHeight + insets.bottom - clipHeight)
            scrollView.contentView.scroll(to: NSPoint(x: 0, y: targetY))
            scrollView.reflectScrolledClipView(scrollView.contentView)
        }

        private func syncAtBottomState() {
            guard let scrollView, let textView else { return }
            let atBottom = computeIsAtBottom(scrollView: scrollView, textView: textView)
            updateIsAtBottomBinding(atBottom)
        }

        private func updateIsAtBottomBinding(_ newValue: Bool) {
            if parent.isAtBottom != newValue {
                DispatchQueue.main.async { [parent] in
                    if parent.isAtBottom != newValue {
                        parent.isAtBottom = newValue
                    }
                }
            }
        }
    }
}

private final class IrcTranscriptTextView: NSTextView {
    var gutterWidth: CGFloat = 192
    var isDarkTheme: Bool = true
    var colorPalette: AquaColorPalette = .xchatAqua
    var showSeparatorLine: Bool = true
    var unreadMarkerMessageId: String? = nil
    private(set) var isDraggingSeparator: Bool = false

    weak var actionDelegate: IrcTranscriptView.Coordinator?

    override func resetCursorRects() {
        super.resetCursorRects()
        guard showSeparatorLine else { return }
        let strip = NSRect(x: floor(gutterWidth) - 4, y: bounds.minY, width: 8, height: bounds.height)
        addCursorRect(strip, cursor: .resizeLeftRight)
    }

    override func mouseDown(with event: NSEvent) {
        if showSeparatorLine {
            let point = convert(event.locationInWindow, from: nil)
            if abs(point.x - floor(gutterWidth)) <= 4.5 {
                isDraggingSeparator = true
                return
            }
        }
        super.mouseDown(with: event)
    }

    override func mouseDragged(with event: NSEvent) {
        if isDraggingSeparator {
            let point = convert(event.locationInWindow, from: nil)
            let maxAllowed = max(130, min(280, bounds.width - 140))
            gutterWidth = min(max(point.x, 110), maxAllowed)
            needsDisplay = true
            return
        }
        super.mouseDragged(with: event)
    }

    override func mouseUp(with event: NSEvent) {
        if isDraggingSeparator {
            isDraggingSeparator = false
            actionDelegate?.commitNickColumnWidth(gutterWidth)
            window?.invalidateCursorRects(for: self)
            return
        }
        super.mouseUp(with: event)
    }

    override func drawBackground(in rect: NSRect) {
        super.drawBackground(in: rect)

        if let layoutManager, let textContainer, let storage = textStorage, storage.length > 0 {
            let inset = textContainerInset
            let adjusted = rect.offsetBy(dx: -inset.width, dy: -inset.height)
            let glyphRange = layoutManager.glyphRange(forBoundingRect: adjusted, in: textContainer)
            let charRange = layoutManager.characterRange(forGlyphRange: glyphRange, actualGlyphRange: nil)
            let highlightColor = IrcEventPalette.nsHighlightBackground(isDark: isDarkTheme, palette: colorPalette)

            storage.enumerateAttribute(.relaypointHighlight, in: charRange, options: []) { value, attrRange, _ in
                guard (value as? Bool) == true else { return }
                let attrGlyphs = layoutManager.glyphRange(forCharacterRange: attrRange, actualCharacterRange: nil)
                let bounding = layoutManager.boundingRect(forGlyphRange: attrGlyphs, in: textContainer)
                let fillRect = NSRect(
                    x: 0,
                    y: bounding.minY + inset.height,
                    width: bounds.width,
                    height: bounding.height
                )
                if fillRect.intersects(rect) {
                    highlightColor.setFill()
                    fillRect.fill()
                }
            }

            if let markerId = unreadMarkerMessageId {
                storage.enumerateAttribute(.relaypointMessageId, in: charRange, options: []) { value, attrRange, stop in
                    guard let msgId = value as? String, msgId == markerId else { return }
                    let attrGlyphs = layoutManager.glyphRange(forCharacterRange: attrRange, actualCharacterRange: nil)
                    let bounding = layoutManager.boundingRect(forGlyphRange: attrGlyphs, in: textContainer)
                    let markerY = floor(bounding.maxY + inset.height) + 0.5
                    let lineRect = NSRect(x: 8, y: markerY, width: max(0, bounds.width - 16), height: 1.5)
                    if lineRect.intersects(rect) {
                        IrcEventPalette.nsUnreadMarkerColor(isDark: isDarkTheme).setFill()
                        lineRect.fill()
                    }
                    stop.pointee = true
                }
            }
        }

        if showSeparatorLine {
            IrcEventPalette.nsDividerColor(isDark: isDarkTheme).setFill()
            NSRect(x: floor(gutterWidth), y: rect.minY, width: 1.0, height: rect.height).fill()
        }
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        let targetMsg = message(atWindowPoint: event.locationInWindow)
        return actionDelegate?.buildContextMenu(for: targetMsg, in: self)
    }

    private func message(atWindowPoint windowPoint: NSPoint) -> ChatMessage? {
        guard let storage = textStorage,
              storage.length > 0,
              let layoutManager,
              let textContainer
        else { return nil }

        let viewPoint = convert(windowPoint, from: nil)
        let inset = textContainerInset
        let containerPoint = NSPoint(x: viewPoint.x - inset.width, y: viewPoint.y - inset.height)
        let usedRect = layoutManager.usedRect(for: textContainer)
        guard containerPoint.y >= 0, containerPoint.y <= usedRect.maxY + 6 else { return nil }

        var fraction: CGFloat = 0
        let glyphIndex = layoutManager.glyphIndex(
            for: containerPoint,
            in: textContainer,
            fractionOfDistanceThroughGlyph: &fraction
        )
        let charIndex = layoutManager.characterIndexForGlyph(at: glyphIndex)
        guard charIndex < storage.length else { return nil }
        guard let msgId = storage.attribute(.relaypointMessageId, at: charIndex, effectiveRange: nil) as? String else {
            return nil
        }
        return actionDelegate?.message(withId: msgId)
    }
}

@MainActor
enum TranscriptFormatter {
    private static let linkDetector: NSDataDetector? = try? NSDataDetector(
        types: NSTextCheckingResult.CheckingType.link.rawValue
    )

    static func formatAll(messages: [ChatMessage], style: TranscriptRenderStyle) -> NSAttributedString {
        let output = NSMutableAttributedString()
        for (idx, msg) in messages.enumerated() {
            if idx > 0 {
                output.append(NSAttributedString(string: "\n"))
            }
            output.append(format(message: msg, style: style))
        }
        return output
    }

    static func plainNickLabel(for msg: ChatMessage) -> String {
        switch msg.kind {
        case .privmsg:
            return "\(msg.senderPrefixes)\(msg.senderNick)"
        case .notice:
            return "-\(msg.senderNick)-"
        case .action, .join, .part, .quit, .nick, .topic, .mode, .system, .standardReply:
            return "*"
        }
    }

    static func resolveFont(style: TranscriptFontStyle, size: CGFloat, bold: Bool) -> NSFont {
        switch style {
        case .monospace:
            let name = bold ? "Menlo-Bold" : "Menlo-Regular"
            return NSFont(name: name, size: size)
                ?? NSFont.monospacedSystemFont(ofSize: size, weight: bold ? .bold : .regular)
        case .sfMono:
            return NSFont.monospacedSystemFont(ofSize: size, weight: bold ? .semibold : .regular)
        case .system:
            return NSFont.systemFont(ofSize: size + 0.5, weight: bold ? .semibold : .regular)
        }
    }

    static func format(message msg: ChatMessage, style: TranscriptRenderStyle) -> NSAttributedString {
        let gutterWidth = style.gutterWidth
        let compact = style.compactTypography
        let isDark = style.isDark
        let palette = style.colorPalette

        let baseSize = CGFloat(min(max(style.fontSize, 10), 20))
        let bodySize: CGFloat = compact ? max(10, baseSize - 0.5) : baseSize
        let gutterSize: CGFloat = max(10, bodySize - 0.5)

        let gutterFont = resolveFont(style: style.fontStyle == .system ? .sfMono : style.fontStyle, size: gutterSize, bold: false)
        let gutterBoldFont = resolveFont(style: style.fontStyle == .system ? .sfMono : style.fontStyle, size: gutterSize, bold: true)

        let bodyFont = resolveFont(style: style.fontStyle, size: bodySize, bold: false)
        let bodyBoldFont = resolveFont(style: style.fontStyle, size: bodySize, bold: true)
        let bodyItalicFont = NSFontManager.shared.convert(bodyFont, toHaveTrait: .italicFontMask)
        let captionFont = NSFont.systemFont(ofSize: 10.5, weight: .regular)
        let captionSemiboldFont = NSFont.systemFont(ofSize: 10.5, weight: .semibold)

        let mainPara = NSMutableParagraphStyle()
        if style.indentNicks {
            mainPara.firstLineHeadIndent = 10
            mainPara.headIndent = gutterWidth + 12
            mainPara.tailIndent = -14
            mainPara.paragraphSpacing = compact ? 1.5 : 3.5
            mainPara.lineSpacing = compact ? 1 : 2
            mainPara.tabStops = style.showTimestamps
                ? [
                    NSTextTab(textAlignment: .right, location: gutterWidth - 10),
                    NSTextTab(textAlignment: .left, location: gutterWidth + 12),
                ]
                : [
                    NSTextTab(textAlignment: .right, location: gutterWidth - 10),
                    NSTextTab(textAlignment: .left, location: gutterWidth + 12),
                ]
        } else {
            mainPara.firstLineHeadIndent = 10
            mainPara.headIndent = 26
            mainPara.tailIndent = -14
            mainPara.paragraphSpacing = compact ? 1.5 : 3.5
            mainPara.lineSpacing = compact ? 1 : 2
        }

        let result = NSMutableAttributedString()

        // Optional reply preview sub-line
        if let replyNick = msg.replyPreviewNick ?? msg.replyToMsgid {
            let replyPara = NSMutableParagraphStyle()
            let leftPad = style.indentNicks ? (gutterWidth + 12) : 26
            replyPara.firstLineHeadIndent = leftPad
            replyPara.headIndent = leftPad
            replyPara.tailIndent = -14
            replyPara.paragraphSpacing = 1

            let bar = NSAttributedString(
                string: "▏ ",
                attributes: [
                    .font: captionSemiboldFont,
                    .foregroundColor: NSColor.controlAccentColor.withAlphaComponent(0.75),
                    .paragraphStyle: replyPara,
                ]
            )
            let header = NSAttributedString(
                string: "↩ \(replyNick):",
                attributes: [
                    .font: captionSemiboldFont,
                    .foregroundColor: NSColor.controlAccentColor,
                    .paragraphStyle: replyPara,
                ]
            )
            result.append(bar)
            result.append(header)
            if let preview = msg.replyPreviewText, !preview.isEmpty {
                let singleLine = preview.replacingOccurrences(of: "\n", with: " ")
                let snippet = singleLine.count > 120 ? String(singleLine.prefix(120)) + "…" : singleLine
                result.append(NSAttributedString(
                    string: " \(snippet)",
                    attributes: [
                        .font: captionFont,
                        .foregroundColor: NSColor.secondaryLabelColor,
                        .paragraphStyle: replyPara,
                    ]
                ))
            }
            result.append(NSAttributedString(string: "\n"))
        }

        let formattedTime = TimestampFormatterCache.formatChat(msg.timestampMs, style: style.timestampStyle)
        let tsString = "[\(formattedTime)]"
        let tsWidth = style.showTimestamps
            ? (tsString as NSString).size(withAttributes: [.font: gutterFont]).width
            : 0
        let maxNickWidth = max(44, gutterWidth - (style.showTimestamps ? 28 : 20) - tsWidth)

        let line = NSMutableAttributedString()
        if style.showTimestamps {
            line.append(NSAttributedString(
                string: style.indentNicks ? "\(tsString)\t" : "\(tsString) ",
                attributes: [
                    .font: gutterFont,
                    .foregroundColor: NSColor.tertiaryLabelColor,
                ]
            ))
        } else if style.indentNicks {
            line.append(NSAttributedString(string: "\t", attributes: [.font: gutterFont]))
        }

        let resolvedNickColor: NSColor = {
            if msg.isSelf {
                return NSColor.controlAccentColor
            }
            if style.coloredNicks {
                return NickColor.nsColor(for: msg.senderNick, isDark: isDark)
            }
            return IrcEventPalette.nsClassicNickColor(isDark: isDark, palette: palette)
        }()

        switch msg.kind {
        case .privmsg:
            if style.indentNicks {
                var remainingWidth = maxNickWidth
                if !msg.senderPrefixes.isEmpty {
                    let prefixAttr = NSAttributedString(
                        string: msg.senderPrefixes,
                        attributes: [
                            .font: gutterBoldFont,
                            .foregroundColor: NSColor.systemOrange,
                        ]
                    )
                    line.append(prefixAttr)
                    remainingWidth = max(24, remainingWidth - prefixAttr.size().width)
                }
                let nickFont = msg.isSelf ? gutterBoldFont : gutterFont
                let clippedNick = truncateText(msg.senderNick, font: nickFont, maxWidth: remainingWidth)
                line.append(NSAttributedString(
                    string: clippedNick,
                    attributes: [
                        .font: nickFont,
                        .foregroundColor: resolvedNickColor,
                    ]
                ))
            } else {
                line.append(NSAttributedString(
                    string: "<\(msg.senderPrefixes)\(msg.senderNick)>",
                    attributes: [
                        .font: gutterBoldFont,
                        .foregroundColor: resolvedNickColor,
                    ]
                ))
            }

        case .notice:
            let label = "-\(msg.senderNick)-"
            let clipped = style.indentNicks
                ? truncateText(label, font: gutterBoldFont, maxWidth: maxNickWidth)
                : label
            line.append(NSAttributedString(
                string: clipped,
                attributes: [
                    .font: gutterBoldFont,
                    .foregroundColor: NSColor.systemOrange,
                ]
            ))

        case .action, .join, .part, .quit, .nick, .topic, .mode, .system, .standardReply:
            line.append(NSAttributedString(
                string: "*",
                attributes: [
                    .font: gutterBoldFont,
                    .foregroundColor: eventNSColor(for: msg, isDark: isDark, palette: palette),
                ]
            ))
        }

        line.append(NSAttributedString(string: style.indentNicks ? "\t" : " ", attributes: [.font: bodyFont]))

        // Body content
        let bodyStartIndex = line.length
        switch msg.kind {
        case .privmsg, .notice:
            line.append(NSAttributedString(
                string: msg.content,
                attributes: [
                    .font: msg.redacted ? bodyItalicFont : bodyFont,
                    .foregroundColor: msg.redacted ? NSColor.secondaryLabelColor : NSColor.labelColor,
                ]
            ))
            if !msg.redacted {
                applyLinkAttributes(in: line, range: NSRange(location: bodyStartIndex, length: line.length - bodyStartIndex))
            }

        case .action:
            let nickAttr = NSAttributedString(
                string: "\(msg.senderNick) ",
                attributes: [
                    .font: bodyBoldFont,
                    .foregroundColor: style.coloredNicks
                        ? NickColor.nsColor(for: msg.senderNick, isDark: isDark)
                        : IrcEventPalette.nsClassicNickColor(isDark: isDark, palette: palette),
                ]
            )
            line.append(nickAttr)
            let textStart = line.length
            line.append(NSAttributedString(
                string: msg.content,
                attributes: [
                    .font: bodyFont,
                    .foregroundColor: NSColor.labelColor,
                ]
            ))
            applyLinkAttributes(in: line, range: NSRange(location: textStart, length: line.length - textStart))

        case .standardReply:
            let badgeColor: NSColor = switch msg.standardReplyLevel {
            case .fail: .systemRed
            case .warn: .systemOrange
            default: .systemBlue
            }
            let levelLabel = "[\((msg.standardReplyLevel?.rawValue ?? "note").uppercased())] "
            line.append(NSAttributedString(
                string: levelLabel,
                attributes: [
                    .font: gutterBoldFont,
                    .foregroundColor: badgeColor,
                ]
            ))
            let textStart = line.length
            line.append(NSAttributedString(
                string: msg.content,
                attributes: [
                    .font: bodyFont,
                    .foregroundColor: NSColor.labelColor,
                ]
            ))
            applyLinkAttributes(in: line, range: NSRange(location: textStart, length: line.length - textStart))

        case .join, .part, .quit, .nick, .topic, .mode, .system:
            line.append(NSAttributedString(
                string: msg.content,
                attributes: [
                    .font: bodyFont,
                    .foregroundColor: eventNSColor(for: msg, isDark: isDark, palette: palette),
                ]
            ))
            applyLinkAttributes(in: line, range: NSRange(location: bodyStartIndex, length: line.length - bodyStartIndex))
        }

        // Inline reactions summary via soft line break so it stays aligned under body text
        if !msg.reactions.isEmpty {
            let reactionSummary = msg.reactions
                .map { "\($0.emoji) \($0.nicks.count)" }
                .joined(separator: "   ")
            line.append(NSAttributedString(
                string: "\u{2028}\(reactionSummary)",
                attributes: [
                    .font: captionSemiboldFont,
                    .foregroundColor: NSColor.secondaryLabelColor,
                ]
            ))
        }

        line.addAttribute(.paragraphStyle, value: mainPara, range: NSRange(location: 0, length: line.length))
        result.append(line)

        let fullRange = NSRange(location: 0, length: result.length)
        result.addAttribute(.relaypointMessageId, value: msg.id, range: fullRange)
        if msg.isHighlight {
            result.addAttribute(.relaypointHighlight, value: true, range: fullRange)
        }
        return result
    }

    private static func eventNSColor(for msg: ChatMessage, isDark: Bool, palette: AquaColorPalette) -> NSColor {
        if msg.kind == .part && msg.content.contains("was kicked by") {
            return IrcEventPalette.nsKickColor(isDark: isDark, palette: palette)
        }
        switch msg.kind {
        case .join: return IrcEventPalette.nsJoinColor(isDark: isDark, palette: palette)
        case .part, .quit: return IrcEventPalette.nsPartQuitColor(isDark: isDark, palette: palette)
        case .nick: return IrcEventPalette.nsNickColor(isDark: isDark, palette: palette)
        case .mode, .topic: return IrcEventPalette.nsModeTopicColor(isDark: isDark, palette: palette)
        case .standardReply: return .systemBlue
        default: return .secondaryLabelColor
        }
    }

    private static func truncateText(_ text: String, font: NSFont, maxWidth: CGFloat) -> String {
        let attrs: [NSAttributedString.Key: Any] = [.font: font]
        if (text as NSString).size(withAttributes: attrs).width <= maxWidth {
            return text
        }
        var current = text
        while current.count > 1 {
            current.removeLast()
            let candidate = "\(current)…"
            if (candidate as NSString).size(withAttributes: attrs).width <= maxWidth {
                return candidate
            }
        }
        return "…"
    }

    private static func applyLinkAttributes(in attrString: NSMutableAttributedString, range: NSRange) {
        guard range.length > 4 else { return }
        let slice = (attrString.string as NSString).substring(with: range)
        guard slice.contains("://") || slice.contains("www.") || slice.contains("@") else { return }
        linkDetector?.enumerateMatches(in: attrString.string, options: [], range: range) { match, _, _ in
            guard let url = match?.url, let matchRange = match?.range else { return }
            attrString.addAttribute(.link, value: url, range: matchRange)
        }
    }
}
