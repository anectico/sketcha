#!/usr/bin/env bash
# Builds the wasm bundle into web/pkg. Usage: ./build.sh [--dev]
set -euo pipefail
cd "$(dirname "$0")"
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
    "$OPT" -Oz --strip-debug --strip-producers -o "$WASM.opt" "$WASM" && mv "$WASM.opt" "$WASM"
  else
    echo "note: install wasm-opt (cargo install wasm-opt --root .tools) for a smaller build"
  fi
fi
RAW=$(wc -c < "$WASM")
GZ=$(gzip -9 -c "$WASM" | wc -c)
printf "wasm: %.1f MB raw, %.1f MB gzipped (what users download from a typical host)\n" \
  "$(echo "$RAW/1048576" | bc -l)" "$(echo "$GZ/1048576" | bc -l)"
