#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

fail() {
  echo "release-macos: $*" >&2
  exit 1
}

[[ "$(git rev-parse --abbrev-ref HEAD)" == main ]] || fail "release from main"
[[ -z "$(git status --porcelain)" ]] || fail "commit or stash your changes first"
git fetch --quiet origin main --tags
[[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]] || fail "main is not in sync with origin/main"

plan=$(scripts/release-plan.sh)
VERSION=$(sed -n 's/^version=//p' <<<"$plan")
PREVIOUS=$(sed -n 's/^previous=//p' <<<"$plan")
[[ "$(sed -n 's/^changed=//p' <<<"$plan")" == true ]] || fail "the app has not changed since $PREVIOUS"

export SKETCHA_VERSION="$VERSION"
export NOTARY_KEYCHAIN_PROFILE=${NOTARY_KEYCHAIN_PROFILE:-MegaCleaner-Notarize}
export MACOS_SIGNING_IDENTITY="Developer ID Application: Morco Labs LLC (28KHDA6QW8)"
xcrun notarytool history --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" >/dev/null \
  || fail "notarytool profile $NOTARY_KEYCHAIN_PROFILE is missing (xcrun notarytool store-credentials)"

scripts/build-macos.sh
scripts/verify-macos.sh
scripts/make-appcast.sh "$VERSION" "$PREVIOUS"
notes=()
[[ "$PREVIOUS" != none ]] && notes=(--notes-start-tag "$PREVIOUS")
gh release create "v$VERSION" target/macos/Sketcha.dmg target/macos/appcast.xml --target "$(git rev-parse HEAD)" \
  --title "Sketcha $VERSION" --generate-notes "${notes[@]}"
echo "Released Sketcha $VERSION from this Mac: https://github.com/anectico/sketcha/releases/tag/v$VERSION"
