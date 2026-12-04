#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=${1:?usage: make-appcast.sh VERSION PREVIOUS_TAG}
PREVIOUS=${2:?usage: make-appcast.sh VERSION PREVIOUS_TAG}
DMG=target/macos/Sketcha.dmg
OUT=target/macos/appcast.xml
REPO=https://github.com/anectico/sketcha
APP_PATHS=(src assets macos Cargo.toml Cargo.lock rust-toolchain.toml)

SIGN_UPDATE="$(scripts/fetch-sparkle.sh)/bin/sign_update"
if [[ -n "${SPARKLE_PRIVATE_KEY_FILE:-}" ]]; then
  key=(--ed-key-file "$SPARKLE_PRIVATE_KEY_FILE")
else
  key=(--account sketcha)
fi
attributes=$("$SIGN_UPDATE" "${key[@]}" "$DMG")
[[ "$attributes" == sparkle:edSignature=*length=* ]] || { echo "make-appcast: unexpected sign_update output" >&2; exit 1; }
signature=$(sed -n 's/.*sparkle:edSignature="\([^"]*\)".*/\1/p' <<<"$attributes")
"$SIGN_UPDATE" "${key[@]}" --verify "$DMG" "$signature"

escape() {
  sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'
}

range=HEAD
[[ "$PREVIOUS" != none ]] && range="$PREVIOUS..HEAD"
changes=$(git log --no-merges --format='%s' "$range" -- "${APP_PATHS[@]}" | head -30 | escape | sed 's|.*|      <li>&</li>|')
[[ -n "$changes" ]] || changes="      <li>Improvements and fixes</li>"

cat > "$OUT" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Sketcha</title>
    <link>$REPO</link>
    <item>
      <title>Sketcha $VERSION</title>
      <pubDate>$(LC_ALL=C date -u '+%a, %d %b %Y %H:%M:%S +0000')</pubDate>
      <sparkle:version>$VERSION</sparkle:version>
      <sparkle:shortVersionString>$VERSION</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>11.0</sparkle:minimumSystemVersion>
      <sparkle:fullReleaseNotesLink>$REPO/releases/tag/v$VERSION</sparkle:fullReleaseNotesLink>
      <description><![CDATA[
    <ul>
$changes
    </ul>
      ]]></description>
      <enclosure url="$REPO/releases/download/v$VERSION/Sketcha.dmg" type="application/octet-stream" $attributes />
    </item>
  </channel>
</rss>
XML
xmllint --noout "$OUT"
echo "Wrote $OUT"
