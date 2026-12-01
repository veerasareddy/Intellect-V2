#!/usr/bin/env bash
# Packs the project for review: only the files that belong to it. It leaves out node_modules, the private Node tools,
# build and test output, editor files and .git. It packs the working folder as it is now (committed or not), and
# writes the zip NEXT TO the project folder, never inside it, so the zip can never pack itself.
#   ./scripts/review-zip.sh                 -> ../Intellect-V2-review-YYYYMMDD-HHMM.zip
#   ./scripts/review-zip.sh /path/to/x.zip  -> that file
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
out="${1:-$ROOT/../Intellect-V2-review-$(date +%Y%m%d-%H%M).zip}"
list="$(mktemp)"
trap 'rm -f "$list"' EXIT
# tracked and new-but-not-ignored files, minus any tracked file already deleted from the folder
git ls-files -co --exclude-standard --deduplicate | while IFS= read -r f; do [ -f "$f" ] && printf '%s\n' "$f"; done > "$list"
rm -f "$out"
zip -q -@ "$out" < "$list"
echo "Packed $(wc -l < "$list" | tr -d ' ') files, $(du -h "$out" | cut -f1) → $(cd "$(dirname "$out")" && pwd)/$(basename "$out")"
