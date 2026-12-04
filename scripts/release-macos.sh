#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export NOTARY_KEYCHAIN_PROFILE=${NOTARY_KEYCHAIN_PROFILE:-MegaCleaner-Notarize}
TEAM_ID=28KHDA6QW8
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG="v$VERSION"
DMG=target/macos/Sketcha.dmg
APP=target/macos/Sketcha.app

fail() {
  echo "release-macos: $*" >&2
  exit 1
}

[[ "$(git rev-parse --abbrev-ref HEAD)" == main ]] || fail "release from main"
[[ -z "$(git status --porcelain)" ]] || fail "commit or stash your changes first"
git fetch --quiet origin main --tags
[[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]] || fail "main is not in sync with origin/main"
if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  fail "$TAG already exists; bump version in Cargo.toml first"
fi
xcrun notarytool history --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" >/dev/null \
  || fail "notarytool profile $NOTARY_KEYCHAIN_PROFILE is missing (xcrun notarytool store-credentials)"
export MACOS_SIGNING_IDENTITY="Developer ID Application: Morco Labs LLC ($TEAM_ID)"

scripts/build-macos.sh

lipo -archs "$APP/Contents/MacOS/Sketcha" | grep -q arm64 || fail "the app is missing arm64"
lipo -archs "$APP/Contents/MacOS/Sketcha" | grep -q x86_64 || fail "the app is missing x86_64"
codesign -dv "$APP" 2>&1 | grep -q "TeamIdentifier=$TEAM_ID" || fail "the app is not signed by team $TEAM_ID"
xcrun stapler validate "$APP" >/dev/null || fail "the app has no stapled notarization ticket"
xcrun stapler validate "$DMG" >/dev/null || fail "the disk image has no stapled notarization ticket"
spctl --assess --type open --context context:primary-signature -v "$DMG" 2>&1 | grep -q accepted || fail "Gatekeeper rejects the disk image"

git tag -a "$TAG" -m "Sketcha $VERSION"
git push origin "$TAG"
gh release create "$TAG" "$DMG" --title "Sketcha $VERSION" --generate-notes
echo "Released Sketcha $VERSION: https://github.com/anectico/sketcha/releases/tag/$TAG"
