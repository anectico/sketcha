#!/usr/bin/env bash
# Builds and serves the app at http://localhost:8080
set -euo pipefail
cd "$(dirname "$0")"
./build.sh "$@"
echo "Serving on http://localhost:8080"
exec python3 -m http.server 8080 --directory web
