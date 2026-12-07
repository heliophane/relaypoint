// swift-tools-version: 6.0
import Foundation
import PackageDescription

let packageDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let repoRoot = packageDir.deletingLastPathComponent()
let requestedProfile = ProcessInfo.processInfo.environment["RELAYPOINT_RUST_PROFILE"]?.lowercased()

let debugLibDir = repoRoot.appendingPathComponent("target/debug")
let releaseLibDir = repoRoot.appendingPathComponent("target/release")

let rustLibDir: String = {
    if requestedProfile == "release" {
        return releaseLibDir.path
    }
    let debugLib = debugLibDir.appendingPathComponent("librelaypoint_ffi.a").path
    if FileManager.default.fileExists(atPath: debugLib) || requestedProfile == "debug" {
        return debugLibDir.path
    }
    return releaseLibDir.path
}()

let rustStaticLib = URL(fileURLWithPath: rustLibDir).appendingPathComponent("librelaypoint_ffi.a").path
let cltTestingPluginDir = "/Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing"
let testSwiftSettings: [SwiftSetting] = FileManager.default.fileExists(atPath: cltTestingPluginDir)
    ? [.unsafeFlags(["-plugin-path", cltTestingPluginDir])]
    : []

let package = Package(
    name: "Relaypoint",
    platforms: [
        .macOS(.v14),
    ],
    products: [
        .library(name: "RelaypointCore", targets: ["RelaypointCore"]),
        .executable(name: "RelaypointApp", targets: ["RelaypointApp"]),
    ],
    targets: [
        .target(
            name: "CRelaypoint",
            path: "Sources/CRelaypoint",
            publicHeadersPath: "include"
        ),
        .target(
            name: "RelaypointCore",
            dependencies: ["CRelaypoint"],
            path: "Sources/RelaypointCore",
            linkerSettings: [
                .unsafeFlags([rustStaticLib]),
                .linkedLibrary("iconv"),
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("AppKit"),
                .linkedFramework("UserNotifications"),
            ]
        ),
        .executableTarget(
            name: "RelaypointApp",
            dependencies: ["RelaypointCore"],
            path: "Sources/RelaypointApp"
        ),
        .testTarget(
            name: "RelaypointCoreTests",
            dependencies: ["RelaypointCore"],
            path: "Tests/RelaypointCoreTests",
            swiftSettings: testSwiftSettings
        ),
    ]
)
