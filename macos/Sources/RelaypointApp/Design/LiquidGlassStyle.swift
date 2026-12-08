import AppKit
import Foundation
import RelaypointCore
import SwiftUI

public enum LiquidGlassVariant: Sendable {
    case regular
    case clear
}

enum GlassSurfacePalette {
    static func glassVariant(for glassStyle: WindowGlassStyle) -> LiquidGlassVariant {
        glassStyle == .translucent ? .clear : .regular
    }

    static func transcriptCanvasScrim(
        colorScheme: ColorScheme,
        glassStyle: WindowGlassStyle,
        reduceTransparency: Bool
    ) -> Color {
        if reduceTransparency || glassStyle == .solid {
            return Color(nsColor: .textBackgroundColor).opacity(0.96)
        }
        switch glassStyle {
        case .liquidGlass:
            return Color(nsColor: .textBackgroundColor).opacity(colorScheme == .dark ? 0.36 : 0.46)
        case .translucent:
            return Color(nsColor: .textBackgroundColor).opacity(colorScheme == .dark ? 0.18 : 0.24)
        case .solid:
            return Color(nsColor: .textBackgroundColor).opacity(0.96)
        }
    }

    static func panelSubtleDivider(_ colorScheme: ColorScheme) -> Color {
        Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.09)
    }

    static func insetCardFill(
        colorScheme: ColorScheme,
        glassStyle: WindowGlassStyle,
        reduceTransparency: Bool
    ) -> Color {
        if reduceTransparency || glassStyle == .solid {
            return Color(nsColor: .textBackgroundColor).opacity(0.94)
        }
        switch glassStyle {
        case .liquidGlass:
            return Color(nsColor: .textBackgroundColor).opacity(colorScheme == .dark ? 0.36 : 0.56)
        case .translucent:
            return Color(nsColor: .textBackgroundColor).opacity(colorScheme == .dark ? 0.24 : 0.38)
        case .solid:
            return Color(nsColor: .textBackgroundColor).opacity(0.94)
        }
    }
}

private struct VisualEffectBackdrop: NSViewRepresentable {
    let material: NSVisualEffectView.Material

    func makeNSView(context: Context) -> NSVisualEffectView {
        let view = NSVisualEffectView()
        view.blendingMode = .behindWindow
        view.state = .followsWindowActiveState
        view.material = material
        return view
    }

    func updateNSView(_ view: NSVisualEffectView, context: Context) {
        if view.material != material {
            view.material = material
        }
    }
}

private struct WindowGlassConfigurator: NSViewRepresentable {
    func makeNSView(context: Context) -> WindowConfiguratorView {
        WindowConfiguratorView(frame: .zero)
    }

    func updateNSView(_ nsView: WindowConfiguratorView, context: Context) {
        nsView.applyWindowConfiguration()
    }
}

private final class WindowConfiguratorView: NSView {
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        applyWindowConfiguration()
    }

    func applyWindowConfiguration() {
        guard let window else { return }
        if !window.titlebarAppearsTransparent {
            window.titlebarAppearsTransparent = true
        }
        if window.titlebarSeparatorStyle != .none {
            window.titlebarSeparatorStyle = .none
        }
    }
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
            self
                .clipShape(shape)
                .glassEffect(resolved, in: shape)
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
                .clipShape(shape)
                .overlay {
                    shape.stroke(
                        LinearGradient(
                            colors: [Color.white.opacity(0.24), Color.white.opacity(0.06)],
                            startPoint: .top,
                            endPoint: .bottom
                        ),
                        lineWidth: 0.75
                    )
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
    func liquidWindowBackground(_ style: WindowGlassStyle, reduceTransparency: Bool) -> some View {
        let configured = self.background(WindowGlassConfigurator())
        if #available(macOS 15.0, *) {
            if reduceTransparency || style == .solid {
                configured
                    .containerBackground(Color(nsColor: .windowBackgroundColor), for: .window)
                    .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
            } else if style == .translucent {
                configured
                    .containerBackground(.ultraThinMaterial, for: .window)
                    .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
            } else {
                configured
                    .containerBackground(.thinMaterial, for: .window)
                    .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
            }
        } else {
            if reduceTransparency || style == .solid {
                configured
                    .background { Color(nsColor: .windowBackgroundColor).ignoresSafeArea() }
                    .toolbarBackground(.hidden, for: .windowToolbar)
            } else {
                configured
                    .background {
                        VisualEffectBackdrop(material: style == .translucent ? .hudWindow : .underWindowBackground)
                            .ignoresSafeArea()
                    }
                    .toolbarBackground(.hidden, for: .windowToolbar)
            }
        }
    }

    @ViewBuilder
    func liquidGlassPanel(
        cornerRadius: CGFloat = 16,
        glassStyle: WindowGlassStyle,
        reduceTransparency: Bool
    ) -> some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        if reduceTransparency || glassStyle == .solid {
            self
                .background(Color(nsColor: .controlBackgroundColor), in: shape)
                .clipShape(shape)
                .overlay {
                    shape.stroke(Color(nsColor: .separatorColor), lineWidth: 0.75)
                }
        } else if #available(macOS 26.0, *) {
            let glass: Glass = (glassStyle == .translucent) ? .clear : .regular
            self
                .clipShape(shape)
                .glassEffect(glass, in: shape)
        } else {
            self
                .background(.ultraThinMaterial, in: shape)
                .clipShape(shape)
                .overlay {
                    shape.stroke(
                        LinearGradient(
                            colors: [Color.white.opacity(0.26), Color.white.opacity(0.06)],
                            startPoint: .top,
                            endPoint: .bottom
                        ),
                        lineWidth: 0.75
                    )
                }
                .shadow(color: Color.black.opacity(0.12), radius: 10, y: 2)
        }
    }

    @ViewBuilder
    func liquidGlassBar(
        cornerRadius: CGFloat = 14,
        glassStyle: WindowGlassStyle,
        reduceTransparency: Bool,
        tint: Color? = nil,
        interactive: Bool = false
    ) -> some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        if reduceTransparency || glassStyle == .solid {
            self
                .background {
                    shape
                        .fill(Color(nsColor: .controlBackgroundColor))
                        .overlay {
                            if let tint {
                                shape.fill(tint.opacity(0.12))
                            }
                        }
                }
                .clipShape(shape)
                .overlay {
                    shape.stroke(Color(nsColor: .separatorColor), lineWidth: 0.75)
                }
        } else {
            self.liquidGlassRounded(
                GlassSurfacePalette.glassVariant(for: glassStyle),
                tint: tint,
                interactive: interactive,
                cornerRadius: cornerRadius
            )
        }
    }

    @ViewBuilder
    func liquidGlassCapsuleAware(
        glassStyle: WindowGlassStyle,
        reduceTransparency: Bool,
        tint: Color? = nil,
        interactive: Bool = false
    ) -> some View {
        if reduceTransparency || glassStyle == .solid {
            self
                .background {
                    Capsule()
                        .fill(Color(nsColor: .controlBackgroundColor))
                        .overlay {
                            if let tint {
                                Capsule().fill(tint.opacity(0.14))
                            }
                        }
                }
                .clipShape(Capsule())
                .overlay {
                    Capsule().stroke(Color(nsColor: .separatorColor), lineWidth: 0.75)
                }
        } else {
            self.liquidGlassSurface(
                GlassSurfacePalette.glassVariant(for: glassStyle),
                tint: tint,
                interactive: interactive,
                in: Capsule()
            )
        }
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

    @ViewBuilder
    func onMiddleClick(enabled: Bool = true, perform action: @escaping @MainActor () -> Void) -> some View {
        if enabled {
            self.overlay {
                MiddleClickOverlay(action: action)
            }
        } else {
            self
        }
    }
}

private struct MiddleClickOverlay: NSViewRepresentable {
    let action: @MainActor () -> Void

    func makeNSView(context: Context) -> MiddleClickMonitorView {
        MiddleClickMonitorView(action: action)
    }

    func updateNSView(_ nsView: MiddleClickMonitorView, context: Context) {
        nsView.action = action
        nsView.syncMonitor()
    }

    static func dismantleNSView(_ nsView: MiddleClickMonitorView, coordinator: ()) {
        nsView.removeMonitor()
    }
}

private final class MiddleClickMonitorView: NSView {
    var action: @MainActor () -> Void
    private var pressedInside = false
    nonisolated(unsafe) private var monitor: Any?

    init(action: @escaping @MainActor () -> Void) {
        self.action = action
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        nil
    }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil {
            removeMonitor()
        }
        super.viewWillMove(toWindow: newWindow)
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        syncMonitor()
    }

    func syncMonitor() {
        if window != nil {
            installMonitor()
        } else {
            removeMonitor()
        }
    }

    private func installMonitor() {
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.otherMouseDown, .otherMouseUp]) { [weak self] event in
            guard let self, event.buttonNumber == 2 else { return event }
            let isDown: Bool
            switch event.type {
            case .otherMouseDown:
                isDown = true
            case .otherMouseUp:
                isDown = false
            default:
                return event
            }
            let locationInWindow = event.locationInWindow
            let windowNumber = event.windowNumber
            let consume = MainActor.assumeIsolated {
                self.handleMiddleMouse(
                    isDown: isDown,
                    locationInWindow: locationInWindow,
                    windowNumber: windowNumber
                )
            }
            return consume ? nil : event
        }
    }

    nonisolated func removeMonitor() {
        if let monitor {
            NSEvent.removeMonitor(monitor)
            self.monitor = nil
        }
    }

    deinit {
        removeMonitor()
    }

    private func handleMiddleMouse(
        isDown: Bool,
        locationInWindow: NSPoint,
        windowNumber: Int
    ) -> Bool {
        guard let win = self.window,
              win.windowNumber == windowNumber,
              !self.isHiddenOrHasHiddenAncestor
        else {
            return false
        }

        let localPoint = self.convert(locationInWindow, from: nil)
        let inside = self.visibleRect.contains(localPoint)

        if isDown {
            guard inside else { return false }
            pressedInside = true
            return true
        } else {
            guard pressedInside else { return false }
            pressedInside = false
            guard inside else { return false }
            let callback = action
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    callback()
                }
            }
            return true
        }
    }
}

/// High-contrast semantic colors inspired by XChat Aqua, Modern Azure, and HexChat.
enum IrcEventPalette {
    static func joinColor(_ scheme: ColorScheme, palette: AquaColorPalette = .xchatAqua) -> Color {
        Color(nsColor: nsJoinColor(isDark: scheme == .dark, palette: palette))
    }

    static func partQuitColor(_ scheme: ColorScheme, palette: AquaColorPalette = .xchatAqua) -> Color {
        Color(nsColor: nsPartQuitColor(isDark: scheme == .dark, palette: palette))
    }

    static func kickColor(_ scheme: ColorScheme, palette: AquaColorPalette = .xchatAqua) -> Color {
        Color(nsColor: nsKickColor(isDark: scheme == .dark, palette: palette))
    }

    static func nickColor(_ scheme: ColorScheme, palette: AquaColorPalette = .xchatAqua) -> Color {
        Color(nsColor: nsNickColor(isDark: scheme == .dark, palette: palette))
    }

    static func modeTopicColor(_ scheme: ColorScheme, palette: AquaColorPalette = .xchatAqua) -> Color {
        Color(nsColor: nsModeTopicColor(isDark: scheme == .dark, palette: palette))
    }

    static func classicNickColor(_ scheme: ColorScheme, palette: AquaColorPalette = .xchatAqua) -> Color {
        Color(nsColor: nsClassicNickColor(isDark: scheme == .dark, palette: palette))
    }

    static func highlightBackground(_ scheme: ColorScheme, palette: AquaColorPalette = .xchatAqua) -> Color {
        Color(nsColor: nsHighlightBackground(isDark: scheme == .dark, palette: palette))
    }

    static func dividerColor(_ scheme: ColorScheme) -> Color {
        Color(nsColor: nsDividerColor(isDark: scheme == .dark))
    }

    static func nsJoinColor(isDark: Bool, palette: AquaColorPalette = .xchatAqua) -> NSColor {
        switch palette {
        case .xchatAqua:
            return isDark
                ? NSColor(srgbRed: 0.37, green: 0.85, blue: 0.51, alpha: 1.0)
                : NSColor(srgbRed: 0.11, green: 0.49, blue: 0.21, alpha: 1.0)
        case .modernAzure:
            return isDark
                ? NSColor(srgbRed: 0.34, green: 0.84, blue: 0.78, alpha: 1.0)
                : NSColor(srgbRed: 0.06, green: 0.48, blue: 0.46, alpha: 1.0)
        case .hexchatWarm:
            return isDark
                ? NSColor(srgbRed: 0.90, green: 0.56, blue: 0.36, alpha: 1.0)
                : NSColor(srgbRed: 0.68, green: 0.28, blue: 0.08, alpha: 1.0)
        }
    }

    static func nsPartQuitColor(isDark: Bool, palette: AquaColorPalette = .xchatAqua) -> NSColor {
        switch palette {
        case .xchatAqua:
            return isDark
                ? NSColor(srgbRed: 0.85, green: 0.70, blue: 0.36, alpha: 1.0)
                : NSColor(srgbRed: 0.49, green: 0.35, blue: 0.08, alpha: 1.0)
        case .modernAzure:
            return isDark
                ? NSColor(srgbRed: 0.64, green: 0.72, blue: 0.82, alpha: 1.0)
                : NSColor(srgbRed: 0.34, green: 0.42, blue: 0.52, alpha: 1.0)
        case .hexchatWarm:
            return isDark
                ? NSColor(srgbRed: 0.78, green: 0.72, blue: 0.36, alpha: 1.0)
                : NSColor(srgbRed: 0.54, green: 0.44, blue: 0.04, alpha: 1.0)
        }
    }

    static func nsKickColor(isDark: Bool, palette: AquaColorPalette = .xchatAqua) -> NSColor {
        switch palette {
        case .xchatAqua, .modernAzure, .hexchatWarm:
            return isDark
                ? NSColor(srgbRed: 0.95, green: 0.42, blue: 0.42, alpha: 1.0)
                : NSColor(srgbRed: 0.72, green: 0.13, blue: 0.13, alpha: 1.0)
        }
    }

    static func nsNickColor(isDark: Bool, palette: AquaColorPalette = .xchatAqua) -> NSColor {
        switch palette {
        case .xchatAqua:
            return isDark
                ? NSColor(srgbRed: 0.43, green: 0.69, blue: 1.00, alpha: 1.0)
                : NSColor(srgbRed: 0.09, green: 0.36, blue: 0.71, alpha: 1.0)
        case .modernAzure:
            return isDark
                ? NSColor(srgbRed: 0.46, green: 0.76, blue: 1.00, alpha: 1.0)
                : NSColor(srgbRed: 0.08, green: 0.42, blue: 0.84, alpha: 1.0)
        case .hexchatWarm:
            return isDark
                ? NSColor(srgbRed: 0.48, green: 0.74, blue: 0.96, alpha: 1.0)
                : NSColor(srgbRed: 0.14, green: 0.38, blue: 0.70, alpha: 1.0)
        }
    }

    static func nsModeTopicColor(isDark: Bool, palette: AquaColorPalette = .xchatAqua) -> NSColor {
        switch palette {
        case .xchatAqua:
            return isDark
                ? NSColor(srgbRed: 0.76, green: 0.55, blue: 1.00, alpha: 1.0)
                : NSColor(srgbRed: 0.42, green: 0.18, blue: 0.59, alpha: 1.0)
        case .modernAzure:
            return isDark
                ? NSColor(srgbRed: 0.58, green: 0.64, blue: 1.00, alpha: 1.0)
                : NSColor(srgbRed: 0.25, green: 0.32, blue: 0.78, alpha: 1.0)
        case .hexchatWarm:
            return isDark
                ? NSColor(srgbRed: 0.42, green: 0.84, blue: 0.60, alpha: 1.0)
                : NSColor(srgbRed: 0.08, green: 0.50, blue: 0.28, alpha: 1.0)
        }
    }

    static func nsClassicNickColor(isDark: Bool, palette: AquaColorPalette = .xchatAqua) -> NSColor {
        switch palette {
        case .xchatAqua:
            return isDark
                ? NSColor(srgbRed: 0.48, green: 0.69, blue: 1.00, alpha: 1.0)
                : NSColor(srgbRed: 0.17, green: 0.31, blue: 0.64, alpha: 1.0)
        case .modernAzure:
            return isDark
                ? NSColor(srgbRed: 0.40, green: 0.73, blue: 1.00, alpha: 1.0)
                : NSColor(srgbRed: 0.10, green: 0.40, blue: 0.78, alpha: 1.0)
        case .hexchatWarm:
            return isDark
                ? NSColor(srgbRed: 0.62, green: 0.78, blue: 0.96, alpha: 1.0)
                : NSColor(srgbRed: 0.18, green: 0.35, blue: 0.60, alpha: 1.0)
        }
    }

    static func nsHighlightBackground(isDark: Bool, palette: AquaColorPalette = .xchatAqua) -> NSColor {
        switch palette {
        case .xchatAqua, .modernAzure:
            return NSColor(srgbRed: 0.16, green: 0.50, blue: 1.00, alpha: isDark ? 0.19 : 0.12)
        case .hexchatWarm:
            return NSColor.systemOrange.withAlphaComponent(isDark ? 0.18 : 0.14)
        }
    }

    static func nsUnreadMarkerColor(isDark: Bool) -> NSColor {
        isDark
            ? NSColor(srgbRed: 1.00, green: 0.40, blue: 0.40, alpha: 0.88)
            : NSColor(srgbRed: 0.85, green: 0.22, blue: 0.22, alpha: 0.85)
    }

    static func nsDividerColor(isDark: Bool) -> NSColor {
        NSColor.labelColor.withAlphaComponent(isDark ? 0.22 : 0.24)
    }
}

/// Modern XChat Aqua / Azure accent helpers for tabs, badges, and status chrome.
enum AquaAccent {
    static var activeTabGradient: LinearGradient {
        LinearGradient(
            colors: [
                Color(nsColor: NSColor(srgbRed: 0.30, green: 0.62, blue: 1.00, alpha: 0.92)),
                Color(nsColor: NSColor(srgbRed: 0.12, green: 0.46, blue: 0.94, alpha: 0.92)),
            ],
            startPoint: .top,
            endPoint: .bottom
        )
    }

    static func unreadDataColor(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.45, green: 0.74, blue: 1.0)
            : Color(red: 0.08, green: 0.38, blue: 0.82)
    }

    static func mentionColor(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 1.0, green: 0.46, blue: 0.46)
            : Color(red: 0.80, green: 0.12, blue: 0.16)
    }
}

/// Glossy Aqua status orb for channel user privileges (`~`, `&`, `@`, `%`, `+`).
struct AquaStatusOrb: View {
    let prefixes: String
    var size: CGFloat = 8.5

    var body: some View {
        if let base = orbColor(for: prefixes) {
            ZStack {
                Circle()
                    .fill(
                        RadialGradient(
                            colors: [
                                Color.white.opacity(0.85),
                                base,
                                base.opacity(0.85),
                            ],
                            center: UnitPoint(x: 0.32, y: 0.28),
                            startRadius: 0.5,
                            endRadius: size * 0.75
                        )
                    )
                Circle()
                    .stroke(Color.black.opacity(0.22), lineWidth: 0.5)
            }
            .frame(width: size, height: size)
        } else {
            Color.clear
                .frame(width: size, height: size)
        }
    }

    private func orbColor(for prefixes: String) -> Color? {
        if prefixes.contains("~") || prefixes.contains("&") {
            return Color(red: 0.64, green: 0.36, blue: 0.95)
        }
        if prefixes.contains("@") {
            return Color(red: 0.20, green: 0.76, blue: 0.30)
        }
        if prefixes.contains("%") {
            return Color(red: 0.16, green: 0.54, blue: 0.96)
        }
        if prefixes.contains("+") {
            return Color(red: 0.90, green: 0.68, blue: 0.14)
        }
        return nil
    }
}

/// Glossy connection status orb for server tabs and network tree headers.
struct AquaConnectionOrb: View {
    let phase: ConnectionPhase
    var size: CGFloat = 7.5

    var body: some View {
        let base = color(for: phase)
        ZStack {
            Circle()
                .fill(
                    RadialGradient(
                        colors: [Color.white.opacity(0.75), base],
                        center: UnitPoint(x: 0.32, y: 0.28),
                        startRadius: 0.4,
                        endRadius: size * 0.7
                    )
                )
            Circle()
                .stroke(Color.black.opacity(0.2), lineWidth: 0.5)
        }
        .frame(width: size, height: size)
    }

    private func color(for phase: ConnectionPhase) -> Color {
        switch phase {
        case .connected: return Color(red: 0.20, green: 0.78, blue: 0.34)
        case .connecting, .registering, .reconnecting: return Color.orange
        case .error: return Color.red
        case .disconnected: return Color.gray.opacity(0.75)
        }
    }
}

/// Interactive 8pt floating split gutter with a hover capsule grabber.
struct AquaSplitDivider: View {
    let onDragChanged: (CGFloat) -> Void
    let onDragEnded: () -> Void

    @LocalState private var isHovering: Bool = false
    @LocalState private var isDragging: Bool = false

    var body: some View {
        ZStack {
            Capsule()
                .fill(Color.primary.opacity(isHovering || isDragging ? 0.28 : 0.0))
                .frame(width: 3, height: 38)
                .animation(.easeOut(duration: 0.14), value: isHovering || isDragging)
        }
        .frame(width: 8)
        .frame(maxHeight: .infinity)
        .contentShape(Rectangle())
        .onHover { inside in
            if inside && !isHovering {
                isHovering = true
                NSCursor.resizeLeftRight.push()
            } else if !inside && isHovering {
                isHovering = false
                NSCursor.pop()
            }
        }
        .gesture(
            DragGesture(minimumDistance: 1, coordinateSpace: .global)
                .onChanged { value in
                    isDragging = true
                    onDragChanged(value.translation.width)
                }
                .onEnded { _ in
                    isDragging = false
                    onDragEnded()
                }
        )
        .onDisappear {
            if isHovering {
                isHovering = false
                NSCursor.pop()
            }
        }
    }
}

/// Vibrational translucent button style for compact controls inside Liquid Glass panels.
struct AquaBevelButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        BevelButtonBody(configuration: configuration)
    }

    private struct BevelButtonBody: View {
        let configuration: Configuration
        @Environment(\.colorScheme) private var colorScheme
        @Environment(\.isEnabled) private var isEnabled
        @LocalState private var isHovered: Bool = false

        var body: some View {
            let fillOpacity: Double = {
                if configuration.isPressed {
                    return colorScheme == .dark ? 0.20 : 0.14
                }
                if isHovered {
                    return colorScheme == .dark ? 0.14 : 0.095
                }
                return colorScheme == .dark ? 0.09 : 0.055
            }()
            let strokeTop = Color.white.opacity(colorScheme == .dark ? 0.20 : 0.50)
            let strokeBottom = Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.12)

            configuration.label
                .padding(.horizontal, 7)
                .padding(.vertical, 3.5)
                .background(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .fill(Color.primary.opacity(fillOpacity))
                )
                .overlay {
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .stroke(
                            LinearGradient(
                                colors: [strokeTop, strokeBottom],
                                startPoint: .top,
                                endPoint: .bottom
                            ),
                            lineWidth: 0.75
                        )
                }
                .foregroundStyle(isEnabled ? Color.primary : Color.secondary.opacity(0.6))
                .opacity(isEnabled ? 1.0 : 0.55)
                .onHover { inside in
                    isHovered = inside
                }
        }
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
