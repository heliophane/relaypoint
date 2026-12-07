#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="debug"
SWIFT_CONFIG="debug"
APP_ARGS=()

for arg in "$@"; do
    case "$arg" in
        --release)
            PROFILE="release"
            SWIFT_CONFIG="release"
            ;;
        --debug)
            PROFILE="debug"
            SWIFT_CONFIG="debug"
            ;;
        *)
            APP_ARGS+=("$arg")
            ;;
    esac
done

"$ROOT_DIR/scripts/build-macos.sh" "--$PROFILE"

BIN_PATH="$(RELAYPOINT_RUST_PROFILE="$PROFILE" swift build --package-path "$ROOT_DIR/macos" -c "$SWIFT_CONFIG" --show-bin-path)/RelaypointApp"
echo "==> Launching $BIN_PATH ${APP_ARGS[*]:-}"
exec "$BIN_PATH" ${APP_ARGS[@]+"${APP_ARGS[@]}"}
