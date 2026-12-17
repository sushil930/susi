#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?usage: build-arch.sh <version> [out-dir]}"
VERSION="${VERSION#v}"
OUT_DIR="${2:-dist}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

SRC_NAME="susi-${VERSION}"
mkdir -p "$WORK_DIR/$SRC_NAME"
tar -C "$ROOT_DIR" \
    --exclude='./target' \
    --exclude='./dist' \
    --exclude='./logo-package' \
    --exclude='./.git' \
    -cf - . | tar -C "$WORK_DIR/$SRC_NAME" -xf -
tar -C "$WORK_DIR" -czf "$WORK_DIR/${SRC_NAME}.tar.gz" "$SRC_NAME"

sed "s/^pkgver=.*/pkgver=${VERSION}/" "$ROOT_DIR/packaging/arch/PKGBUILD" > "$WORK_DIR/PKGBUILD"

if [ "$(id -u)" -eq 0 ]; then
    if ! id -u builder >/dev/null 2>&1; then
        useradd -m builder
    fi
    chown -R builder:builder "$WORK_DIR"
    su - builder -c "cd '$WORK_DIR' && makepkg -f --noconfirm --nocheck"
else
    (cd "$WORK_DIR" && makepkg -f --noconfirm --nocheck)
fi

mkdir -p "$ROOT_DIR/$OUT_DIR"
find "$WORK_DIR" -maxdepth 1 -name '*.pkg.tar.*' -exec cp {} "$ROOT_DIR/$OUT_DIR/" \;
ls -lh "$ROOT_DIR/$OUT_DIR"/*.pkg.tar.*
