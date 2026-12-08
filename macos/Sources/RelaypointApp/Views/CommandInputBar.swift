import RelaypointCore
import SwiftUI

struct CommandInputBar: View {
    @Bindable var store: RelaypointStore
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @LocalState private var inputText: String = ""
    @LocalState private var historyCursor: Int? = nil
    @LocalState private var showNickPopover: Bool = false
    @LocalState private var newNickDraft: String = ""
    @LocalState private var awayMessageDraft: String = ""
    @LocalState private var isHoveringNickButton: Bool = false
    @FocusState private var isFocused: Bool

    var body: some View {
        let cornerRadius: CGFloat = store.replyTargetMessage == nil ? 18 : 16
        let hasInputText = !inputText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty

        VStack(spacing: 6) {
            if let reply = store.replyTargetMessage {
                HStack(spacing: 8) {
                    Image(systemName: "arrowshape.turn.up.left.fill")
                        .font(.caption2)
                        .foregroundStyle(Color.accentColor)
                    Text("Replying to \(reply.senderNick):")
                        .font(.caption.weight(.semibold))
                    Text(reply.content)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    Spacer()
                    Button {
                        store.replyTargetMessage = nil
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundStyle(.secondary)
                    }
                    .buttonStyle(.plain)
                    .help("Cancel Reply (Esc)")
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(Color.accentColor.opacity(0.12), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay {
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(Color.accentColor.opacity(0.28), lineWidth: 0.75)
                }
            }

            HStack(spacing: 8) {
                if store.preferences.showInputNickButton, let srv = store.selectedServer {
                    Button {
                        newNickDraft = srv.currentNick
                        awayMessageDraft = ""
                        showNickPopover = true
                    } label: {
                        HStack(spacing: 5) {
                            Circle()
                                .fill(srv.phase == .connected ? (srv.isAway ? Color.orange : Color.green) : Color.gray)
                                .frame(width: 6.5, height: 6.5)
                            Text(srv.currentNick)
                                .font(.system(size: 12, weight: .semibold, design: store.preferences.fontStyle == .system ? .default : .monospaced))
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4.5)
                        .background(
                            Capsule()
                                .fill(
                                    Color.primary.opacity(
                                        isHoveringNickButton
                                            ? (colorScheme == .dark ? 0.15 : 0.10)
                                            : (colorScheme == .dark ? 0.10 : 0.065)
                                    )
                                )
                        )
                        .overlay {
                            Capsule()
                                .stroke(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10), lineWidth: 0.75)
                        }
                    }
                    .buttonStyle(.plain)
                    .onHover { inside in
                        isHoveringNickButton = inside
                    }
                    .help("Click to change nickname or Away status")
                    .popover(isPresented: $showNickPopover, arrowEdge: .top) {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("Nickname & Status")
                                .font(.caption.bold())
                            HStack(spacing: 6) {
                                TextField("Nickname", text: $newNickDraft)
                                    .textFieldStyle(.roundedBorder)
                                    .frame(width: 150)
                                    .onSubmit(applyNickChange)
                                Button("Apply", action: applyNickChange)
                                    .liquidGlassButton(prominent: true)
                                    .controlSize(.small)
                            }
                            Divider()
                            HStack(spacing: 6) {
                                TextField(srv.isAway ? "Currently Away" : "Away reason…", text: $awayMessageDraft)
                                    .textFieldStyle(.roundedBorder)
                                    .frame(width: 150)
                                    .onSubmit {
                                        store.setAway(awayMessageDraft.isEmpty ? "Away" : awayMessageDraft)
                                        showNickPopover = false
                                    }
                                Button(srv.isAway ? "Set Back" : "Set Away") {
                                    store.setAway(srv.isAway ? nil : (awayMessageDraft.isEmpty ? "Away" : awayMessageDraft))
                                    showNickPopover = false
                                }
                                .controlSize(.small)
                            }
                        }
                        .padding(12)
                    }
                }

                HStack(spacing: 6) {
                    TextField(
                        "Message \(store.selectedBuffer?.name ?? "*status") or /join /msg /nick /me /whois /raw…",
                        text: $inputText
                    )
                    .textFieldStyle(.plain)
                    .font(inputFont)
                    .focused($isFocused)
                    .onSubmit {
                        submit()
                    }
                    .onKeyPress(.tab) {
                        handleTabCompletion()
                        return .handled
                    }
                    .onKeyPress(.upArrow) {
                        navigateHistory(direction: -1)
                        return .handled
                    }
                    .onKeyPress(.downArrow) {
                        navigateHistory(direction: 1)
                        return .handled
                    }
                    .onKeyPress(.escape) {
                        if store.replyTargetMessage != nil {
                            store.replyTargetMessage = nil
                            return .handled
                        }
                        return .ignored
                    }

                    if hasInputText {
                        Button(action: submit) {
                            Image(systemName: "arrow.up.circle.fill")
                                .font(.system(size: 16))
                                .foregroundStyle(Color.accentColor)
                        }
                        .buttonStyle(.plain)
                        .help("Send Message (Return)")
                        .transition(.scale.combined(with: .opacity))
                    }
                }
                .padding(.vertical, 5)
                .animation(.snappy(duration: 0.15), value: hasInputText)

                if store.preferences.showInputHistoryMenu {
                    Menu {
                        if !store.commandHistory.isEmpty {
                            Section("Recent Input") {
                                ForEach(Array(store.commandHistory.suffix(12).reversed()), id: \.self) { item in
                                    Button(item) {
                                        inputText = item
                                        isFocused = true
                                    }
                                }
                            }
                            Divider()
                        }
                        Section("Quick Commands") {
                            Button("/join #channel") { inputText = "/join #"; isFocused = true }
                            Button("/me action") { inputText = "/me "; isFocused = true }
                            Button("/nick newnick") { inputText = "/nick "; isFocused = true }
                            Button("/away reason") { inputText = "/away "; isFocused = true }
                            Button("/topic new topic") { inputText = "/topic "; isFocused = true }
                            Button("/whois nick") { inputText = "/whois "; isFocused = true }
                            Button("/clear") { store.clearCurrentBuffer() }
                        }
                    } label: {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 9.5, weight: .bold))
                            .frame(width: 24, height: 24)
                    }
                    .menuStyle(.borderlessButton)
                    .menuIndicator(.hidden)
                    .background(
                        Circle()
                            .fill(Color.primary.opacity(colorScheme == .dark ? 0.10 : 0.065))
                    )
                    .overlay {
                        Circle()
                            .stroke(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10), lineWidth: 0.75)
                    }
                    .fixedSize()
                    .help("Command History & Quick IRC Commands")
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .liquidGlassBar(
            cornerRadius: cornerRadius,
            glassStyle: store.preferences.glassStyle,
            reduceTransparency: reduceTransparency
        )
        .overlay {
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .stroke(isFocused ? Color.accentColor.opacity(0.45) : Color.clear, lineWidth: 1)
        }
        .onAppear {
            isFocused = true
        }
    }

    private var inputFont: Font {
        let size = CGFloat(min(max(store.preferences.fontSize, 10), 20))
        guard store.preferences.inputUsesTranscriptFont else {
            return .system(size: 13)
        }
        switch store.preferences.fontStyle {
        case .monospace:
            return .custom("Menlo", size: size)
        case .sfMono:
            return .system(size: size, design: .monospaced)
        case .system:
            return .system(size: size + 0.5)
        }
    }

    private func applyNickChange() {
        let trimmed = newNickDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty {
            store.sendUserInput("/nick \(trimmed)")
        }
        showNickPopover = false
    }

    private func submit() {
        let trimmed = inputText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        store.sendUserInput(trimmed)
        inputText = ""
        historyCursor = nil
    }

    private func handleTabCompletion() {
        let members = store.selectedBuffer?.members ?? []
        if let completed = NickCompleter.complete(
            input: inputText,
            members: members,
            startOfLineSuffix: store.preferences.nickCompletionSuffix
        ) {
            inputText = completed
        }
    }

    private func navigateHistory(direction: Int) {
        let history = store.commandHistory
        guard !history.isEmpty else { return }
        if direction < 0 {
            let nextIdx = historyCursor.map { max(0, $0 - 1) } ?? (history.count - 1)
            historyCursor = nextIdx
            inputText = history[nextIdx]
        } else {
            guard let cur = historyCursor else { return }
            let nextIdx = cur + 1
            if nextIdx >= history.count {
                historyCursor = nil
                inputText = ""
            } else {
                historyCursor = nextIdx
                inputText = history[nextIdx]
            }
        }
    }
}
