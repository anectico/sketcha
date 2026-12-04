#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

TEAM_ID=28KHDA6QW8
SPARKLE_PUBLIC_KEY=yCCct1ErNZvGtlxIIHyiLbWUhrgPS++9MvBQ6P0l4UU=
APP=target/macos/Sketcha.app
DMG=target/macos/Sketcha.dmg

fail() {
  echo "verify-macos: $*" >&2
  exit 1
}

lipo -archs "$APP/Contents/MacOS/Sketcha" | grep -q arm64 || fail "the app is missing arm64"
lipo -archs "$APP/Contents/MacOS/Sketcha" | grep -q x86_64 || fail "the app is missing x86_64"
codesign -dv "$APP" 2>&1 | grep -q "TeamIdentifier=$TEAM_ID" || fail "the app is not signed by team $TEAM_ID"
codesign --verify --deep --strict "$APP" || fail "the app signature is invalid"
SPARKLE="$APP/Contents/Frameworks/Sparkle.framework"
[[ -d "$SPARKLE" ]] || fail "Sparkle.framework is not bundled"
codesign -dv "$SPARKLE" 2>&1 | grep -q "TeamIdentifier=$TEAM_ID" || fail "Sparkle.framework is not signed by team $TEAM_ID"
otool -L "$APP/Contents/MacOS/Sketcha" | grep -q "@rpath/Sparkle.framework" || fail "the app does not link Sparkle"
otool -l "$APP/Contents/MacOS/Sketcha" | grep -q "@executable_path/../Frameworks" || fail "the app cannot find its bundled frameworks"
[[ "$(/usr/libexec/PlistBuddy -c 'Print :SUPublicEDKey' "$APP/Contents/Info.plist")" == "$SPARKLE_PUBLIC_KEY" ]] || fail "the update key in Info.plist is wrong"
xcrun stapler validate "$APP" >/dev/null || fail "the app has no stapled notarization ticket"
xcrun stapler validate "$DMG" >/dev/null || fail "the disk image has no stapled notarization ticket"
spctl --assess --type execute "$APP" || fail "Gatekeeper rejects the app"
spctl --assess --type open --context context:primary-signature "$DMG" || fail "Gatekeeper rejects the disk image"
echo "Sketcha.app and Sketcha.dmg are universal, signed by $TEAM_ID, notarized, accepted by Gatekeeper and ready for automatic updates"
