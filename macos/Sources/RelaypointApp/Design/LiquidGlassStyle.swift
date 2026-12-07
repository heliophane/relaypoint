import AppKit
import Foundation
import RelaypointCore
import SwiftUI

public enum LiquidGlassVariant: Sendable {
    case regular
    case clear
}

/// Groups sibling Liquid Glass surfaces inside a unified `GlassEffectContainer` on macOS 26+.
struct LiquidGlassCluster<Content: View>: View {
    let spacing: CGFloat?
    @ViewBuilder let content: Content

    init(spacing: CGFloat? = nil, @ViewBuilder content: () -> Content) {
        self.spacing = spacing
        self.content = content()
    }

    var body: some View {
        if #available(macOS 26.0, *) {
            GlassEffectContainer(spacing: spacing) {
                content
            }
        } else {
            content
        }
    }
}

extension View {
    @ViewBuilder
    func liquidGlassSurface<S: Shape>(
        _ variant: LiquidGlassVariant = .regular,
        tint: Color? = nil,
        interactive: Bool = false,
        in shape: S
    ) -> some View {
        if #available(macOS 26.0, *) {
            let base: Glass = (variant == .clear) ? .clear : .regular
            let tinted: Glass = tint.map { base.tint($0) } ?? base
            let resolved: Glass = interactive ? tinted.interactive(true) : tinted
            self.glassEffect(resolved, in: shape)
        } else {
            self
                .background {
                    shape
                        .fill(.ultraThinMaterial)
                        .overlay {
                            if let tint {
                                shape.fill(tint.opacity(0.14))
                            }
                        }
                }
                .overlay {
                    shape.stroke(Color.white.opacity(0.18), lineWidth: 0.75)
                }
        }
    }

    @ViewBuilder
    func liquidGlassRounded(
        _ variant: LiquidGlassVariant = .regular,
        tint: Color? = nil,
        interactive: Bool = false,
        cornerRadius: CGFloat = 14
    ) -> some View {
        self.liquidGlassSurface(
            variant,
            tint: tint,
            interactive: interactive,
            in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        )
    }

    @ViewBuilder
    func liquidGlassCapsule(tint: Color? = nil, interactive: Bool = false) -> some View {
        self.liquidGlassSurface(.regular, tint: tint, interactive: interactive, in: Capsule())
    }

    @ViewBuilder
    func liquidGlassButton(prominent: Bool = false) -> some View {
        if #available(macOS 26.0, *) {
            if prominent {
                self.buttonStyle(.glassProminent)
            } else {
                self.buttonStyle(.glass)
            }
        } else {
            if prominent {
                self.buttonStyle(.borderedProminent)
            } else {
                self.buttonStyle(.bordered)
            }
        }
    }

    @ViewBuilder
    func liquidSoftScrollEdges(_ edges: Edge.Set = [.top, .bottom]) -> some View {
        if #available(macOS 26.0, *) {
            self.scrollEdgeEffectStyle(.soft, for: edges)
        } else {
            self
        }
    }

    @ViewBuilder
    func liquidGlassID<ID: Hashable & Sendable>(_ id: ID?, in namespace: Namespace.ID) -> some View {
        if #available(macOS 26.0, *) {
            self.glassEffectID(id, in: namespace)
        } else {
            self
        }
    }
}

/// High-contrast semantic colors inspired by HexChat and XChat Aqua.
enum IrcEventPalette {
    static func joinColor(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.90, green: 0.56, blue: 0.36)
            : Color(red: 0.68, green: 0.28, blue: 0.08)
    }

    static func partQuitColor(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.78, green: 0.72, blue: 0.36)
            : Color(red: 0.54, green: 0.44, blue: 0.04)
    }

    static func nickColor(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.48, green: 0.74, blue: 0.96)
            : Color(red: 0.14, green: 0.38, blue: 0.70)
    }

    static func modeTopicColor(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.42, green: 0.84, blue: 0.60)
            : Color(red: 0.08, green: 0.50, blue: 0.28)
    }

    static func highlightBackground(_ scheme: ColorScheme) -> Color {
        Color.orange.opacity(scheme == .dark ? 0.18 : 0.14)
    }

    static func dividerColor(_ scheme: ColorScheme) -> Color {
        Color.primary.opacity(scheme == .dark ? 0.12 : 0.10)
    }

    static func nsJoinColor(isDark: Bool) -> NSColor {
        isDark
            ? NSColor(srgbRed: 0.90, green: 0.56, blue: 0.36, alpha: 1.0)
            : NSColor(srgbRed: 0.68, green: 0.28, blue: 0.08, alpha: 1.0)
    }

    static func nsPartQuitColor(isDark: Bool) -> NSColor {
        isDark
            ? NSColor(srgbRed: 0.78, green: 0.72, blue: 0.36, alpha: 1.0)
            : NSColor(srgbRed: 0.54, green: 0.44, blue: 0.04, alpha: 1.0)
    }

    static func nsNickColor(isDark: Bool) -> NSColor {
        isDark
            ? NSColor(srgbRed: 0.48, green: 0.74, blue: 0.96, alpha: 1.0)
            : NSColor(srgbRed: 0.14, green: 0.38, blue: 0.70, alpha: 1.0)
    }

    static func nsModeTopicColor(isDark: Bool) -> NSColor {
        isDark
            ? NSColor(srgbRed: 0.42, green: 0.84, blue: 0.60, alpha: 1.0)
            : NSColor(srgbRed: 0.08, green: 0.50, blue: 0.28, alpha: 1.0)
    }

    static func nsHighlightBackground(isDark: Bool) -> NSColor {
        NSColor.systemOrange.withAlphaComponent(isDark ? 0.18 : 0.14)
    }

    static func nsDividerColor(isDark: Bool) -> NSColor {
        NSColor.labelColor.withAlphaComponent(isDark ? 0.12 : 0.10)
    }
}

/// Reusable cached DateFormatters to avoid per-row allocations during message/raw bursts.
@MainActor
enum TimestampFormatterCache {
    private static let short24h: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm"
        return f
    }()

    private static let seconds24h: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss"
        return f
    }()

    private static let short12h: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "h:mm a"
        return f
    }()

    private static let rawMillis: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss.SSS"
        return f
    }()

    private static let shortDateTime: DateFormatter = {
        let f = DateFormatter()
        f.dateStyle = .short
        f.timeStyle = .medium
        return f
    }()

    static func formatChat(_ ms: Int64, style: TimestampFormatStyle) -> String {
        let date = Date(timeIntervalSince1970: Double(ms) / 1000.0)
        switch style {
        case .short24h: return short24h.string(from: date)
        case .seconds24h: return seconds24h.string(from: date)
        case .short12h: return short12h.string(from: date)
        }
    }

    static func formatRawMillis(_ ms: Int64) -> String {
        rawMillis.string(from: Date(timeIntervalSince1970: Double(ms) / 1000.0))
    }

    static func formatDateTime(_ ms: Int64) -> String {
        shortDateTime.string(from: Date(timeIntervalSince1970: Double(ms) / 1000.0))
    }
}

/// Syntax highlighter for raw IRC / IRCv3 wire lines (`@tags`, `:prefix`, `COMMAND`, params).
enum RawIrcHighlighter {
    static func highlight(_ rawLine: String, command: String, colorScheme: ColorScheme) -> AttributedString {
        var result = AttributedString()
        var rest = Substring(rawLine)

        let tagColor: Color = colorScheme == .dark
            ? Color(red: 0.42, green: 0.85, blue: 0.92)
            : Color(red: 0.05, green: 0.48, blue: 0.58)
        let prefixColor: Color = colorScheme == .dark
            ? Color(red: 0.98, green: 0.72, blue: 0.42)
            : Color(red: 0.72, green: 0.40, blue: 0.05)
        let cmdColor: Color = {
            switch command.uppercased() {
            case "CAP", "AUTHENTICATE":
                return colorScheme == .dark ? Color(red: 0.80, green: 0.60, blue: 1.0) : .purple
            case "PRIVMSG", "NOTICE", "TAGMSG":
                return colorScheme == .dark ? Color(red: 0.46, green: 0.90, blue: 0.64) : Color(red: 0.08, green: 0.55, blue: 0.28)
            case "BATCH", "REDACT", "FAIL", "WARN", "NOTE":
                return colorScheme == .dark ? Color(red: 0.56, green: 0.72, blue: 1.0) : .blue
            default:
                return colorScheme == .dark ? Color(red: 0.78, green: 0.82, blue: 0.92) : .indigo
            }
        }()

        if rest.first == "@", let spaceIdx = rest.firstIndex(of: " ") {
            var seg = AttributedString(String(rest[..<spaceIdx]) + " ")
            seg.foregroundColor = tagColor
            result.append(seg)
            rest = rest[rest.index(after: spaceIdx)...].drop(while: { $0 == " " })
        }

        if rest.first == ":", let spaceIdx = rest.firstIndex(of: " ") {
            var seg = AttributedString(String(rest[..<spaceIdx]) + " ")
            seg.foregroundColor = prefixColor
            result.append(seg)
            rest = rest[rest.index(after: spaceIdx)...].drop(while: { $0 == " " })
        }

        if let spaceIdx = rest.firstIndex(of: " ") {
            var cmdSeg = AttributedString(String(rest[..<spaceIdx]))
            cmdSeg.foregroundColor = cmdColor
            cmdSeg.font = .system(size: 11, weight: .bold, design: .monospaced)
            result.append(cmdSeg)

            var tailSeg = AttributedString(String(rest[spaceIdx...]))
            tailSeg.foregroundColor = .primary
            result.append(tailSeg)
        } else if !rest.isEmpty {
            var cmdSeg = AttributedString(String(rest))
            cmdSeg.foregroundColor = cmdColor
            cmdSeg.font = .system(size: 11, weight: .bold, design: .monospaced)
            result.append(cmdSeg)
        }

        return result
    }
}
