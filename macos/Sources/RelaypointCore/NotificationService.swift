import AppKit
import Foundation
import UserNotifications

public enum AlertEventKind: String, CaseIterable, Identifiable, Codable, Sendable {
    case channelHighlight
    case privateMessage
    case channelMessage
    case notice
    case disconnected

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .channelHighlight: return "Channel Highlight"
        case .privateMessage: return "Private Message (DM)"
        case .channelMessage: return "Channel Message"
        case .notice: return "Notice"
        case .disconnected: return "Server Disconnected"
        }
    }
}

public struct EventAlertRule: Codable, Sendable, Equatable, Identifiable {
    public var id: AlertEventKind { kind }
    public var kind: AlertEventKind
    public var soundName: String
    public var showNotification: Bool
    public var bounceDock: Bool
    public var showDockBadge: Bool

    public init(
        kind: AlertEventKind,
        soundName: String = "<none>",
        showNotification: Bool = false,
        bounceDock: Bool = false,
        showDockBadge: Bool = false
    ) {
        self.kind = kind
        self.soundName = soundName
        self.showNotification = showNotification
        self.bounceDock = bounceDock
        self.showDockBadge = showDockBadge
    }

    public static let defaultRules: [EventAlertRule] = [
        EventAlertRule(kind: .channelHighlight, soundName: "Pop", showNotification: true, bounceDock: true, showDockBadge: true),
        EventAlertRule(kind: .privateMessage, soundName: "Glass", showNotification: true, bounceDock: true, showDockBadge: true),
        EventAlertRule(kind: .channelMessage, soundName: "<none>", showNotification: false, bounceDock: false, showDockBadge: false),
        EventAlertRule(kind: .notice, soundName: "Tink", showNotification: false, bounceDock: false, showDockBadge: false),
        EventAlertRule(kind: .disconnected, soundName: "Basso", showNotification: true, bounceDock: false, showDockBadge: false),
    ]
}

/// Bundle-safe macOS desktop notification, sound, and Dock alert wrapper.
/// Never touches `UNUserNotificationCenter` when launched unbundled via `swift run`,
/// and guards all AppKit `NSApp` / `NSSound` calls so headless tests remain safe.
@MainActor
public final class NotificationService {
    public static let shared = NotificationService()
    private var requestedAuth = false

    public static let availableSystemSounds: [String] = [
        "<none>",
        "Basso",
        "Blow",
        "Bottle",
        "Frog",
        "Funk",
        "Glass",
        "Hero",
        "Morse",
        "Ping",
        "Pop",
        "Purr",
        "Sosumi",
        "Submarine",
        "Tink",
    ]

    public var isBundledApp: Bool {
        Bundle.main.bundleURL.pathExtension == "app" && Bundle.main.bundleIdentifier != nil
    }

    public func requestPermissionIfAvailable() {
        guard isBundledApp, !requestedAuth else { return }
        requestedAuth = true
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    public func playSound(named soundName: String) {
        guard soundName != "<none>", !soundName.isEmpty, NSApp != nil else { return }
        NSSound(named: NSSound.Name(soundName))?.play()
    }

    public func bounceDock(continuous: Bool) {
        guard NSApp != nil else { return }
        NSApp.requestUserAttention(continuous ? .criticalRequest : .informationalRequest)
    }

    public func updateDockBadge(count: UInt32) {
        guard NSApp != nil else { return }
        NSApp.dockTile.badgeLabel = count > 0 ? "\(count)" : nil
    }

    public func handleEventAlert(
        rule: EventAlertRule,
        onlyWhenInactive: Bool,
        bounceContinuously: Bool,
        serverName: String,
        bufferName: String,
        senderNick: String,
        preview: String,
        isDirectMessage: Bool
    ) {
        let isAppActive = NSApp?.isActive ?? false
        if onlyWhenInactive && isAppActive {
            return
        }
        if rule.soundName != "<none>" {
            playSound(named: rule.soundName)
        }
        if rule.bounceDock {
            bounceDock(continuous: bounceContinuously)
        }
        if rule.showNotification {
            postMentionNotification(
                serverName: serverName,
                bufferName: bufferName,
                senderNick: senderNick,
                preview: preview,
                isDirectMessage: isDirectMessage
            )
        }
    }

    public func postMentionNotification(
        serverName: String,
        bufferName: String,
        senderNick: String,
        preview: String,
        isDirectMessage: Bool
    ) {
        guard isBundledApp else { return }
        requestPermissionIfAvailable()

        let content = UNMutableNotificationContent()
        content.title = isDirectMessage
            ? "\(senderNick) (\(serverName))"
            : "\(senderNick) in \(bufferName) (\(serverName))"
        content.body = preview
        content.sound = .default

        let request = UNNotificationRequest(
            identifier: UUID().uuidString,
            content: content,
            trigger: nil
        )
        UNUserNotificationCenter.current().add(request, withCompletionHandler: nil)
    }
}
