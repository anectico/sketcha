#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG="v$VERSION"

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

if [[ "${1:-}" == "--local" ]]; then
  export NOTARY_KEYCHAIN_PROFILE=${NOTARY_KEYCHAIN_PROFILE:-MegaCleaner-Notarize}
  export MACOS_SIGNING_IDENTITY="Developer ID Application: Morco Labs LLC (28KHDA6QW8)"
  xcrun notarytool history --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" >/dev/null \
    || fail "notarytool profile $NOTARY_KEYCHAIN_PROFILE is missing (xcrun notarytool store-credentials)"
  scripts/build-macos.sh
  scripts/verify-macos.sh
  gh release create "$TAG" target/macos/Sketcha.dmg --target main --title "Sketcha $VERSION" --generate-notes
  echo "Released Sketcha $VERSION from this Mac: https://github.com/anectico/sketcha/releases/tag/$TAG"
  exit 0
fi

git tag -a "$TAG" -m "Sketcha $VERSION"
git push origin "$TAG"
echo "Pushed $TAG: CI now builds, signs, notarizes and publishes Sketcha $VERSION"
echo "Follow it at https://github.com/anectico/sketcha/actions"
