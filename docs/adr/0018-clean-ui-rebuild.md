# ADR-0018 — Rebuild the UI code clean; the look and every feature stay

**Status:** Accepted — owner instruction, 2026-11-15: "yes rebuild, same UI pages, config, all
features, clean, zero mess". It supersedes item 1 of ADR-0013 (the V1 frontend code copied into `ui/`).
Items 2 to 4 of ADR-0013 (page set, safety rules, the move from adapter to `/v1`) still apply.

## Context
The copy of V1's frontend works and looks right, and it carries V1's structure: `ConfigPage.tsx`
is 12,082 lines, one stylesheet is 11,712 lines, about 4,970 inline style objects, 242 uses of
`any`, and pages that call `fetch` directly (REQ-MOCK-002 forbids that). The reason for V2 is
clean, strict, fast code. A UI that is hard to change defeats that.

## Decision
1. The copied UI is frozen as a separate reference copy. Nobody edits it. It runs on its own port
   and is the visual and behaviour reference.
2. A new `ui/` is built page by page with the same look, the same pages and every feature
   (the feature list is `docs/spec/29-parity-register.md` plus 28 §1).
3. Clean code is enforced by tools, not discipline. `npm run check` and CI fail on: `any`,
   non-null assertions, inline `style`, files over 300 lines, functions over 60 lines, complexity
   over 12, `fetch` / `WebSocket` outside `src/data`, imports that break the layer rules,
   unused exports and dependencies. The rules are in `ui/eslint.config.js`.
4. New code has zero violations. The carried-over mock engine and mock adapter
   (`ui/src/engine`, `ui/src/mock`) are the contract the Rust engine replaces, so their existing
   violations are recorded in `ui/eslint-suppressions.json`. That file may only shrink.
5. A page is done only when: its features are all present, the screenshot diff against the
   reference page is within tolerance, its tests pass, and all gates are green.
6. The reference copy is deleted when the last page is done.

## Outcome (2026-12-01)
Every page was rebuilt and reviewed, and the reference copy (item 1) and its port were deleted on the owner's instruction (item 6). The repository now holds only the clean `ui/` and the specification. Items 2 to 5 stand as written.
## Consequences
- The UI is rebuilt, not refactored, so each page has a short window where the reference and the
  new page differ in code but not in looks.
- Port 5373 serves the clean UI. Engine port 8710 is unchanged.
