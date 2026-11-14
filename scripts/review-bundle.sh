#!/usr/bin/env bash
# Builds a clean review bundle from version control (REQ-REL-014).
# git archive includes only tracked files, so node_modules, .git, .tools, build output,
# test results, caches and OS metadata can never enter the bundle.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
if ! git diff --quiet || ! git diff --cached --quiet; then
  echo "Working tree has uncommitted changes; commit first so the bundle matches a commit." >&2
  exit 1
fi
rev="$(git rev-parse --short HEAD)"
mkdir -p review-bundles   # inside the project, git-ignored; nothing is written outside it
out="${1:-review-bundles/Intellect-V2-review-${rev}.zip}"
git archive --format=zip --prefix="Intellect-V2-${rev}/" -o "$out" HEAD
echo "Wrote $out ($(unzip -l "$out" | tail -1 | awk '{print $2}') files) from commit ${rev}"
echo "Reviewer steps: npm ci (ui, ui-v1) on the target OS; node scripts/check-spec.mjs;"
echo "  ui: npx tsc -b --noEmit, npx eslint ., npx vitest run, npx playwright test"
echo "  ui-v1: npx tsc --noEmit -p ., npx playwright test"
