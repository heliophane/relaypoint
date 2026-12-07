#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="debug"
CARGO_FLAGS=()
SWIFT_CONFIG="debug"

for arg in "$@"; do
    case "$arg" in
        --release)
            PROFILE="release"
            CARGO_FLAGS=(--release)
            SWIFT_CONFIG="release"
            ;;
        --debug)
            PROFILE="debug"
            CARGO_FLAGS=()
            SWIFT_CONFIG="debug"
            ;;
        *)
            echo "Unknown option: $arg" >&2
            echo "Usage: $0 [--debug|--release]" >&2
            exit 1
            ;;
    esac
done

echo "==> Building relaypoint-ffi ($PROFILE)..."
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p relaypoint-ffi ${CARGO_FLAGS[@]+"${CARGO_FLAGS[@]}"}

echo "==> Syncing C header..."
cp "$ROOT_DIR/core/relaypoint-ffi/include/relaypoint.h" \
   "$ROOT_DIR/macos/Sources/CRelaypoint/include/relaypoint.h"

echo "==> Building macOS client ($SWIFT_CONFIG)..."
RELAYPOINT_RUST_PROFILE="$PROFILE" swift build --package-path "$ROOT_DIR/macos" -c "$SWIFT_CONFIG"

echo "==> Build complete."
