#!/usr/bin/env bash
set -euo pipefail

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
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

APP_ID="org.susi.Player"
SHARE_DIR="$PREFIX/share"
ICON_ROOT="$SHARE_DIR/icons/hicolor"
APPS_DIR="$SHARE_DIR/applications"

rm -f "$PREFIX/bin/susi"
rm -f "$APPS_DIR/$APP_ID.desktop"
rm -f "$ICON_ROOT/scalable/apps/$APP_ID.svg"
rm -f "$ICON_ROOT/symbolic/apps/$APP_ID-symbolic.svg"
for size in 16x16 24x24 32x32 48x48 64x64 128x128 256x256 512x512; do
    rm -f "$ICON_ROOT/$size/apps/$APP_ID.png"
done

if command -v gtk4-update-icon-cache >/dev/null 2>&1; then
    gtk4-update-icon-cache -f -t "$ICON_ROOT" >/dev/null 2>&1 || true
elif command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$ICON_ROOT" >/dev/null 2>&1 || true
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi

echo "Uninstalled Susi from $PREFIX"
