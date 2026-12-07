import SwiftUI

/// Uses SwiftUI's `@propertyWrapper struct State<Value>` directly, avoiding the
/// macOS 27 SDK `@State` attached macro (whose `SwiftUIMacros` plugin is Xcode-only).
typealias LocalState<Value> = SwiftUI.State<Value>
