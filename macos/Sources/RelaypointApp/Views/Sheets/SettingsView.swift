import RelaypointCore
import SwiftUI

struct SettingsView: View {
    @Bindable var store: RelaypointStore
    @Environment(\.dismiss) private var dismiss
    @LocalState private var highlightKeywordsText: String = ""

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Label("Relaypoint Settings", systemImage: "slider.horizontal.3")
                    .font(.headline)
                Spacer()
            }
            .padding()

            Divider().opacity(0.45)

            Form {
                Section("Appearance & Typography") {
                    Picker("Color Scheme", selection: $store.preferences.theme) {
                        ForEach(ThemePreference.allCases) { theme in
                            Text(theme.label).tag(theme)
                        }
                    }
                    Picker("Transcript Font", selection: $store.preferences.fontStyle) {
                        ForEach(TranscriptFontStyle.allCases) { style in
                            Text(style.label).tag(style)
                        }
                    }
                    Toggle("Compact IRC-friendly Spacing", isOn: $store.preferences.compactTypography)
                    Picker("Timestamp Format", selection: $store.preferences.timestampStyle) {
                        ForEach(TimestampFormatStyle.allCases) { style in
                            Text(style.label).tag(style)
                        }
                    }
                }

                Section("Timeline & Notifications") {
                    Toggle("Show JOIN / PART / QUIT events", isOn: $store.preferences.showJoinPartQuit)
                    Toggle("Native Desktop Notifications (mentions & DMs)", isOn: $store.preferences.enableNotifications)
                    TextField("Highlight Keywords (comma separated)", text: $highlightKeywordsText)
                        .onChange(of: highlightKeywordsText) { _, newValue in
                            let parsed = newValue
                                .split(separator: ",")
                                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                                .filter { !$0.isEmpty }
                            if parsed != store.preferences.highlightKeywords {
                                store.preferences.highlightKeywords = parsed
                            }
                        }
                }
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)

            Divider().opacity(0.45)

            HStack {
                Spacer()
                Button("Done") {
                    store.savePreferences()
                    dismiss()
                }
                .liquidGlassButton(prominent: true)
            }
            .padding()
        }
        .frame(width: 480, height: 460)
        .onAppear {
            highlightKeywordsText = store.preferences.highlightKeywords.joined(separator: ", ")
        }
        .onChange(of: store.preferences) { _, _ in
            store.savePreferences()
        }
    }
}
