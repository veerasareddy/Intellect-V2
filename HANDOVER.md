# Handover: Milestone 1, round 1

For the session of Claude Code that goes on with Intellect V2 on another computer. Root `CLAUDE.md`
comes first and wins over this file. This file stands only on the branch `handover-2026-12-24`;
delete the branch when its content has been taken over.

The repository is public. So facts about the owner, his brokers, his accounts and his other programs
are not here. They are in a private folder, `Intellect-V2-handover`, that he carries over himself. Ask
him for it first, read it, and save what it holds under `memory/` into your own memory.

## 1. State

M0 is done (D-65). M1 is the active milestone (D-67): `docs/proposals/2026-12-24-m1-task-list.md`, 61
packages in 16 rounds, at most four developers at a time. Round 1 is running. On `main` since the list was
approved: ADR-0048 (D-68, D-69), the Manual page's one press for one order, and P00, the gates of M1.

| Package | Branch | Report |
|---|---|---|
| P01 owner and session (M1-01) | `m1-p01-owner-and-session` | `handover/p01-report.md` |
| P02 market types, settings types, contract (M1-02, 105, 05) | `m1-p02-market-types` | `handover/p02-report.md` |
| P03 trading types, contract (M1-03, 06) | `m1-p03-trading-types` | `handover/p03-report.md` |
| P04 data layer of the screens (M1-07) | `m1-p04-data-layer` | `handover/p04-report.md` |
| ADR-0049, what a recorded day holds | `adr-0049-recorded-day` | the record itself |
| The owner's own unfinished Spreads page | `owner-spreads-page` | none; it is his. Do not merge or change it unasked |

A commit that begins with "Unfinished" is a safety copy: not reviewed, not gated, never merged as it is. Each
report says what is done, what ran, what is open and the next step. The paths under `/private/tmp` in the
reports are folders on the old computer: take the branch instead.

**Joining P01, P02 and P03.** The three share files, and Git knows their common states: the commits that begin
with "Joint" are the ancestors. Merge P02 into P03 first; only `crates/adapters/src/lib.rs` needs a hand (each side
adds one line). In `core/reason.rs` the registry of P03 is the final one, and the block of seven owner codes that
P01 added falls away. After every join: `cargo xtask gen-contract`, then
`cargo test -p runtime --test recordings -- --ignored`, because each recording holds the version of the
contract.

**Order of the merges:** P02 and P03 (the second joins the shared files), then P01 together with P08. P04 does not
wait for them.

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
| M1-05, M1-06 | Sonnet reads the contract types as second reader before the merge |
| M1-07 | `topicCopies` has no reader in the app yet. `ui` may hold one subscription per topic, so M1-81 moves the Config page onto it instead of adding a second one. The heartbeat of 19 §5 belongs to M1-70 |
| M1-08 | Writes the rounding to a price step in `core/contract` on `TickGrid` (T-MD-008, T-L-014) and the instrument table of 11 §1 in `market/registry`. Refuses a time zone that does not exist; `core` checks only the form of the name |
| M1-09 | The sample day has the format of 10 §9 as ADR-0049 writes it, so it needs the owner's freeze of that record |
| M1-18, M1-39 | The events of the definitions (10 §3b) are registered by the first of the two that needs them, at the end of the numbers in `core/event` |
| M1-29 | The scenario harness stands in `crates/runtime/tests/` or in a test module: the gate lets `DurableCommand::after_durable_record` be named only there and in the trading core |
| M1-38 | `trades.target_pct` is empty under USER_MANAGED when TRG is off |
| M1-52, M1-111 | The session of 12 hours is a constant of P01. It becomes the setting `owner.session_hours` here |
| M1-76 | The Dashboard still shows ES, NQ, IWM, TQQQ and GLD, and the brokers Tradier and Schwab. None is in scope (ADR-0023). The owner saw it on 2026-12-24 and wants them gone; if he asks for it sooner, the lists are in `ui/src/features/dashboard` (`logic/prices.ts`, `logic/candles.ts`, `panels/ChainPanel.tsx`, `panels/InstrumentPanel.tsx`, `panels/PricesPanel.tsx`) |
| Every screen task | Some screens still work out figures themselves; the list is at the end of `handover/p04-report.md`. The task that moves a page to the engine removes its entries. The two guards before sending an order stay |
| Before M2 | Where the at-the-money IV of 252 sessions is kept for the IV rank: 10 has no place. A rule for an emptied or damaged database file. A record for the crates of the TOTP code. The licences ISC and BSD-3-Clause of the spike's crates, which `deny.toml` does not allow |

In the text of 08, ADR-0049 names two causes: `SUBMIT_UNANSWERED` (T-FSM-025) and `CHANGE_UNANSWERED` (T-FSM-232).

## 5. The next packages

A package starts only when all it needs is merged (§4 rule 2 of the list).

- **P12, files in and out of the app window (M1-86, Sonnet) needs nothing and can start at once.** What was found out:
  in the app on macOS an export does nothing today, because the window has no download handler, and an address made
  by `URL.createObjectURL` is given back before the web view has read it. The way that fits the frozen text (21 §4, no
  new call of the bridge, no new crate): `on_download` of Tauri in a new `desktop/src/download.rs`. It accepts only
  `blob:` addresses of the app's own origin, writes into the Downloads folder of the system under a cleaned name, never
  over a file that exists, and refuses everything else. `ui/src/shared/download.ts` gives the address back later.
  The page may say "saved" only when it is known. Tauri gives the result to the shell and not to the page; if the page
  has to know it, that is a change of the contract and goes to the lead first. The proof is a new part of the self-check
  of the installed app on the three systems, with a folder under its own data directory: save a file, find it, compare
  its content. The import goes through the file input, whose dialog no test can press. On macOS the first write into
  Downloads may ask the owner for permission once.
- **P05** needs P02, P03 and the freeze of ADR-0049. **P06** needs P02, **P07** needs P03, **P08** needs P01 and P04.
- The question to Astra about the definitions of the indicators (M1-12) is unanswered; the row starts with the text as
  it is.

## 6. The broker tests (M1b)

They run beside M1 and outside this repository, on their own approved list
(`docs/proposals/2026-12-23-m1b-task-list.md`). Their folder and the facts about them are in the owner's private folder.
M1 cannot be signed without the four figures that they measure and the owner's hang limit (R12).

## 7. What waits for the owner

One at a time, each as one simple question. **Never recommend a risk figure.**

- The freeze word for ADR-0049, before P05 merges. In plain words: a recorded day also keeps the earlier price bars of
  each option, the last prices and the state of the connection, so that a replay sees exactly what the live engine saw. It
  costs about 36 MB a day.
- Later in M1: the hang limit of the journal, 1 or 2 seconds (round 10); the risk settings (D-41, CR-66, CR-67); the rows
  CR-39, CR-43, CR-55, CR-58, CR-60.
- Before other people get the app: the questions of CR-139 and the signing certificates (D-42). On 2026-12-24 he asked how
  several users would get it. Answer given: each installs his own copy with his own password and broker; there is no
  central account and no super admin (REQ-G-002); for now only he installs it.
- He wants to test in the app and not in the browser. Give him a new installer when the sign-in (P01 with P08) is merged,
  with a short list of what he can try.
