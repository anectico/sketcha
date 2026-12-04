#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
PROFILE=release; FLAG=--release
[[ "${1:-}" == "--dev" ]] && PROFILE=debug && FLAG=
cargo build --target wasm32-unknown-unknown $FLAG
BINDGEN=./.tools/bin/wasm-bindgen
[[ -x "$BINDGEN" ]] || BINDGEN=wasm-bindgen
rm -rf web/pkg
"$BINDGEN" --target web --no-typescript --out-dir web/pkg \
  "target/wasm32-unknown-unknown/$PROFILE/ex-concept.wasm"
WASM=web/pkg/ex-concept_bg.wasm
if [[ "$PROFILE" == release ]]; then
  OPT=./.tools/bin/wasm-opt
  [[ -x "$OPT" ]] || OPT=$(command -v wasm-opt || true)
  if [[ -n "$OPT" ]]; then
    "$OPT" -O3 --strip-debug --strip-producers -o "$WASM.opt" "$WASM"
    mv "$WASM.opt" "$WASM"
  else
    echo "note: install wasm-opt (cargo install wasm-opt --root .tools) for a smaller build"
  fi
fi
write_offline_manifest() {
  local files build
  files=$(cd web && find . -type f ! -name sw.js ! -name _headers ! -name index.html ! -name og-image.png ! -name .DS_Store ! -path ./pkg/build.js | sed 's|^\./||' | sort)
  build=$(cd web && cat $files | shasum -a 256 | cut -c1-16)
  {
    printf 'self.BUILD = "%s";\nself.BUILD_FILES = [\n' "$build"
    printf '  "%s",\n' $files
    printf '];\n'
  } > web/pkg/build.js
}
write_offline_manifest

RAW=$(wc -c < "$WASM")
GZ=$(gzip -9 -c "$WASM" | wc -c)
awk -v raw="$RAW" -v gz="$GZ" 'BEGIN { printf "wasm: %.1f MB raw, %.1f MB gzipped (what users download from a typical host)\n", raw / 1048576, gz / 1048576 }'
