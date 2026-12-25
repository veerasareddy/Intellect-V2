# ADR-0037 — Corrections and accepted decisions after the comparison with V1

> **Amended by ADR-0040 on 2026-12-24** (owner decision D-50): the text of ten rows of section B is written there: CR-30, CR-34, CR-45, CR-56, CR-57, CR-59, CR-92, CR-93, CR-95 and CR-96. The owner renewed the freeze with that record the same day (D-61). Of the rows due before the M1 task list, CR-36, CR-37, CR-38, CR-44, CR-46, CR-81, CR-84 and CR-91 stay in section B; ADR-0040 says what each waits for. Where the two differ, the later record wins.
> **Amended by ADR-0041 on 2026-12-24** (owner decision D-50): the text of four more rows of section B is written there: CR-37, CR-38, CR-44 and CR-91. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.
> **Amended by ADR-0042 on 2026-12-24** (owner decisions D-58 and D-54): the text of CR-64, a row of section B, is written there, with CR-31, CR-62, CR-63 and CR-65, which section C lists as open and the owner has decided since. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.
> **Amended by ADR-0044 on 2026-12-24**: the text of CR-46, a row of section B, is written there. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.
> **Amended by ADR-0045 on 2026-12-24**: the text of CR-76, CR-81 (its milestone) and CR-84, rows of section B, is written there. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.
> **Amended by ADR-0047 on 2026-12-24**: one sentence of its consequences: the alerts inside the app come with M1. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-50 ("Apply as recommended", 2026-12-24), for the 44 rows
of `docs/proposals/2026-12-24-v1-comparison-register.md` that are not marked OWNER and for its
twelve corrections of text. **The owner renewed the freeze on 2026-12-24 by typing
`DESIGN_FROZEN`, after the review of this record, in answer to a question that named its three
reworded requirements (decision D-51).**
**Changes the wording of three requirements:** REQ-RSK-007 and REQ-RSK-004 (W-05), REQ-ALR-006
(CR-83). No requirement is added or retired.
**Amends:** the M1b task list approved by D-48 (one capability row and four measurements).
**Amends later, when their text is written (section B):** ADR-0030 and ADR-0031 (CR-91),
REQ-ACC-013 (CR-44), REQ-ALR-003 (CR-90), REQ-MD-007 (CR-30), REQ-SPR-005 (CR-89), REQ-UI-041
(CR-49), REQ-UI-049 and the entry gate of M1 (CR-95); CR-59 adds a requirement.

## Context
The owner asked whether V2 misses anything major that V1 has, and stated his goals for V2. Three
checks followed: the goals against the frozen text, the 144 features of the parity register
against the frozen text, and one read-only look into V1's source code and default settings,
allowed once by decision D-49. V1 is not a test oracle (ADR-0026): what V1 does is the reason a
question was asked, never the answer.

The result is a change register of 67 rows (CR-30 … CR-96) and twelve corrections of text
(W-01 … W-12). Nothing in it calls for a different architecture. The gaps are rules for the
moment a step fails, rules for the broker connection, checks before an entry, conditions the
rule builder lacks, the wealth ladder rule, and administration. No row blocks M0.

Another model (Claude Opus 5.6) read the register three times against the specification text.
Its first read found four blockers in the draft, among them a rule that could have placed two
sells on one position. All its findings are worked in (register, §15).

The owner accepted the rows that are not marked OWNER, and the corrections of text, as
recommended (D-50). The 23 rows marked OWNER need the owner's own answer and stay open.

## Decision

### A. Applied with this record

The owner renewed the freeze with this record on 2026-12-24 (D-51), so the text of this
section binds.

| Row | What changed | Where |
|---|---|---|
| W-01 | The phrase "an automated lane is sized" is gone: the automated spread lane is not in V2.0 (ADR-0035) | 07 §4, 08 (T-FSM-125) |
| W-02 | A spread's result counts toward the plan chosen in the ticket, as REQ-SPR-010 says | 28 §2 |
| W-03 | One list of the commands that need re-authentication, in 21 §5; 19 §1 points to it. The list now holds both `studio.restore` and enabling automatic buyback, and it names `config.rollback` beside `config.apply` (section E) | 21 §5, 19 §1 |
| W-04 | Scenario 34 states that automatic buyback is enabled | 26 §3 |
| W-05 | **REQ-RSK-007** names its exception: a manual quantity is checked against every rail except the per-trade risk budget, which sizes automated entries only. 30 §6 already said so. **REQ-RSK-004** and two sentences that said "every rail" follow (section E) | 01, 07 §3, 28 §3 |
| W-06 | Manual "may offer" V1's spread ticket, as REQ-UI-009 and REQ-UI-015 say | 28 §1, §1c, §2 |
| W-07 | The export that is not provided is the HTML export of single-leg trades; the spread history keeps its own (REQ-UI-031) | 28 §5 |
| W-08 | The severities of the catalogue hold: `vog.insufficient` is INFO, `shield.action` is CRITICAL | 17 §3 |
| W-09 | The setting `alerts.mask_account` is removed: account numbers are always masked in external messages (REQ-ALR-005) | 18 |
| W-10 | `backups.daily_time_et` becomes `backups.daily_time`, read in `owner.timezone` | 18, 10 §5, 25 §8 |
| W-11 | The "Not in V2.0" list names seven features that were deferred only through D-14: scanner fusion and candidate ranking, Strategy DNA, pattern mining, a strategy drift monitor, a live-track view, the theatre replay, an integration-test page | 01 §1 |
| W-12 | Until D-42 is decided, an OWNER BUILD is updated by installing the next build by hand | 25 §1 |
| CR-61 | The templates `spy_5pt_move_call` and `spy_5pt_move_put` are renamed `spy_move_call_5m` and `spy_move_put_5m`. Fib and SMI are not offered: the rule catalogue has no condition for them | 12 §1, 28 §6 |
| CR-83 | Four errors in the alert text. The dedupe key includes the recipient, **REQ-ALR-006** says so, and `alert_outbox` gains that column, so a second recipient gets the message (REQ-ALR-008). Five short keys of 17 §3 get their canonical key in 17 §8. `shield.action` moves to the critical lane. The warning before the computer sleeps gets its own key, `system.sleep_imminent`, in the critical lane on every channel; 25 §10 had raised it as a CRITICAL `doctor.warning`, a key that 17 lists as WARNING and in the app only. Its condition is the one 25 §10 had: a position is open whose stops are engine-side | 01, 17 §1, §2, §3, §6, §8, 10 §3, 25 §10 |
| CR-36, the test only | A new capability row, T-CONF-032: is a sell accepted while a buy on the same contract works? The rule for a venue that refuses is in section B | 31 §4, 26 §2 |
| M1b | Row T-CONF-032 (CR-36) and four measurements join the approved task list: ten sessions of option history and the time to fill a scan window (CR-30), the interval between option quote updates (CR-32), what a venue reports about paper or live at connect (CR-48), the venue's own keep-alive (CR-50). The test sell of T-CONF-032 never exceeds what is held, and both test orders are confirmed dead before any other sell | `docs/proposals/2026-12-23-m1b-task-list.md` §2, §7 |

### B. Accepted, text not yet written

Each row below is a decision of the owner. Its wording is the Recommendation column of the
register as accepted on 2026-12-24. An accepted row is not edited after that; a later decision
or a new row is added with its date.

**Until a row's text is written and frozen, the frozen specification stands. No code and no test
may rely on a row of this section.** The text is written when the named task list is planned, is
read by a model that did not write it, and enters the specification the usual way: a decision
record, the owner's approval and a renewed freeze (`CLAUDE.md` §2). The author of a task list
reads this section first.

| Due before | Rows |
|---|---|
| The M1 task list | CR-30 option history of ten regular sessions · CR-34 what Archive does, said on the screen · CR-36 the rule for a venue that refuses a sell beside a working buy · CR-37 rounds after the last step of the stop ladder · CR-38 protection that cannot be placed · CR-44 end of day for SPX and for an owner-managed position · CR-45 time in force per order class · CR-46 the kill-switch dialog · CR-56 a maximum age of the Greeks · CR-57 which expiry a lane trades · CR-59 underlying history per frame · CR-81 the milestone that builds backups · CR-84 changing the owner password · CR-91 a journal commit that hangs · CR-92 VIX at entry stored on the trade · CR-93 the broker's reject text stored and shown · CR-95 the session player leaves the entry gate of M1 · CR-96 the source of the account growth curve |
| M1 ends | CR-32 the engine's price-update time as a reported measurement |
| M1b ends | CR-53 no shipped default for the data provider |
| The M2 task list | CR-35 limits for logs and an owner action for old recordings · CR-47 which account trades · CR-48 the paper or live check at connect · CR-49 what "finding" the gateway port means · CR-50 heartbeat figures · CR-51 when a certification lapses · CR-54 margin fields on Portfolio · CR-82 the command that ends a mismatch · CR-86 where the platform's paper or live switch is |
| The M3 task list | CR-76 starting capital of a simulated run · CR-77 no V1 result is evidence |
| The M4 task list | CR-70 some whole spreads fill · CR-73 what a spread exit reads · CR-75 a limit on open spreads · CR-88 a stop while the owner's close rests · CR-89 straddles and strangles in M4, with their close-price rule |
| The M5 task list | CR-52 the tastytrade session and its token · CR-85 a sign-in that needs a redirect |
| The M6 task list | CR-90 the open parts of the alert design |
| The M7 task list | CR-81 a restore on another computer, as a drill |
| The list that first writes a wealth posting | CR-64 the plan of a trade is fixed at entry |
| The list of the page it shows on | CR-94 two display items of the parity register |
| No change | CR-33 the plan moves when the trade is final: kept as frozen |

Some of these rows will change a requirement, a signed gate or an earlier record when their
text is written: CR-44 (REQ-ACC-013), CR-49 (REQ-UI-041), CR-89 (REQ-SPR-005), CR-90
(REQ-ALR-003), CR-91 (ADR-0030, ADR-0031) and CR-95 (REQ-UI-049 and the entry gate of M1).
CR-30 changes the default of REQ-MD-007, and CR-59 adds a requirement.

### C. Open with the owner

The 23 rows marked OWNER are not decided: CR-31, CR-39, CR-40, CR-41, CR-42, CR-43, CR-55, CR-58,
CR-60, CR-62, CR-63, CR-65, CR-66, CR-67, CR-68, CR-69, CR-71, CR-72, CR-74, CR-78, CR-79, CR-80
and CR-87. Section 14 of the register lists them by the date each is needed. One more row was added after
D-50, on the owner's wish of the same day, and is open too: CR-97, the stages of every wealth
plan held in the database and not only in a shipped file. Two measurements
of the spike belong to open rows and are not added: the wider scope of T-CONF-017 (CR-40) and
the spread close with a leg that has no bid (CR-69).

### D. The lower-rated rows

The look also recorded 127 differences rated medium or low. They change nothing now. The author
of each milestone's task list reads the rows of that milestone's area in the working paper and
raises any that needs a decision (register, §13).

### E. Points beyond the owner's answer

These were needed to apply the accepted rows without leaving a contradiction, or go a step
beyond the question the owner answered. The owner confirmed them by renewing the freeze
(D-51).

| Point | What it says | Where |
|---|---|---|
| The M1b additions | The owner's answer named the rows that are not marked OWNER; the register asked about the additions of its §12 as a separate item. Rows CR-30, CR-32, CR-36, CR-48 and CR-50 each name their measurement, so those are applied. This is a reading of the answer | M1b task list |
| REQ-RSK-004 | W-05 named REQ-RSK-007 only. REQ-RSK-004 held every approved quantity to the per-trade risk budget, and 07 §3 and 28 §3 said "every rail". These and the test summary of 26 §1 now say what 30 §6 says: a manual order is not held to the per-trade risk budget, and every other rail applies to it. The stricter reading would hold a manual order to that budget too and would change 30 §6 instead | 01, 07 §3, 28 §3, 26 §1 |
| REQ-ALR-006 | CR-83 named no requirement. The requirement said "per (event, channel)"; with the recipient in the key it says "per (event, channel, recipient)" | 01 |
| `config.rollback` | The old lists named only `config.apply`. A rollback can also bring back a higher risk limit, the live manual route `ACCOUNT` or an enabled buyback, and REQ-RSK-008 asks for re-authentication however a limit is raised. The one list names both commands, and 19 §4 says that both carry `reauth` in those cases | 21 §5, 19 §4 |
| Six alert key names | `risk.protection.over_coverage.v1`, `engine.mode.started_safe.v1`, `engine.mode.dry_run_changed.v1`, `engine.update.applied.v1`, `engine.doctor.warning.v1`, `engine.sleep.imminent.v1`, in the naming scheme of 17 §8 | 17 §8 |
| The `recipient` column | `owner` for the owner's own destination, else the enrolled recipient | 10 §3 |

## Consequences
- Section B holds 42 rows, and 41 of them still need their text, each by a named date. A task
  list that reaches its date without the text is not ready for approval.
- The TypeScript mock is frozen and is not regenerated (ADR-0028), so it keeps what this record
  changes until each screen moves to the contract: the settings `alerts.mask_account` and
  `backups.daily_time_et`, the old template names, and a Connect dialog that reads the account
  type from the port.
- The M1b task list has one more capability row and four more measurements. Its first task
  takes the next free ADR number after this one.
- `alert_outbox` gains a column before any code creates the table (M6).

## Alternatives rejected
- **Writing all 42 texts now.** Several wait for a measurement of M1b or for a figure of the
  owner. Text written before those would be a guess, and frozen text is better reviewed with
  the task list that uses it.
- **Leaving the accepted rows in the register only.** A proposal is not where decisions live
  (ADR-0034); a later reader would not know which rows the owner accepted.
- **Taking V1's behaviour as the rule.** V1 is not a test oracle (ADR-0026). Several of its
  behaviours repair its own faults, and its backtests change their own results (CR-77).
- **A different architecture.** Nothing found asks for one.

## Found while writing this record
- **The threshold of the SPY template.** "At least 5 points within one 5-minute bar" came from a
  V1 rule on an instrument that ADR-0023 excludes. On SPY that is a far larger move than the old
  rule tested. The figure is template data and is not changed here; it goes to the owner and
  Astra with CR-60.
- **W-03.** The merged list names the command `orders.owner_resolution` as a whole. 19 already
  asked for re-authentication on both of its kinds; 21 had named only the off-platform
  resolution.
- **T-CONF-032.** Neither venue's documentation was read for it; the row says so.

## Verification
- `node scripts/check-spec.mjs` passes on the changed text (2026-12-24).
- No UI file is changed, so the UI gates were not run.
- Claude Opus 5.6 reviewed this record and its edits on 2026-12-24, read-only: no blocker, six
  major and nine minor points, all worked in. The major ones: the test sell of T-CONF-032 was
  never cancelled; one M1b task still left the new row out; REQ-ALR-006 and REQ-RSK-004 still
  contradicted the corrected text; the one list of re-authenticated commands left
  `config.rollback` out; and the M1b additions rest on a reading of the owner's answer. A confirming read found all
  fifteen resolved and two small follow-ups (19 §4, 26 §1), which are worked in and were not
  read again.
