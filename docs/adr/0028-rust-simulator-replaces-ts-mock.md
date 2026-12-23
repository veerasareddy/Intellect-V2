# ADR-0028 — The Rust simulator serves the UI; the TypeScript mock engine is retired

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-06).
**Supersedes:** ADR-0008 (mock engine in a Web Worker), the MOCK requirements, ADR-0022
decision 6 and the parts of its addenda that describe the mock engine's runtime.

## Context
`ui/src/engine` and `ui/src/mock` are 19,230 lines, 47% of the UI source. They hold a ledger,
protection, shields and a rule evaluator with its own golden tests. Once the Rust evaluator exists
there would be two engines in two languages, free to drift. That is the V1 failure "scanner,
strategy and validation disagree".

## Decision
1. **Frozen now.** No new rule, sizing, ledger, protection or fill logic is added under `ui/`.
   The existing mock stays only so the approved screens keep running until step 2.
2. **Replaced at the vertical slice.** When the Rust engine with `sim` and `replay` serves a
   screen, that screen moves to the generated contract and its mock code is deleted. When the
   last screen has moved, `ui/src/engine` and `ui/src/mock` are gone.
3. **Browser tests use recorded fixtures.** Query results and event streams are recorded from the
   Rust engine and replayed by a provider that holds no logic (REQ-UI-057).
4. **A lint** fails on rule evaluation, sizing, ledger, protection or fill logic under `ui/`
   (REQ-UI-056).
5. **Preview and the session player** run on the Rust replay engine (REQ-STU-006, REQ-UI-046).
   There is no Preview stub.

## Consequences
- The UI will be out of step with this specification (it still names four brokers and six
  instruments, and shows plan-driven sizing) until each screen moves. The gaps are listed in
  `docs/ui/PAGES.md` and are tasks of the milestone that moves the screen.
- `scripts/gen-manifest.mjs` exists only to feed the mock and is deleted with it.
- UI work is done by the UI owner (root `CLAUDE.md`); nobody edits the mock's rules meanwhile.

## Alternative not taken
Keep the mock as display fixtures with all rule logic removed. It needs the same deletion work
and leaves a second data path to maintain.
