# P04 (M1-07) report

Done, except the recordings: the Rust recorder is another developer's, and `ui/tests/fixtures/` does not
exist yet. No Rust file was touched. No new package. No screen moved; none of the owner's files changed.

## Gates, on COPY
- `npm run check`: typecheck, lint (max-warnings 0), knip, Vitest 141 files / 1308 tests passed.
- `CI=1 playwright test`, whole set, headless, port 5397: 234 passed (6.1 min). One of them is
  `test.fail` on purpose (below); the list reporter marks it with a cross.
- `node scripts/check-spec.mjs`: PASS.
- Not run: `cargo xtask check` (no Rust change).

## Files (SHA-256)
| File | SHA-256 |
|---|---|
| ui/src/data/topics.ts (new) | c432f2c7012b3006bb0e86495b3052b9693036683fb1d6fae1eef04baec44598 |
| ui/src/data/topics.test.ts (new) | 206bccb3b3953d49a4c0555448fc5609ffdb80ac98d0acfc48e4f442d72a291c |
| ui/eslint.engine-logic.config.js (new) | 75a273594359bd4fa109ad6248f23b267fe5d9abf2f5f975fb9ce495bda33a35 |
| ui/eslint.config.js (changed) | 97b9edaeb513f843d44bc7751636c82017e88fbe8d3b9f3a2734d8918e04e458 |
| ui/src/engineLogic.test.ts (new) | acfe567871bd3846e884efc52b3189cd8372aff7a2c9bb8b457b91366b72c53c |
| ui/tests/replay/replay.ts (new) | dae0c1c7e1b4689a821d1b94c851713cb2a5b925835d982dc3fe674ed438c4b1 |
| ui/tests/replay/engine.ts (new) | 146baa365b064799fb5b8d6c0391ca00e3ab1c113af7b08f0a0abced0ddd3e72 |
| ui/src/replay.test.ts (new) | 251412582a3e9c08e84500322e9dda649ca7998eff341db5e62176510a70734a |
| ui/tests/replay.spec.ts (new) | feb95075fd2bf949e3d5f67b55b0456cbef4d7b00009b964e88cbd957b85b501 |
| docs/ui/PAGES.md (changed) | 9a6ce02bfc29cec36c3096372ab9091f9021207807a4ecac14b50730d7893d7b |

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

## Break trials
77 one-change mutations of topics.ts, replay.ts and the lint rule, made in memory (vite plugin and a
Node load hook under `../p04-mutate/`, no file written). First run: 9 survived; tests added or
redundant code removed; final run 0 survived. Not mutated by script: `tests/replay/engine.ts` (the
shim); only its teardown is pinned, by the `test.fail` case. Its unsubscribe branch runs in no test.
The replay provider and the lint were written together with their tests, without a red run first;
topics.test.ts and nothing else was seen to fail before the code.

## Open
1. **Scenario tests over the recordings** (config-apply, with `loseChange` for the gap;
   config-rejected; config-refused) are not written: there are no files. When the files arrive,
   `replay.test.ts` is red until a test names each. They belong in the same merge.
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
6. CR-112 (top bar) is not among the rows I was given (it is Part B), so it has no new gap row.

## What the lint cannot tell
It reads words and operators, not meaning. It does not see: renamed values (`a * b`), sums and
differences (P&L totals), equality tests, `Math.min/max` choices, logic split over variables, values
read by a computed key, indicator arithmetic, rule trees walked by a `switch`, or a disable comment
in a file outside `src` and `tests`. It may refuse honest display code that multiplies a price by a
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
