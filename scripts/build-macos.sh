#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)
if [[ "${1:-}" == "--native" ]]; then
  TARGETS=("$(rustc -vV | sed -n 's/^host: //p')")
fi

VERSION=${SKETCHA_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
export SKETCHA_VERSION="$VERSION"
OUT=target/macos
APP="$OUT/Sketcha.app"
DMG="$OUT/Sketcha.dmg"

SPARKLE_FRAMEWORK_PATH=$(scripts/fetch-sparkle.sh)
export SPARKLE_FRAMEWORK_PATH

binaries=()
for target in "${TARGETS[@]}"; do
  rustup target add "$target" >/dev/null
  cargo build --release --locked --features sparkle --target "$target"
  binaries+=("target/$target/release/ex-concept")
done

rm -rf "$OUT"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
lipo -create -output "$APP/Contents/MacOS/Sketcha" "${binaries[@]}"
sed -e "s/@VERSION@/$VERSION/g" macos/Info.plist > "$APP/Contents/Info.plist"
plutil -lint -s "$APP/Contents/Info.plist"
SPARKLE="$APP/Contents/Frameworks/Sparkle.framework"
ditto "$SPARKLE_FRAMEWORK_PATH/Sparkle.framework" "$SPARKLE"
rm -rf "$SPARKLE/Versions/B/XPCServices"
cp macos/Sketcha.icns "$APP/Contents/Resources/Sketcha.icns"
printf 'APPL????' > "$APP/Contents/PkgInfo"

IDENTITY=${MACOS_SIGNING_IDENTITY:-$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -1)}

sign() {
  if [[ -n "$IDENTITY" ]]; then
    codesign --force --timestamp --options runtime --sign "$IDENTITY" "$1"
  else
    codesign --force --sign - "$1"
  fi
}

can_notarize() {
  [[ -n "$IDENTITY" ]] && { [[ -n "${NOTARY_KEYCHAIN_PROFILE:-}" ]] || [[ -n "${APPLE_API_KEY_PATH:-}" ]]; }
}

notarize() {
  if [[ -n "${NOTARY_KEYCHAIN_PROFILE:-}" ]]; then
    xcrun notarytool submit "$1" --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" --wait --timeout 30m
  else
    xcrun notarytool submit "$1" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER" --wait --timeout 30m
  fi
}

sign "$SPARKLE/Versions/B/Autoupdate"
sign "$SPARKLE/Versions/B/Updater.app"
sign "$SPARKLE"
sign "$APP"
codesign --verify --deep --strict "$APP"

if can_notarize; then
  ditto -c -k --keepParent "$APP" "$OUT/Sketcha.zip"
  notarize "$OUT/Sketcha.zip"
  xcrun stapler staple "$APP"
  rm "$OUT/Sketcha.zip"
fi

STAGING="$OUT/dmg"
mkdir -p "$STAGING"
cp -R "$APP" "$STAGING/"
ln -s /Applications "$STAGING/Applications"
hdiutil create -volname "Sketcha" -srcfolder "$STAGING" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
rm -rf "$STAGING"
sign "$DMG"

if can_notarize; then
  notarize "$DMG"
  xcrun stapler staple "$DMG"
  spctl --assess --type execute -v "$APP"
  echo "Built, signed and notarized $DMG"
elif [[ -n "$IDENTITY" ]]; then
  echo "Built and signed $DMG (not notarized: set NOTARY_KEYCHAIN_PROFILE or APPLE_API_KEY_PATH, APPLE_API_KEY_ID and APPLE_API_ISSUER)"
else
  echo "Built $DMG with an ad-hoc signature (no Developer ID Application certificate found)"
fi
