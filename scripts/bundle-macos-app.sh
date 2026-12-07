#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="release"
SWIFT_CONFIG="release"

for arg in "$@"; do
    case "$arg" in
        --debug)
            PROFILE="debug"
            SWIFT_CONFIG="debug"
            ;;
        --release)
            PROFILE="release"
            SWIFT_CONFIG="release"
            ;;
        *)
            echo "Unknown option: $arg" >&2
            echo "Usage: $0 [--debug|--release]" >&2
            exit 1
            ;;
    esac
done

"$ROOT_DIR/scripts/build-macos.sh" "--$PROFILE"

BIN_DIR="$(RELAYPOINT_RUST_PROFILE="$PROFILE" swift build --package-path "$ROOT_DIR/macos" -c "$SWIFT_CONFIG" --show-bin-path)"
BIN_PATH="$BIN_DIR/RelaypointApp"
APP_BUNDLE="$ROOT_DIR/dist/Relaypoint.app"

rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/RelaypointApp"
cp "$ROOT_DIR/macos/Resources/Info.plist" "$APP_BUNDLE/Contents/Info.plist"
chmod +x "$APP_BUNDLE/Contents/MacOS/RelaypointApp"

echo "==> Created bundle: $APP_BUNDLE"
echo "==> Launch with: open \"$APP_BUNDLE\""
