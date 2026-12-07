import Foundation
import SwiftUI

/// Deterministic high-contrast HSL palette for IRC nicknames.
public enum NickColor {
    public static func color(for nick: String, colorScheme: ColorScheme) -> Color {
        var hash: UInt64 = 5381
        for byte in nick.lowercased().utf8 {
            hash = ((hash &<< 5) &+ hash) &+ UInt64(byte)
        }
        let hue = Double(hash % 360) / 360.0
        let saturation = 0.68
        let brightness = colorScheme == .dark ? 0.86 : 0.44
        return Color(hue: hue, saturation: saturation, brightness: brightness)
    }
}

/// Tab-completion engine for channel nicks and IRC slash commands.
public enum NickCompleter {
    public static let slashCommands: [String] = [
        "/join", "/part", "/msg", "/nick", "/away", "/topic",
        "/me", "/quit", "/whois", "/reply", "/react", "/redact",
        "/notice", "/mode", "/kick", "/invite", "/raw", "/clear", "/help",
    ]

    public static func complete(input: String, members: [MemberInfo]) -> String? {
        guard !input.isEmpty else { return nil }

        // Slash command completion when typing `/...` without spaces yet
        if input.hasPrefix("/"), !input.contains(" ") {
            let lower = input.lowercased()
            if let match = slashCommands.first(where: { $0.hasPrefix(lower) && $0 != lower }) {
                return "\(match) "
            }
            return nil
        }

        // Complete trailing nick token
        let parts = input.split(separator: " ", omittingEmptySubsequences: false)
        guard let last = parts.last, !last.isEmpty else { return nil }
        let prefix = String(last).lowercased()

        let candidates = members
            .map(\.nick)
            .filter { $0.lowercased().hasPrefix(prefix) }
            .sorted { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending }

        guard let match = candidates.first else { return nil }
        let isStartOfMessage = parts.count == 1
        let suffix = isStartOfMessage ? ": " : " "
        let leading = parts.dropLast().joined(separator: " ")
        return leading.isEmpty ? "\(match)\(suffix)" : "\(leading) \(match)\(suffix)"
    }
}
