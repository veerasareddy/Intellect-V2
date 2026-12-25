# Handover: Milestone 1, round 1

For the session of Claude Code that goes on with Intellect V2 on another computer. Root `CLAUDE.md`
comes first and wins over this file. This file stands only on the branch `handover-2026-12-24`;
delete the branch when its content has been taken over.

The repository is public. So facts about the owner, his brokers, his accounts and his other programs
are not here. They are in a private folder, `Intellect-V2-handover`, that he carries over himself. Ask
him for it first, read it, and save what it holds under `memory/` into your own memory.

## 1. State

M0 is done (D-65). M1 is the active milestone (D-67): `docs/proposals/2026-12-24-m1-task-list.md`, 61
packages in 16 rounds, at most four developers at a time. Round 1 is almost through. On `main` since the list was
approved: ADR-0048 (D-68, D-69), the Manual page's one press for one order, P00 the gates of M1, P04 the data
layer of the screens (M1-07), the file export of M1-86, the market types and the typed settings (M1-02, M1-105),
ADR-0049 (D-70), what a recorded day holds, and the trading types (M1-03, pull request 71). The contract types of the market
side (M1-05) are pull request 72. `gh pr list` shows what is open.

| Package | Branch | Report |
|---|---|---|
| P01 owner and session (M1-01): reviewed, two faults corrected, joined with M1-03 and M1-05; the whole gate is green on commit 74caba1. It merges together with P08 | `m1-p01-owner-and-session` | `handover/p01-report.md` |
| P02: M1-02, M1-105 merged; M1-05 is pull request 72 | `m1-p02-market-types` | `handover/p02-report.md` |
| P03: M1-03 merged; M1-06 is in work. `types/system.rs` is whole, `types/trading.rs` in part | `m1-p03-trading-types` | `handover/p03-report.md` |
| P08 the sign-in screens (M1-69, 87, 88) | not begun, or `m1-p08-sign-in-screens` | `handover/brief-p08.md` |
| P05: instruments, calendars and fees (M1-08) are written and tested, but not reviewed. `cargo deny` refuses `chrono` and `chrono-tz`, which nobody maintains any more. ADR-0050 puts `jiff` in their place; after the freeze about 15 lines change. M1-09 and M1-21 are not begun | `m1-p05-registry` | `handover/p05-report.md`, `handover/brief-p05.md`, `handover/facts-p05.md` |
| P06 the calculations (M1-10, 11, 12) | not begun, or `m1-p06-indicators` | `handover/brief-p06.md` |
| The owner's own unfinished Spreads page | `owner-spreads-page` | none; it is his. Do not merge or change it unasked |

A commit that begins with "Unfinished" is a safety copy: not reviewed, not gated, never merged as it is. Each
report says what is done, what ran, what is open and the next step. The paths under `/private/tmp` in the
reports and briefs are folders on the old computer: take the branch instead.

**The contract types of P02 and P03** stand in `crates/api/src/types/`: `market` and `studio` (P02), `trading` and `system`
(P03), and the helpers in `text.rs`. Each file ends with its own `declarations()`; `contract.rs` only strings them together,
in that order. Sonnet reads them as second reader.

**Order of the merges:** M1-05, ADR-0050 after the owner's word, M1-08, M1-06, and P01 together with P08.

## 2. A new computer

1. Git; Node 22; Rust through `rustup`, which reads the version from `rust-toolchain.toml`; the GitHub CLI, in
   which **the owner** signs in himself. On Linux also the packages that `.github/workflows/ci.yml` installs.
2. Clone the repository, `npm ci` in `ui/`, then `cargo xtask check` and `node scripts/check-spec.mjs`. Both
   must be green on `main` before anything else starts.
3. The first build fetches the crates of the lock file; after that everything can run offline. P01 also needs
   `keyring` 3.6.3 with its features, and P05 needs `chrono-tz` (both approved, R1 of the list).

## 3. How the work runs

- **Lean review.** One developer for each package (Opus for "O", Sonnet for "S"), in a plain copy of the
  tree outside the repository, with `handover/developer-rules.md`. The lead reads the change, runs the
  gates on the exact tree in an empty folder, and makes break trials of his own. Then one independent
  reviewer who did not write it. P02 and P03 have a second reader for their contract types (Sonnet).
- **Fable reviews everything once at the end,** at the latest before the first order with real money (D-63).
- **The lead decides** engineering questions and details of the specification, and records them. The owner
  decides: the freeze word for changed specification text, every risk figure, credentials, Go Live, live
  approval of a strategy, and facts that only he knows (D-54).
- **Pull requests:** draft first; the body has "Review checklist (REQ-TEST-011)" and "Gates that ran", and what did
  not run is said exactly. Merge commits, branches are kept. Required on GitHub: spec, and rust, ui and
  installer on Linux and Windows. A missing macOS result is disclosed (D-53); one that failed stops the merge.
- **Nothing appears on the owner's screen.** No test opens a window, a dialog or the computer's keychain. Browsers
  run headless. A check for the owner is one click or one yes-or-no question; the lead proves the rest from the
  app's own records.
- After a merge the owner's folder is brought to `main` without touching his unfinished files.

## 4. Agreements that stand in no document yet

For later rows of the M1 list:

| Row | Agreement |
|---|---|
| M1-05, M1-06 | A time that a page shows is an ISO text with the offset of the exchange's zone. A `…_ts_ns` stands only where 19 has it, and if the page shows that time, the ISO text stands beside it under the same name without `_ts_ns`. `Reauth` in `ops/session.rs` holds the password alone; TOTP comes with M2 |
| M1-09 | `adapters` may depend on `core` only, and SQLite stands only in `storage`. So `storage/recording` reads and writes a recorder file, `adapters/replay` plays its messages, and `runtime` joins the two |
| M1-17 | Writes the entry of `DUPLICATE_SIGNAL`. From D-70 on a reason code whose name the specification has already gets its entry from the task that builds its refusal path; no new freeze |
| M1-07 | `topicCopies` has no reader in the app yet. `ui` may hold one subscription per topic, so M1-81 moves the Config page onto it instead of adding a second one. The heartbeat of 19 §5 belongs to M1-70 |
| M1-08 | Writes the rounding to a price step in `core/contract` on `TickGrid` (T-MD-008, T-L-014) and the instrument table of 11 §1 in `market/registry`. Refuses a time zone that does not exist; `core` checks only the form of the name |
| M1-18, M1-39 | The events of the definitions (10 §3b) are registered by the first of the two that needs them, at the end of the numbers in `core/event` |
| M1-29 | The scenario harness stands in `crates/runtime/tests/` or in a test module: the gate lets `DurableCommand::after_durable_record` be named only there and in the trading core |
| M1-38 | `trades.target_pct` is empty under USER_MANAGED when TRG is off |
| M1-47 | The bridge of the shell works on one thread. When the system asks the person for the keychain and nobody answers, every other call of the page waits behind it: the status, the sign-out, later the kill switch. The review of P01 has shown it (`handover/proof-m1-47-slow-secret-store.rs.txt`, a test for `desktop/tests/contract.rs` that fails today). With a second thread, the check of the session and the work after it (`Engine::answer`) have to be one job of the core |
| M1-65 | On Linux a wallet that is locked may look like a missing item. Only read so far, never measured |
| M1-69, in P08 | A page subscribes anew after each sign-in: the sign-out ends its subscriptions. A page where nobody clicks does not learn that its session has ended |
| M1-103 | Writes the type of `owner.finish_setup` (T-API-178); no other row names it |
| M1-36 | Before it, 08 needs a row for a decrease whose confirmation comes when the fills have reached it already (10 changed to 7 while 7 have filled): nobody says FILLED then. In the types it is a fifth case at the end of `AckOutcome` |
| M1-52, M1-111 | The session of 12 hours is a constant of P01. It becomes the setting `owner.session_hours` here |
| M1-52 | `config.schema` has to tell the page for each setting its type, unit, choices, bounds, currency and zone; before that M1-81 can show nothing but whole numbers. The manifest is tested for double ids, for a placeholder in an id that nothing fills, and for a name in `PerItem` that is none |
| M1-53 | `ConfigOutcome` gets the id of its command, and the topic its delta IN_FORCE. The refusals of M0 in `runtime/config_authority.rs` are built from a typed `Reason` |
| M1-39 | Registers `TradeWindowCaptured` under the number 37, which is kept for it |
| M1-81 | The words of the Config page after a save that the engine refused |
| M1-86 | The import half is shown by hand on the three systems before M1 ends: no test can press the file dialog. The list of endings that an export may have gets `.html` when the owner's Spreads page is merged |
| M1-13, M1-14 | The figures of an option (`OptionFigures`) are filled by M1-13. The snapshot that the evaluator reads carries the values of the indicators, not the bars alone |
| M1-76 | The Dashboard still shows ES, NQ, IWM, TQQQ and GLD, and the brokers Tradier and Schwab. None is in scope (ADR-0023). The owner saw it on 2026-12-24 and wants them gone; if he asks for it sooner, the lists are in `ui/src/features/dashboard` (`logic/prices.ts`, `logic/candles.ts`, `panels/ChainPanel.tsx`, `panels/InstrumentPanel.tsx`, `panels/PricesPanel.tsx`) |
| Every screen task | Some screens still work out figures themselves; the list is at the end of `handover/p04-report.md`. The task that moves a page to the engine removes its entries. The two guards before sending an order stay |
| Before M2 | Where the at-the-money IV of 252 sessions is kept for the IV rank: 10 has no place. A rule for an emptied or damaged database file. A record for the crates of the TOTP code. The licences ISC and BSD-3-Clause of the spike's crates, which `deny.toml` does not allow |

**ADR-0050** (`jiff`, and ten small corrections of the text) is pull request 73, read and agreed. It waits for the owner's word; then
`handover/record-d71.py.txt` writes D-71 into the five texts (its argument is the question that he answered). **For the ADR after it**, collected so
far: 05 §5, a full stop at the end of the text of `SESSION_CLOSED`, together with `core/reason.rs`. A place in 19 for the entry prices of the
ticket (REQ-UI-017), for the owner's trend decision (REQ-SIG-015) and for the data quality of the option chain (bars and reason for each
contract, REQ-MD-022). 10 §3 says that a venue's id is written "as it arrived": an id in a report that changes no state waits for the order's
next record (M1-22). One report at expiry can end the lots of two trades, and `ExecutionConfirmed` has one `trade_id` (M1-26).
The ticket's AUTO quantity and its target in dollars (REQ-UI-017) have no field in 19, and the page may not work them out itself
(REQ-UI-056). The venue's status text beside WORKING (REQ-UI-048) is kept by no record; `OrderAcked` needs it with M2.

In the text of 08, ADR-0049 names two causes: `SUBMIT_UNANSWERED` (T-FSM-025) and `CHANGE_UNANSWERED` (T-FSM-232).

## 5. The next packages

A package starts only when all it needs is merged (§4 rule 2 of the list).

- The briefs of P05, P06 and P08 are written: `handover/brief-*.md`. The rules for every developer: `handover/developer-rules.md`.
- **Open fault, cause unknown:** on 2026-12-25 the self-check "a second export keeps the first" (M1-86, `desktop/src/self_check.rs`) failed
  once on Windows: `self-check-<pid> (1).json` did not arrive within 60 s, and the folder held only the first file. It passed in the other
  runs of that hour. The job shows `logs/intellect.log` since pull request 72. In it, a third "a download was refused" names the reason,
  "a download failed" means the web view, and neither means that the web view never asked. Find the cause before M1 ends (P12).
- **P08** comes first: the owner wants to see the sign-in in the app. It works on the branch of P01, which is joined and green, and merges
  together with it. **P06**, **P07**, M1-09 and M1-21 may start: M1-03 is merged.
- The question to Astra about the definitions of the indicators (M1-12) is unanswered; the row starts with the text as
  it is.

## 6. The broker tests (M1b)

They run beside M1 and outside this repository, on their own approved list
(`docs/proposals/2026-12-23-m1b-task-list.md`). Their folder and the facts about them are in the owner's private folder.
M1 cannot be signed without the four figures that they measure and the owner's hang limit (R12).

## 7. What waits for the owner

One at a time, each as one simple question. **Never recommend a risk figure.**

- Later in M1: the hang limit of the journal, 1 or 2 seconds (round 10); the risk settings (D-41, CR-66, CR-67); the rows
  CR-39, CR-43, CR-55, CR-58, CR-60.
- Before other people get the app: the questions of CR-139 and the signing certificates (D-42). On 2026-12-24 he asked how
  several users would get it. Answer given: each installs his own copy with his own password and broker; there is no
  central account and no super admin (REQ-G-002); for now only he installs it.
- He wants to test in the app and not in the browser. Give him a new installer when the sign-in (P01 with P08) is merged,
  with a short list of what he can try.
