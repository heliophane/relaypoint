#if canImport(AppKit)
import AppKit
#endif
import Foundation
import SwiftUI

/// Deterministic high-contrast HSL palette for IRC nicknames.
public enum NickColor {
    private static func hsbComponents(
        for nick: String,
        isDark: Bool
    ) -> (hue: Double, saturation: Double, brightness: Double) {
        var hash: UInt64 = 5381
        for byte in nick.lowercased().utf8 {
            hash = ((hash &<< 5) &+ hash) &+ UInt64(byte)
        }
        return (Double(hash % 360) / 360.0, 0.68, isDark ? 0.86 : 0.44)
    }

    public static func color(for nick: String, colorScheme: ColorScheme) -> Color {
        let c = hsbComponents(for: nick, isDark: colorScheme == .dark)
        return Color(hue: c.hue, saturation: c.saturation, brightness: c.brightness)
    }

    #if canImport(AppKit)
    public static func nsColor(for nick: String, isDark: Bool) -> NSColor {
        let c = hsbComponents(for: nick, isDark: isDark)
        return NSColor(hue: c.hue, saturation: c.saturation, brightness: c.brightness, alpha: 1.0)
    }
    #endif
}

/// Tab-completion engine for channel nicks and IRC slash commands.
public enum NickCompleter {
    public static let slashCommands: [String] = [
        "/join", "/part", "/msg", "/nick", "/away", "/topic",
        "/me", "/quit", "/whois", "/reply", "/react", "/redact",
        "/notice", "/mode", "/kick", "/invite", "/raw", "/clear", "/help",
    ]

    public static func complete(
        input: String,
        members: [MemberInfo],
        startOfLineSuffix: String = ": "
    ) -> String? {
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
        let suffix = isStartOfMessage ? startOfLineSuffix : " "
        let leading = parts.dropLast().joined(separator: " ")
        return leading.isEmpty ? "\(match)\(suffix)" : "\(leading) \(match)\(suffix)"
    }
}
