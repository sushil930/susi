#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?usage: build-rpm.sh <version> [out-dir]}"
VERSION="${VERSION#v}"
OUT_DIR="${2:-dist}"

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo not found on PATH (install rustup or cargo package)" >&2
    exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RPM_TOP="$(mktemp -d)"
trap 'rm -rf "$RPM_TOP"' EXIT

mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}

SRC_STAGE="$RPM_TOP/susi-${VERSION}"
mkdir -p "$SRC_STAGE"
tar -C "$ROOT_DIR" \
    --exclude='./target' \
    --exclude='./dist' \
    --exclude='./logo-package' \
    --exclude='./.git' \
    -cf - . | tar -C "$SRC_STAGE" -xf -
tar -C "$RPM_TOP" -czf "$RPM_TOP/SOURCES/susi-${VERSION}.tar.gz" "susi-${VERSION}"

cp "$ROOT_DIR/packaging/rpm/susi.spec" "$RPM_TOP/SPECS/susi.spec"
rpmbuild -bb \
    --define "_topdir $RPM_TOP" \
    --define "_version $VERSION" \
    "$RPM_TOP/SPECS/susi.spec"

mkdir -p "$ROOT_DIR/$OUT_DIR"
find "$RPM_TOP/RPMS" -name '*.rpm' -exec cp {} "$ROOT_DIR/$OUT_DIR/" \;
ls -lh "$ROOT_DIR/$OUT_DIR"/*.rpm
