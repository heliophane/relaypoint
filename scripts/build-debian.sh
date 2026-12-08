#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARCH="${1:-}"

echo "==> Building relaypointd (release)..."
if [[ -n "$ARCH" ]]; then
    cargo build --manifest-path "$ROOT_DIR/Cargo.toml" --release -p relaypoint-daemon --bin relaypointd --target "$ARCH"
else
    cargo build --manifest-path "$ROOT_DIR/Cargo.toml" --release -p relaypoint-daemon --bin relaypointd
fi

if command -v cargo-deb >/dev/null 2>&1; then
    echo "==> Packaging .deb with cargo-deb..."
    if [[ -n "$ARCH" ]]; then
        cargo deb --manifest-path "$ROOT_DIR/Cargo.toml" -p relaypoint-daemon --target "$ARCH" --no-build
    else
        cargo deb --manifest-path "$ROOT_DIR/Cargo.toml" -p relaypoint-daemon --no-build
    fi
    echo "==> Debian package created under target/debian/."
else
    echo "==> Binary ready at target/release/relaypointd (install cargo-deb to build a .deb package)."
fi
