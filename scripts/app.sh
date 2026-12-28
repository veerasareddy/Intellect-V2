#!/usr/bin/env bash
# Builds the pages and the engine from this folder and starts the app. Its data stays apart from that of an
# installed Intellect: in ~/.intellect-v2-tools/app-data. What is given to it goes on to the app.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TOOLS="${INTELLECT_TOOLS:-$HOME/.intellect-v2-tools}"
export PATH="$TOOLS/node/bin:$HOME/.cargo/bin:$PATH"
for needed in node cargo; do
  command -v "$needed" >/dev/null || { echo "$needed is missing. Run ./scripts/setup.sh first." >&2; exit 1; }
done
[ -d "$ROOT/ui/node_modules" ] || { echo "Run ./scripts/setup.sh first." >&2; exit 1; }
cd "$ROOT/ui"
npm run build
cd "$ROOT"
data="$TOOLS/app-data"
mkdir -p "$data"
# The feature compiles the built pages in; without it the window wants the server of dev.sh.
exec cargo run --locked -p desktop --bin intellect-v2 --features tauri/custom-protocol -- --data-dir "$data" "$@"
