# P04 (M1-07) report

Done. The recordings in `ui/tests/fixtures/` and `crates/runtime/tests/recordings.rs` are another
developer's work; neither was changed. No Rust file was touched by me. No new package. No screen
moved; none of the owner's files changed.

## Review fixes (`brief-p04-fix.md`, all 10 points)
1. Replay delivers the messages before the answer, no `setTimeout`. No page test broke.
2. `command_id` and `idempotency_key` keep their keys; only the values are masked.
3, 5. `retry` starts the new subscription before it tells; a throwing reader's error is re-raised
   with `queueMicrotask`, the other readers are told.
4. A change that `apply` refuses leaves the copy not current, `problem` "A change could not be
   applied: <reason>".
6. Two tests replace the expression: the rule over `src` and `tests` with comments ignored, and
   severity 2 for every `.ts`, `.tsx`, `.js` there outside the mock. Narrower than "every file": the
   config files at the root of `ui/` are already in `ignores` and are not asked about. Trial on disk:
   a two-line disable comment and an `eslint-suppressions.json` entry, both still reported.
7. Whole words; the plurals are spelled out (the old substring match took them). A capital first
   letter is skipped.
8. A directly called function's name is read; `sl`, `tp` added to `STOP`. Tree without a finding.
9, 10. PAGES.md rows and comments as written.

Red first: the 4 new tests of points 2, 4, 5 failed before the change. The retry test (point 3) did
not fail then, because the old order happened to close too; its break trial catches the reversal.
The lint tests of points 6 to 8 were not run red before the change. Break trials: 15 in memory
(`p04-mutate/fix-trials.mjs`), 0 survived, plus the trial on disk above.

## Gates, on COPY
- `npm run check`: typecheck, lint (max-warnings 0), knip, Vitest 141 files / 1315 tests passed.
- `CI=1 playwright test`, whole set, headless, port 5397: 238 passed (6.3 min). One of them is
  `test.fail` on purpose (below); the list reporter marks it with a cross.
- `node scripts/check-spec.mjs`: PASS.
- Not run: `cargo xtask check` (no Rust change).

## Files (SHA-256)
| File | SHA-256 |
|---|---|
| ui/src/data/topics.ts (new) | b66045a668e195f60bceb15d1308cadb17ff2d8dea3b81bd8e9decce2e98d534 |
| ui/src/data/topics.test.ts (new) | c8300de925f70813ae9c4ab61fc4a1d3b65b087ebb1a5c8a05ecc4e73d75ab4e |
| ui/eslint.engine-logic.config.js (new) | 58fa1524dc0fc5213e6cbe51a9849e8981700bd487e59e58c8e889f79894911e |
| ui/eslint.config.js (changed) | 97b9edaeb513f843d44bc7751636c82017e88fbe8d3b9f3a2734d8918e04e458 |
| ui/src/engineLogic.test.ts (new) | 10a2f01a8cc70d1114a4465f5eb8da06773a156dbc7af60f4f40fb21299ec182 |
| ui/tests/replay/replay.ts (new) | 7b199b657a5148ce531f23fdb4515917615dbc6cca7a9f5e617d5edeac9cb849 |
| ui/tests/replay/engine.ts (new) | 9fa9b0c65aac7a39136d36c82e8416fa518604a633a0be152772cf7c6fbd5524 |
| ui/src/replay.test.ts (new) | d21f5ec4d3771ed7cd89bdc835dabbd5907b328a986a84d7efadbf684b08fc9c |
| ui/tests/replay.spec.ts (new) | b314fc4b8966cde078a35e14aac691bd9f4e61d1026f4e2125c9c63f67dfcd2c |
| docs/ui/PAGES.md (changed) | 7a20d4dd9381f1b87111199978eec2c7edac07e2d24a2e740188fc419bb2367e |

`ui/pw.local.config.ts` (port 5397) was temporary and is removed, with dist and test-results.

## What was built
- **One copy per topic and key** (`topicCopies`): `{data, current, problem}`; `get`, `subscribe`,
  `retry`; fits `useSyncExternalStore`. It sits on `bridge.subscribe`, which already checks `seq` and
  sends the one resync. A change is applied only to a current copy. The last reader ends the
  subscription and empties the copy. After a failed connection, `retry()` opens a new one.
- **Provider** (`tests/replay`): puts Tauri's internals into the page, so the page runs its own
  `bridge.ts` unchanged. Commands in recorded order, each once; reads and transport calls from the
  stretch between two commands, as often as asked; only `command_id` and `idempotency_key` ignored.
  A call with no recording is rejected, listed, and fails the test at its end. `loseChange: n` drops
  one delta (a transport fault).
- **Lint** `engine/no-logic`: everywhere under `ui/` but `src/engine/**` and `src/mock/**`.
- **PAGES.md**: 18 gap rows for CR-107 to 111, 113, 120 to 125, 129 to 134; the opening corrected.

## Tests
- topics.test.ts: snapshot and changes by seq; second reader, same copy, no second subscription; keys;
  last reader ends it; same function twice, leaving twice; reader comes back (nothing of the old
  subscription, a change before the snapshot not applied); lost, doubled, out-of-order change and
  changes during the resync: stale, one resync, nothing applied until the snapshot; failure,
  refusal, unreadable message, retry.
- engineLogic.test.ts (T-UI-056): planted code of each of the five kinds fails; paths covered; mock
  exempt; 19 display expressions pass; no file switches the rule off by comment.
- replay.test.ts (T-UI-057): what is answered and what is not; command order; form of a recording,
  refused at load; every file in fixtures is a recording and named by a test; the provider imports
  only Playwright, Node and itself (seven planted imports are seen).
- replay.spec.ts: the built page reads, saves and hears APPLIED from the replay; an unrecorded call is
  shown on the page; a test that leaves one behind fails (`test.fail`). Its exchanges are written in
  the test and marked as TEST MESSAGES.
- replay.spec.ts over the engine's recordings:
  - config-apply: 14, save 15 APPLIED (version 2), save 16 APPLIED (version 3). The engine's version
    at opening is not shown by the page (its "Saved v41" chip is the mock's), so only the versions
    of the two saves are asserted.
  - config-apply, first change lost: the page shows 15 as not known to be saved (after its 10 s
    wait) with the value it read; save 16 shows the gap by `seq`, exactly one resync goes out, the
    page shows 16 as read and calls neither save saved. 23 s of real waiting.
  - config-rejected: the page's own limit check does not stop 2; the engine's refusal is shown with
    its problem text and code, and 14 stays.
  - config-refused: the page cannot ask either call by itself, and a built page does not hand out
    `bridge.ts`. Both are made in the page on the Tauri transport under the bridge; the test asserts
    the two messages and that the page claims no success. The page renders neither message, and
    this does not exercise the bridge's own handling of a refusal (bridge.test.ts does).
  Two break trials each, the page built with one change made in memory: 8 of 8 caught.

## Break trials
77 one-change mutations of topics.ts, replay.ts and the lint rule, made in memory (vite plugin and a
Node load hook under `../p04-mutate/`, no file written). First run: 9 survived; tests added or
redundant code removed; final run 0 survived. Not mutated by script: `tests/replay/engine.ts` (the
shim); only its teardown is pinned, by the `test.fail` case. Its unsubscribe branch runs in no test.
The replay provider and the lint were written together with their tests, without a red run first;
topics.test.ts and nothing else was seen to fail before the code.

## Open
1. (closed: the scenario tests are written.)
2. `topicCopies` has no reader in the app yet. The Config page still follows `config` through
   `configEngine.watch` and its own store. The desktop bridge holds one subscription per window, so a
   second reader of `config` through `topicCopies` beside it would silently end the first. Whoever
   adds a reader (M1-81) moves `useKeep` onto the copy.
3. 19 §5's heartbeat and "stale after 5 s" are not built: the engine sends none. M1-70 needs it.
4. A replayed answer carries the recorded `command_id`, not the page's. A screen that matches a
   command to an event by id would need the recorder to use ids the page can make.
5. The lint was not run over the owner's unfinished spreads files: COPY does not hold them
   (`book.ts`, `history.ts`, `session.ts`, the records panels). `npm run lint` may find something
   there when they are merged; it must not be switched off without a decision.
6. (closed: CR-112 has its row now, point 9.)

## What the lint cannot tell
It reads words and operators, not meaning. It does not see: renamed values (`a * b`), sums and
differences (P&L totals), equality tests, `Math.min/max` choices, logic split over variables, values
read by a computed key, indicator arithmetic, rule trees walked by a `switch`, a function whose
name begins with a capital, or anything in a file outside `src` and `tests`. It may refuse honest display code that multiplies a price by a
quantity; that is meant: the engine says the figure.

## Logic in screens today, outside the mock (not moved, not changed; the lint passes over all of it)
All under `ui/src/features/`:
- trade-story/logic/stats.ts:21-61, P&L totals, win rate, average, streak, equity curve (CR-129)
- trade-story/logic/format.ts:6, return on premium from entry and exit
- positions/parts/PositionRowView.tsx:41, target percent over average cost
- manual/logic/targetShown.ts:9, target percent from price
- manual/parts/SizeFields.tsx:17, share of capital used
- manual/orderSteps.ts:56-57, 78, whether price or quantity moved since review (a send guard)
- dashboard/logic/verdict.ts:25, "safe to trade" verdict (CR-129)
- dashboard/logic/today.ts:15, 20-22, sum of today's P&L and share of the daily loss limit (CR-128)
- dashboard/logic/flowSummary.ts:14-16, net premium and a BULLISH/BEARISH bias
- dashboard/panels/InstrumentPanel.tsx:29, day change percent
- portfolio/logic/statsText.ts:14, loss rate
- spreads/logic/confirm.ts:7-8, whether the reviewed spread moved (a send guard)

## Readings taken
- "Commands each once, reads as often as asked" (agreed format).
- The lint's two marks (words on the sides of a calculation, function names) are my design.
- A topic copy is emptied when its last reader leaves, so nothing old is ever shown as current.
