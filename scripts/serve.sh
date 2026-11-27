#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/build.sh "$@"
echo "Serving on http://localhost:8080"
exec python3 -m http.server 8080 --directory web
