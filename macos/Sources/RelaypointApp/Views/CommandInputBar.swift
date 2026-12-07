import RelaypointCore
import SwiftUI

struct CommandInputBar: View {
    @Bindable var store: RelaypointStore
    @LocalState private var inputText: String = ""
    @LocalState private var historyCursor: Int? = nil
    @LocalState private var showNickPopover: Bool = false
    @LocalState private var newNickDraft: String = ""
    @FocusState private var isFocused: Bool

    var body: some View {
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
                .padding(.horizontal, 12)
                .padding(.vertical, 5)
                .liquidGlassRounded(.regular, tint: .accentColor, cornerRadius: 10)
            }

            HStack(spacing: 8) {
                if let srv = store.selectedServer {
                    Button {
                        newNickDraft = srv.currentNick
                        showNickPopover = true
                    } label: {
                        HStack(spacing: 5) {
                            Circle()
                                .fill(srv.phase == .connected ? (srv.isAway ? Color.orange : Color.green) : Color.gray)
                                .frame(width: 7, height: 7)
                            Text(srv.currentNick)
                                .font(.system(.callout, design: .monospaced).weight(.semibold))
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 5)
                    }
                    .buttonStyle(.plain)
                    .liquidGlassCapsule(interactive: true)
                    .help("Click to change nickname (/nick)")
                    .popover(isPresented: $showNickPopover, arrowEdge: .top) {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("Change Nickname")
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
                        }
                        .padding(12)
                    }
                }

                TextField(
                    "Message \(store.selectedBuffer?.name ?? "*status") or /join /msg /nick /me /whois /raw…",
                    text: $inputText
                )
                .textFieldStyle(.plain)
                .font(.system(.body, design: store.preferences.fontStyle == .monospace ? .monospaced : .default))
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

                if inputText.isEmpty {
                    Text("Tab ⇥")
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundStyle(.tertiary)
                        .fixedSize(horizontal: true, vertical: false)
                }

                Button(action: submit) {
                    Image(systemName: "arrow.up")
                        .font(.system(size: 11, weight: .bold))
                        .frame(width: 22, height: 22)
                }
                .liquidGlassButton(prominent: true)
                .clipShape(Circle())
                .disabled(inputText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .fixedSize(horizontal: true, vertical: false)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .liquidGlassRounded(.regular, interactive: true, cornerRadius: 14)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(.bar)
        .onAppear {
            isFocused = true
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
        if let completed = NickCompleter.complete(input: inputText, members: members) {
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
