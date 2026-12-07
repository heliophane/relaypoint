import Foundation
import UserNotifications

/// Bundle-safe macOS desktop notification wrapper.
/// Never touches `UNUserNotificationCenter` when launched unbundled via `swift run`.
@MainActor
public final class NotificationService {
    public static let shared = NotificationService()
    private var requestedAuth = false

    public var isBundledApp: Bool {
        Bundle.main.bundleURL.pathExtension == "app" && Bundle.main.bundleIdentifier != nil
    }

    public func requestPermissionIfAvailable() {
        guard isBundledApp, !requestedAuth else { return }
        requestedAuth = true
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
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
