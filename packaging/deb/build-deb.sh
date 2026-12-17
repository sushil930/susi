#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?usage: build-deb.sh <version> [binary-path] [out-dir]}"
VERSION="${VERSION#v}"
BINARY_PATH="${2:-target/release/susi}"
OUT_DIR="${3:-dist}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

PKG_ROOT="$STAGE_DIR/pkg"
mkdir -p "$PKG_ROOT/DEBIAN" \
    "$PKG_ROOT/usr/bin" \
    "$PKG_ROOT/usr/share/applications" \
    "$PKG_ROOT/usr/share/icons"

install -m 755 "$ROOT_DIR/$BINARY_PATH" "$PKG_ROOT/usr/bin/susi"
strip --strip-unneeded "$PKG_ROOT/usr/bin/susi" 2>/dev/null || true

install -m 644 "$ROOT_DIR/assets/org.susi.Player.desktop" \
    "$PKG_ROOT/usr/share/applications/org.susi.Player.desktop"
cp -r "$ROOT_DIR/assets/icons/hicolor" "$PKG_ROOT/usr/share/icons/"

INSTALLED_SIZE="$(du -sk "$PKG_ROOT/usr" | awk '{print $1}')"

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: susi
Version: ${VERSION}
Section: video
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6 (>= 2.35), libgtk-4-1 (>= 4.6), libmpv2 | libmpv1, libgl1, libegl1, hicolor-icon-theme
Recommends: ffmpeg
Maintainer: sushil930 <sushilpatel5113@gmail.com>
Homepage: https://github.com/sushil930/susi
Description: Lightweight GTK4 and libmpv video player for Linux
 Susi is a fast, dark-themed GTK4 desktop video player powered by libmpv,
 featuring audio track switching, embedded and external subtitles, gesture
 controls, auto-hiding HUD, draggable Picture-in-Picture, playback speed
 control, and resume position memory.
EOF

cat > "$PKG_ROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v gtk4-update-icon-cache >/dev/null 2>&1; then
    gtk4-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
elif command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || true
fi
EOF
chmod 755 "$PKG_ROOT/DEBIAN/postinst"

cp "$PKG_ROOT/DEBIAN/postinst" "$PKG_ROOT/DEBIAN/postrm"
chmod 755 "$PKG_ROOT/DEBIAN/postrm"

mkdir -p "$ROOT_DIR/$OUT_DIR"
OUT_DEB="$ROOT_DIR/$OUT_DIR/susi_${VERSION}_amd64.deb"
dpkg-deb --build --root-owner-group "$PKG_ROOT" "$OUT_DEB"
echo "Built $OUT_DEB"
