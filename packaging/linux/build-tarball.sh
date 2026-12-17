#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?usage: build-tarball.sh <version> [binary-path] [out-dir]}"
VERSION="${VERSION#v}"
BINARY_PATH="${2:-target/release/susi}"
OUT_DIR="${3:-dist}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG_NAME="susi-${VERSION}-linux-x86_64"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

PKG_DIR="$STAGE_DIR/$PKG_NAME"
mkdir -p "$PKG_DIR/bin" "$PKG_DIR/share/applications" "$PKG_DIR/share/icons"

install -m 755 "$ROOT_DIR/$BINARY_PATH" "$PKG_DIR/bin/susi"
strip --strip-unneeded "$PKG_DIR/bin/susi" 2>/dev/null || true

install -m 644 "$ROOT_DIR/assets/org.susi.Player.desktop" \
    "$PKG_DIR/share/applications/org.susi.Player.desktop"
cp -r "$ROOT_DIR/assets/icons/hicolor" "$PKG_DIR/share/icons/"
install -m 755 "$ROOT_DIR/packaging/linux/install.sh" "$PKG_DIR/install.sh"
install -m 755 "$ROOT_DIR/packaging/linux/uninstall.sh" "$PKG_DIR/uninstall.sh"
if [ -f "$ROOT_DIR/README.md" ]; then
    install -m 644 "$ROOT_DIR/README.md" "$PKG_DIR/README.md"
fi

mkdir -p "$ROOT_DIR/$OUT_DIR"
tar -C "$STAGE_DIR" -czf "$ROOT_DIR/$OUT_DIR/${PKG_NAME}.tar.gz" "$PKG_NAME"
echo "Built $ROOT_DIR/$OUT_DIR/${PKG_NAME}.tar.gz"
