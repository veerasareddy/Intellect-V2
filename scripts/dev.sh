#!/usr/bin/env bash
# Starts the Intellect V2 UI on the in-browser mock engine at http://127.0.0.1:5373
# Uses the private Node runtime in .tools/node when present, otherwise Node 22 on PATH.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
[ -x "$ROOT/.tools/node/bin/node" ] && export PATH="$ROOT/.tools/node/bin:$PATH"
cd "$ROOT/ui"
[ -d node_modules ] || npm ci
echo "Intellect V2 UI → http://127.0.0.1:5373/login  (any username / password, Paper)"
exec npx vite
