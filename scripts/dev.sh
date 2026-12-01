#!/usr/bin/env bash
# Starts the Intellect V2 UI on the in-browser mock engine at http://127.0.0.1:5373
# Uses the private Node 22 in ~/.intellect-v2-tools/node (outside the project) when present, otherwise Node 22 on PATH.
# Set INTELLECT_TOOLS to keep the tools somewhere else.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TOOLS="${INTELLECT_TOOLS:-$HOME/.intellect-v2-tools}"
[ -x "$TOOLS/node/bin/node" ] && export PATH="$TOOLS/node/bin:$PATH"
cd "$ROOT/ui"
[ -d node_modules ] || npm ci
echo "Intellect V2 UI → http://127.0.0.1:5373/login  (any username / password, Paper)"
exec npx vite
