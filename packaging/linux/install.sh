#!/usr/bin/env bash
set -euo pipefail

PREFIX=""
if [ "$(id -u)" -eq 0 ]; then
    PREFIX="/usr/local"
else
    PREFIX="${HOME}/.local"
fi

while [ "$#" -gt 0 ]; do
    case "$1" in
        --prefix)
            PREFIX="${2:?missing path after --prefix}"
            shift 2
            ;;
        --prefix=*)
            PREFIX="${1#--prefix=}"
            shift
            ;;
        -h|--help)
            echo "Usage: $0 [--prefix <dir>]"
            echo "Defaults to ~/.local for regular users or /usr/local when run as root."
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_ID="org.susi.Player"
BIN_DIR="$PREFIX/bin"
SHARE_DIR="$PREFIX/share"
APPS_DIR="$SHARE_DIR/applications"
ICON_ROOT="$SHARE_DIR/icons/hicolor"

install -Dm 755 "$SCRIPT_DIR/bin/susi" "$BIN_DIR/susi"

if [ ! -f "$ICON_ROOT/index.theme" ] && [ -f /usr/share/icons/hicolor/index.theme ]; then
    install -Dm 644 /usr/share/icons/hicolor/index.theme "$ICON_ROOT/index.theme"
fi

install -Dm 644 "$SCRIPT_DIR/share/icons/hicolor/scalable/apps/$APP_ID.svg" \
    "$ICON_ROOT/scalable/apps/$APP_ID.svg"
install -Dm 644 "$SCRIPT_DIR/share/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg" \
    "$ICON_ROOT/symbolic/apps/$APP_ID-symbolic.svg"

for size in 16x16 24x24 32x32 48x48 64x64 128x128 256x256 512x512; do
    install -Dm 644 "$SCRIPT_DIR/share/icons/hicolor/$size/apps/$APP_ID.png" \
        "$ICON_ROOT/$size/apps/$APP_ID.png"
done

mkdir -p "$APPS_DIR"
sed "s|^Exec=.*|Exec=$BIN_DIR/susi %U|" \
    "$SCRIPT_DIR/share/applications/$APP_ID.desktop" > "$APPS_DIR/$APP_ID.desktop"
chmod 644 "$APPS_DIR/$APP_ID.desktop"

if command -v gtk4-update-icon-cache >/dev/null 2>&1; then
    gtk4-update-icon-cache -f -t "$ICON_ROOT" >/dev/null 2>&1 || true
elif command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$ICON_ROOT" >/dev/null 2>&1 || true
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi

echo "Installed Susi to $BIN_DIR/susi"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Note: add $BIN_DIR to your PATH to launch 'susi' from a terminal." ;;
esac

LDCONFIG_BIN="$(command -v ldconfig || command -v /sbin/ldconfig || command -v /usr/sbin/ldconfig || true)"
if [ -n "$LDCONFIG_BIN" ]; then
    if ! "$LDCONFIG_BIN" -p 2>/dev/null | grep -qE "libmpv\.so\.(2|1)"; then
        echo "Warning: libmpv runtime library was not detected in ldconfig cache."
        echo "Install mpv/libmpv from your distro package manager (e.g. libmpv2/libmpv1, mpv-libs, or mpv)."
    fi
elif ! compgen -G "/usr/lib*/libmpv.so.[12]*" >/dev/null 2>&1 && ! compgen -G "/usr/lib/*/libmpv.so.[12]*" >/dev/null 2>&1; then
    echo "Warning: libmpv runtime library was not detected."
    echo "Install mpv/libmpv from your distro package manager (e.g. libmpv2/libmpv1, mpv-libs, or mpv)."
fi
