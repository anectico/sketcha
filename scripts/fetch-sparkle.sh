#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

SPARKLE_VERSION=2.10.1
SPARKLE_SHA256=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27
DEST="$PWD/target/sparkle/$SPARKLE_VERSION"
STAMP="$DEST/.verified-$SPARKLE_SHA256"

if [[ -f "$STAMP" && -d "$DEST/Sparkle.framework" ]]; then
  echo "$DEST"
  exit 0
fi

mkdir -p target/sparkle
TMP=$(mktemp -d target/sparkle/download.XXXXXX)
trap 'rm -rf "$TMP"' EXIT
curl -fsSL --retry 3 -o "$TMP/sparkle.tar.xz" \
  "https://github.com/sparkle-project/Sparkle/releases/download/$SPARKLE_VERSION/Sparkle-$SPARKLE_VERSION.tar.xz"
actual=$(shasum -a 256 "$TMP/sparkle.tar.xz" | cut -d' ' -f1)
if [[ "$actual" != "$SPARKLE_SHA256" ]]; then
  echo "fetch-sparkle: checksum mismatch (expected $SPARKLE_SHA256, got $actual)" >&2
  exit 1
fi
mkdir "$TMP/x"
tar -xf "$TMP/sparkle.tar.xz" -C "$TMP/x"
[[ -d "$TMP/x/Sparkle.framework" ]] || { echo "fetch-sparkle: Sparkle.framework missing from the archive" >&2; exit 1; }
rm -rf "$DEST"
mv "$TMP/x" "$DEST"
touch "$STAMP"
echo "$DEST"
