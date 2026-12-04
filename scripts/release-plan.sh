#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

APP_PATHS=(src assets macos Cargo.toml Cargo.lock rust-toolchain.toml)

line=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
line=${line%.*}
last_tag=$(git tag --list 'v*' --sort=-v:refname | head -1)
last=${last_tag#v}

if [[ -z "$last_tag" ]]; then
  version="$line.0"
  changed=true
else
  last_line=${last%.*}
  last_patch=${last##*.}
  if [[ "$line" != "$last_line" && "$(printf '%s\n%s\n' "$line" "$last_line" | sort -V | tail -1)" == "$line" ]]; then
    version="$line.0"
  else
    version="$last_line.$((last_patch + 1))"
  fi
  if git diff --quiet "$last_tag" HEAD -- "${APP_PATHS[@]}"; then
    changed=false
  else
    changed=true
  fi
fi

echo "version=$version"
echo "changed=$changed"
echo "previous=${last_tag:-none}"
