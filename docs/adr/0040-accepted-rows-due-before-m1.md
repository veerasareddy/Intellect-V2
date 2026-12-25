# ADR-0040 — The accepted rows of the V1 comparison that are due before M1

> **Amended by ADR-0041 on 2026-12-24** (owner decisions D-46 and D-50): CR-37, CR-38, CR-44 and CR-91 leave section B; their text is written there. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.
> **Amended by ADR-0047 on 2026-12-24**: the texts of its reason codes follow the writing rule of 05 §5. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.
> **Amended by ADR-0048:** the text of CR-95. Every addition of 28 §1b becomes an exit condition of the milestone that moves its page, or of the later one that 28 §1b names for a part. The owner renewed the freeze with that record the same day (D-68). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-50 ("Apply as recommended", 2026-12-24), for the rows of
`docs/proposals/2026-12-24-v1-comparison-register.md` that ADR-0037 section B lists as due before
the M1 task list. This record writes the text of ten of those eighteen rows and leaves eight in
section B, each with what it waits for. **The owner renewed the freeze with this
record on 2026-12-24** (decision D-61).
**Review:** one independent review, on 2026-12-24, of a draft that held fourteen rows. Ten rows
stood with minor points. The four rows of the exit path (CR-37, CR-38, CR-44, CR-91) did not, with
five blockers. The review split the record: those four are taken out and go to ADR-0041. A second
independent review on the same day read what the first had not, and the five storage points D24 … D28
added since. It found seven major and thirteen minor points and no blocker. The same reviewer read the corrected
sentences and D29: two of them went too far (13 §5a and 10 §4) and were replaced with the reviewer's
own words, and five smaller points were taken. That reader asked for no further read of them.
**Changes the wording of two requirements:** REQ-MD-007 (CR-30) and REQ-UI-049 (CR-95). **Adds one
requirement:** REQ-MD-025 (CR-59). None is retired.
**Amends:** ADR-0037 (its section B, for the ten rows).
**Keeps unchanged:** the exit path, apart from stating that its orders are day orders (CR-45):
protection and its retries, the stop ladder, the liquidation window, `emergency.log` and the HALT
invariants; the VOG minimum of 200 bars (REQ-SIG-007); every risk figure and every size.

## Context
ADR-0037 recorded 42 accepted rows whose text was not written, each with a date. Eighteen are due
before the M1 task list is planned: CR-30, 34, 36, 37, 38, 44, 45, 46, 56, 57, 59, 81, 84, 91, 92,
93, 95 and 96. This record decides nothing again. The wording of a row is the column
"Recommendation" of the register as accepted on 2026-12-24. Where this record shortens a row, the
words of the register hold.

Three rules were followed:

- Where a row could not be written without a further choice, the smaller and stricter reading is
  written. Section D names each choice with the other reading, and says so where the reading
  written is not the stricter one.
- A row that rests on text another record writes stays in section B.
- A figure that only the owner or a measurement can give is named as open. No figure is guessed.

The rows of the two later registers of 2026-12-24 (`2026-12-24-ui-and-controls-register.md`,
`2026-12-24-first-use-register.md`) are accepted by D-54 and are not written. This record relies
on none of them. CR-31, whether the wealth plan sets the trade size, was open when these rows were
written. The owner decided it since (D-58), and ADR-0042 writes it. Nothing here depends on it.

Building M0 showed six points where the text is silent or not exact: five on storage (D24 … D28) and
one on the contract (D29). They are not rows of a register. They are written here because the M1 list
builds on them, and section D names each.

## Decision

### A. Applied with this record

The text of this section binds once the owner renews the freeze.

#### The rows, with the authority and the record of each

| Row | The rule, in short | Who decides | Journal record |
|---|---|---|---|
| CR-30 | Ten regular-hours sessions of option bars per contract | Market-store writer | None: `market.db` is a cache |
| CR-34 | The screen says what Archive does | The UI only words it | The Archive event as frozen |
| CR-45 | Every order is a day order | AccountAuthority; the adapter declares how the venue names it | `OrderCreated` carries it |
| CR-56 | A strike is picked only on Greeks that are not too old | SignalEngine | `DecisionRecorded` |
| CR-57 | A lane trades the series of its instrument's current session date, or nothing | SignalEngine; MarketHub moves the watched chain | `DecisionRecorded`; the chain is not journaled |
| CR-59 | Underlying and VIX bars are kept per frame for the longest history anything needs | Market-store writer | None: a cache |
| CR-92 | VIX at entry on the trade | AccountAuthority | `TradePlanned` |
| CR-93 | The broker's reject text on the order | AccountAuthority | `OrderRejected` |
| CR-95 | The session player leaves the entry gate of M1 and joins its exit | The owner, at the gate | None |
| CR-96 | The curve shows trade results, from the ledger | The api read model | None: read from receipts already journaled |

#### The requirements whose words change

The owner confirms each by name when renewing the freeze.

**REQ-MD-007 (CR-30).** Old words:

> The system SHALL retain 5 trading sessions of option bars per subscribed contract, reseed every 2 minutes between 09:25 and 09:43 ET, and top up every 30 minutes.

New words:

> The system SHALL retain 10 trading sessions of regular-hours option bars per subscribed contract, reseed every 2 minutes between 09:25 and 09:43 ET, and top up every 30 minutes.

**REQ-UI-049 (CR-95).** Old words:

> Before `UI_PROTOTYPE_APPROVED`, `ui/` SHALL contain every V2 addition A1–A17 in 28 §1b, verified by an end-to-end test per addition.

New words:

> Before `UI_PROTOTYPE_APPROVED`, `ui/` SHALL contain every V2 addition A1–A17 in 28 §1b except A13, verified by an end-to-end test per addition; A13, the session player and the events drawer, SHALL be built in M1 and verified by its end-to-end test before M1 is done.

**REQ-MD-025 (CR-59), new:**

> The system SHALL retain the bars of an instrument's underlying and of the VIX per time frame, for each frame at least as long as the longest history on that frame that any condition of the catalogue needs (its declared `warmup_bars`) or that any figure this specification computes from these bars needs (11 §4); the retention SHALL be computed from these needs and SHALL grow with them, and the retention rule of option bars (REQ-MD-007) SHALL NOT apply to these bars.

#### Changed text, file by file

"New" in the column "Old words" means that text is added and no frozen words are removed. A long
new text is summed up here; the file holds its words.

**01, scope and requirements**

| Place | Old words | New words |
|---|---|---|
| REQ-MD-007, REQ-UI-049, REQ-MD-025 | As above | As above |

**05, identities**

| Place | Old words | New words |
|---|---|---|
| The rule on a changed trading class (CR-30) | "5-session bar history of the old class" | "stored bar history of the old class" |
| §5, a second table of registry entries (CR-56, CR-57, CR-93) | New | `GREEKS_STALE` (SIGNAL), `NO_SERIES_TODAY` (SIGNAL), `VENUE_REJECTED` (VENUE), each with its text and evidence schema |

**07, trade lifecycle (CR-57)**

| Place | Old words | New words |
|---|---|---|
| §2 | New | A session date on which no series of the instrument expires ends the decision as NO_TRADE with `NO_SERIES_TODAY` |

**08, state machines**

| Place | Old words | New words |
|---|---|---|
| Decision, the diagram (CR-57) | New | The edge from EVALUATING to NO_TRADE |
| T-FSM-004 (CR-57) | "Any gate FAIL" | "Any gate FAIL, except the one of the next row" |
| T-FSM-104 (D25) | New | A commit that returns an error ends REJECTED(`HALTED_RESUME_REQUIRED`), not confirmed |
| T-FSM-240 (CR-57) | New | No series expires on the current session date → NO_TRADE(`NO_SERIES_TODAY`, evidence); no other series is tried |
| After the Order table (CR-45) | New | The paragraph "Time in force", one sentence |

**10, storage**

| Place | Old words | New words |
|---|---|---|
| §1, the settings of `intellect.db` (D24) | "`foreign_keys = ON`, `wal_autocheckpoint = 0` on the write connection" | "`foreign_keys = ON`, `recursive_triggers = ON` and `wal_autocheckpoint = 0` on the write connection", with the reason |
| §1, `market.db` (CR-30, CR-59) | "Option bars: 5 sessions (REQ-MD-007); underlying bars: 30 days." | "Option bars: 10 regular-hours sessions (REQ-MD-007); underlying and VIX bars: per frame, the longest history a condition or a figure needs on it (REQ-MD-025, 11 §4)." |
| §2, event families (CR-45, 92, 93) | New | What `TradePlanned`, `OrderCreated` and `OrderRejected` carry in addition, the evidence of a rejection included |
| §2, after "Crash" (D25) | New | "An error does not prove absence": the records of a failed commit are not used until the owner's Resume or a restart, which shows whether they are stored (the Resume since ADR-0041) |
| §3 (CR-92, CR-93) | New | `trades.vix_at_entry`, `orders.reject_reason`, `orders.reject_evidence_json`, `orders.reject_venue_text`, with a paragraph for each fact |
| §3 (CR-96) | New | Only the latest broker summary is kept; no table holds earlier ones |
| §3c (CR-30, CR-59) | "(option bars 5 sessions, underlying bars 30 days)" | "(§8)" |
| §4, "Journal is append-only" (D24) | New | The triggers also stop an insert that would replace a row |
| §4, "Integrity while running" (D26) | "Both run on a read-only connection" | "Both run on a connection of their own that refuses every change of a table or a row (`query_only`)", and why not a file opened read-only |
| §8, retention (CR-30, CR-59) | "option bars older than 5 sessions and underlying bars older than 30 days are deleted (REQ-MD-007)" | Option bars by `market.option_bar_sessions`; underlying and VIX bars per frame, by the retention computed from the catalogue and the figures of 11 §4 |
| §4, "A key cannot be looked up" (D28) | New | The command is not run; a risk-reducing one is judged as new, inside its own bound, only when the lookup itself fails |
| §10 (D27) | New | An `intellect.db` of a newer build is refused before any migration, and no schema and no row in it is changed; a newer `market.db` is refilled; a newer recording is not read |

**11, market data**

| Place | Old words | New words |
|---|---|---|
| §3, "The watched chain" (CR-57) | New | The chain of the series that expires on the current session date; it moves on at the calendar's session end |
| §3a, Greeks (CR-56) | "Display and strike selection only; never money math" | The same, and a strike is selected only on Greeks no older than `md.greeks_max_age_ms`; their age is measured from their own time |
| §4, retention (CR-30, CR-59) | "5 trading sessions of option bars per subscribed contract, about 975 two-minute bars (REQ-MD-007)" | Two rows: option bars, ten regular-hours sessions, about 1,950 two-minute bars and 260 on the 15-minute frame; underlying and VIX bars, per frame |
| §4, under the table (CR-59) | New | The table of the figures that read underlying and VIX bars and are not conditions of the catalogue: HV20 and the realised volatility of the IV regime card, the prior close, EMA 100 of the underlying charts, the instrument chart of the trade study. A new figure of this kind adds its row |
| §4, seeding (CR-30) | "5-session vendor history" | "vendor history of the whole retention window (10 regular-hours sessions for an option)" |
| §4a, rule 2 (CR-30) | "the retention window (5 sessions, REQ-MD-007)" | "the retention window (10 regular-hours sessions, REQ-MD-007)" |
| §4b (CR-30) | "keeps five sessions of bars" | "keeps ten sessions of option bars" |
| §6b, "Full history" (CR-30) | "five sessions, about 975 two-minute bars (about 1,950 minutes) per option, not a bar count that a two-minute series cannot reach" | "ten regular-hours sessions, about 1,950 two-minute bars (about 3,900 minutes) per option, and about 260 bars on the 15-minute frame. It is a window of sessions, not a fixed bar count" |

**12, rules and signals**

| Place | Old words | New words |
|---|---|---|
| §2, strike filter (CR-56) | New | A strike whose Greeks are too old is not evaluated and is named with `GREEKS_STALE` |
| §4, "Which expiry a lane trades" (CR-57) and "The age of the Greeks" (CR-56) | New | The two rules |
| §5, strike selection gate (CR-56, CR-57) | Evidence "contract, delta, tolerance"; reason `NO_STRIKE_IN_TOLERANCE` | Evidence with the session date, the expiry and the age of the Greeks; `GREEKS_STALE`, `CALENDAR_UNKNOWN` and `NO_SERIES_TODAY` beside the old reason |

**13, protection**

| Place | Old words | New words |
|---|---|---|
| §5a (CR-45) | New | Time in force, per order class |

**18, configuration manifest**

| Place | Old words | New words |
|---|---|---|
| `market.option_bar_sessions` (CR-30) | Default 5 | Default 10. Bounds 1–10 and class RESTART unchanged |
| `md.greeks_max_age_ms` (CR-56) | New | One field, class HOT, bounds above 0, default "open" |
| "Open figures", a last section | New | Who sets the open figure, and that no task builds the rule before the figure stands |

**19, UI contract**

| Place | Old words | New words |
|---|---|---|
| §2, `QUERY portfolio.growth` (CR-96) | "Return the account growth series" | "Return the trade-results curve: per account, the running final result of its closed trades (§4)" |
| §3 (CR-56, CR-57, CR-93, D25) | New | The three reason codes; `HALTED_RESUME_REQUIRED` also for a record that could not be confirmed |
| §4, "Orders, trades and the trade-results curve" (CR-92, 93, 96) | New | `reject` on an order, `vix_at_entry` on a trade, `curves` in the answer of `portfolio.growth` |
| §4, "Config apply", the outcome REJECTED (D25) | "No version was made." | With `CONFIG_VALIDATION_FAILED` no version was made. With `HALTED_RESUME_REQUIRED` it is not confirmed, and the owner's Resume or the next start shows whether it was stored (the Resume since ADR-0041) |
| §4, "Config apply", "Which command an outcome answers" (D29) | New | APPLIED and REJECTED carry `command_id`; a screen takes only its own command's outcome for its own |

**20, invariants**

| Place | Old words | New words |
|---|---|---|
| `database_integrity` (D28) | New | It also fails when a journal row cannot be read while a key is looked up |

**26, testing**

| Place | Old words | New words |
|---|---|---|
| §2, T-CONF-033 (CR-45) | New | A day order for every order class |
| §2, evidence rule (CR-45) | "the IBKR combination rows T-CONF-006 and T-CONF-018 in M4" | "the IBKR combination rows T-CONF-006 and T-CONF-018 and the combination part of T-CONF-033 in M4" |
| §2, T-CONF-023 (CR-56) | "with their own timestamps" | The same, and the time between two updates is measured |
| §2, T-CONF-028 (CR-30) | "over 5 sessions, with the pacing measured" | "over 10 regular-hours sessions, with the pacing measured, and the time to fill one instrument's scan window" |
| §3, scenarios 86 and 87 | New | `NO_SERIES_AND_STALE_GREEKS` (CR-56, CR-57), `TRADE_FACTS_KEPT` (CR-45, 92, 93, 96) |
| T-INTEL-009 (CR-30) | "five-session window" | "ten-session window" |
| §4, the range of T-CONF | "031 and 032 execution" | "031 … 033 execution" |
| §5, T-MD-025 (CR-59) | New | The test of REQ-MD-025 |
| §5, T-A-007, T-A-017, T-REL-012 (D24, D27, D28) | New | The three rows |
| §5, T-CFG-003 (D29) | New | An outcome of an earlier apply is not shown as that of a newer one |

26 lists no transition of 08 one by one: its §1 asks for a unit test of every T-FSM id, so
T-FSM-240 needs no row there. The scenario numbers 82 … 85 and the ids T-FSM-241 … T-FSM-255 are
not used.

**27, roadmap (CR-95)**

| Place | Old words | New words |
|---|---|---|
| §1, `UI_PROTOTYPE_APPROVED` | "After `ui/` passes the A1–A17 checks (REQ-UI-049)" | "After `ui/` passes the A1–A17 checks, A13 excepted (REQ-UI-049)" |
| §2, exit criteria of M1 | New | "the session player and the events drawer (A13) built on the contract and green in their end-to-end test (REQ-UI-046, REQ-UI-049)" |
| §2, exit criteria of M2 (CR-45) | "except the combination rows T-CONF-006 and T-CONF-018, which M4 certifies" | "except the combination rows T-CONF-006 and T-CONF-018 and the combination part of T-CONF-033, which M4 certifies" |

**28, pages and flows**

| Place | Old words | New words |
|---|---|---|
| §1, "What ADR-0040 changed on a page" (CR-34, 92, 93, 96) | New | Four lines: the curve's name, the reject text, VIX at entry, the words of the Archive confirmation |
| §1b, under the table (CR-95) | "A1–A17 are the prototype gate of REQ-UI-049." | "A1–A17, except A13, are the prototype gate of REQ-UI-049. A13 is built in M1 and is an exit condition of M1 (27, ADR-0040)." |

**31, brokers and data**

| Place | Old words | New words |
|---|---|---|
| §4 (CR-45) | New | Row T-CONF-033, NOT_TESTED at both venues |

**`docs/ui/PAGES.md`:** the gap table names what the shell, Portfolio, Positions and Config →
Studio lack against this text (CR-34, 93, 95, 96). **`docs/ui/CONTRACT-MAP.md`:** "Accounts, growth and
the trade log" becomes "Accounts, the trade-results curve and the trade log" (CR-96).

### B. Accepted, text still not written

**Until a row's text is written and frozen, the frozen specification stands. No code and no test
may rely on a row of this section.** The rows stay listed in section B of ADR-0037.

| Row | Waits for | What stands until then |
|---|---|---|
| CR-37, the last step of the stop ladder | ADR-0041, which writes the exit path as one | 13 §5 and the stop ladder of 08 as frozen: the ladder ends at the market order |
| CR-38, protection that cannot be placed | ADR-0041, which writes the exit path as one | T-FSM-047 and 13 as frozen: three retries, then an alert |
| CR-44, the end of the day | ADR-0041, which writes the exit path as one | REQ-ACC-013 and 09 §5a as frozen: the liquidation window names SPY and QQQ |
| CR-91, a journal commit that hangs | ADR-0041, which writes the exit path as one | 10 §2, 20 and ADR-0031 as frozen: a commit that returns an error halts; a hang is a reported latency |
| CR-36, a venue that refuses a sell beside a working buy | The result of T-CONF-032 in M1b. The row itself says that the rule is written only after the test | Protection is placed at the first fill while the entry works (REQ-PRT-001, 07). T-CONF-032 is NOT_TESTED |
| CR-46, the kill-switch dialog | The text of CR-103, which changes CR-46 (D-54) | 16 as frozen: the kill switch stops entries and keeps positions |
| CR-81, the milestone that builds backups | The text of CR-151, CR-192, CR-193 and CR-194. The M1 list names the milestone | 10 §5, 21 §2 and 25 as frozen |
| CR-84, changing the owner password | The text of CR-150 and CR-151 | 19 and 21 as frozen: no operation changes the password |

ADR-0041 writes the four rows together with the findings RV-09, RV-10 and RV-11 of
`docs/proposals/2026-12-23-m0-review-findings.md`, because they change the same tables. What happens
to protection when a session ends belongs there too.

### C. Open, and left as frozen

| Row | What this record leaves as frozen |
|---|---|
| CR-31, does the wealth plan set the trade size | ADR-0024, REQ-WM-015 and 15 stand. No text of section A states a quantity |
| CR-39, 40, 43, 55, 58, 60, 66 … 69, 71, 72, 79 (open with the owner) and the rows D-54 accepted | No sentence of section A relies on them |
| CR-116, broker fields without a restart | `market.option_bar_sessions` keeps the class RESTART |

### D. Points beyond the owner's answer

Each was needed to write a row down. The last column says whether the reading written is the
smaller or stricter one; where it is not, it says why it was taken. The owner confirms them by
renewing the freeze. The numbers are those of the reviewed draft; a number that is missing belonged
to a row that left.

| No. | Point | Written here | Other reading | Is it the smaller or stricter one? |
|---|---|---|---|---|
| D1 | Bounds and class of `market.option_bar_sessions` (CR-30) | Unchanged: 1–10, RESTART. The new default is the upper bound | A higher bound, or class HOT | Yes, the smaller: only the default changes |
| D11 | Time in force (CR-45) | Day, for every class. A venue gets no entry whose position could need a class that it cannot take as a day order. An order sent outside a session belongs to the next one | Good-till-cancelled for a target | Yes for an entry: it cannot fill in a later session. For a target it is not clear: a target that rested on would still cover a position held past the session. What covers such a position is left to ADR-0041. An exit is never withheld for this reason |
| D12 | Old Greeks on the picked strike (CR-56) | The entry is refused. The strike filter of a scanner applies the same limit | The nearest strike with fresh Greeks inside the tolerance | Yes, the stricter: fewer entries |
| D13 | The session end of SPY and QQQ (CR-57) | The session date of the instrument's own calendar moves the chain on, at the end of the regular session | A fixed clock time; or the end of the extended hours of SPY and QQQ, which would keep the expired series on watch until 20:00 ET | Neither is stricter. It follows the row's words, "at the calendar's session end" |
| D14 | How the need of a condition is computed (CR-59) | At the largest parameter values inside the bounds, for the underlying and the VIX | At the values of the definitions that are active; the underlying only | No, it is the wider one. "The longest warm-up the catalogue allows" is the row's text, and with less history a condition the owner may choose could not warm up. It keeps more bars and permits no trade by itself |
| D19 | The moment of VIX at entry (CR-92) | The entry decision, and only when the VIX feed is LIVE | The first fill; a value of any age | Yes for the feed: an old value is not stored as if it were current. For the moment neither is stricter: the decision is the moment the engine judged |
| D20 | The reason code of a venue's rejection, and its text (CR-93) | A new code, `VENUE_REJECTED`. The text is stored unchanged and masked where it leaves the app | The text alone, without a code; the text masked when stored | No. The row shows the text "with the reason code", and no code existed. Masking at storage would be stricter for privacy; it is not taken because the journal stores a broker fact as it arrived |
| D21 | What the curve counts (CR-96) | One curve per account; trades that are CLOSED_FINAL, at their current receipt revision; the DRY book left out | One curve over all accounts; provisional results too | Yes, the smaller: final results only, and nothing is added across accounts |
| D22 | The class of `md.greeks_max_age_ms` (CR-56) | HOT, like the `md.*` fields beside it | NEXT_TRADE | No. A change takes effect at once, a looser one too. It is taken so that the two age limits of a quote behave alike. Every change is a journaled version |
| D23 | Figures beside the catalogue (CR-59) | The retention also covers every figure the specification computes from these bars, HV20 first | The warm-ups of the catalogue only, as the row says | No, it is wider than the row. The review asked for it: with the row's words alone nothing would guarantee the daily bars HV20 reads |
| D24 | A replacing insert (found in M0-22) | `recursive_triggers = ON` on the write connection, so the append-only triggers fire for it too | The code avoids such an insert, and nothing stops one | Yes, the stricter: the database refuses what the code must not do |
| D25 | What a failed commit proves (found in M0-32) | Nothing about the file. The records are not used in this run, and the words are "not confirmed" | "No version was made", as frozen, which is untrue when only the last sync fails | Yes, the stricter: nothing relies on the record, and the owner is not told something that can be wrong |
| D26 | The connection of the integrity checks (found in M0-30) | `query_only` | A file opened read-only, as frozen | Yes, the stricter: SQLite tests the `CHECK` constraints only on the first |
| D27 | An `intellect.db` of a newer build (found in M0-21) | Refused; no schema and no row is changed. The cache and the recordings do not stop the engine | Opened as far as it is understood | Yes, the stricter |
| D28 | A journal row that cannot be read while a key is looked up (found in M0-32) | HALT `database_integrity`, and the command is not run. A risk-reducing command is judged as new only when the lookup itself fails | Every command is run as if its key were new; or none is, an exit included | The stricter for every command that adds exposure or changes a setting: it could otherwise run twice. **Looser** for a risk-reducing one, which REQ-SAF-004 keeps available; its bound holds |
| D29 | Whose outcome it is (found in the review of M0-46) | The outcome of an apply names its command | As frozen: it names none, and no text says how a screen knows its own. The screen of M0-46 takes the first outcome after its own apply | Yes, the stricter: a screen never shows the end of one save as that of another |

**One figure is open.** The rule is written; its figure is not. The task that builds the rule waits
for it.

| Figure | Who gives it |
|---|---|
| `md.greeks_max_age_ms` | The owner, from the update rate measured in M1b (T-CONF-023) |

### E. Built work that must change

No code is changed by this record. The table is written from a search of `crates/`,
`ui/src/contract/`, `ui/src/data/` and `ui/src/features/`.

| File | What must change | When |
|---|---|---|
| `crates/core/src/reason.rs` | Three entries are added with their refusal paths. The evidence `Kind` has only `Text` and `ListOf`, so it needs a kind for an identifier, an integer and a date | The milestone that builds each path |
| `crates/core/src/event.rs` | The registry holds only `ConfigVersionApplied`. `TradePlanned`, `OrderCreated` and `OrderRejected` are written with the wider payloads when they are first built. Nothing built changes | M1 |
| `crates/storage/src/open.rs` | It does not set `recursive_triggers`. One line and one test (D24). D26 and D27 are built as written here for `intellect.db`. D28 is built for the commands of M0, none of which reduces risk; the exception comes with the first that does | Before the first code that writes a second kind of record, M1 at the latest |
| `ui/src/features/config/logic/keep.ts` (M0-46) | An outcome REJECTED with `HALTED_RESUME_REQUIRED` reads as not confirmed (D25) | M1, with the next fields, unless M0-46 is merged with it |
| `crates/api/src/ops/config.rs`, `crates/runtime/src/config_authority.rs`, `crates/runtime/src/engine.rs`, the generated contract, `ui/src/data/configEngine.ts`, `ui/src/features/config/logic/keep.ts` | The outcome carries `command_id`, and the page compares it (D29) | M1, before the first field that limits risk |
| `ui/src/data/portfolio.ts` | The schema `growth { seed, currency, points }` becomes the `curves` of 19 §4 | M1, with the Portfolio screen |
| `ui/src/features/portfolio/parts/StatsPanel.tsx`, `ui/src/features/portfolio/PortfolioPage.tsx` | The title "ACCOUNT GROWTH" and the label "Account growth and trade statistics" name trade results; both files read `growth` | M1, with the screen |
| `ui/src/shared/GrowthChart.tsx` | It draws from a starting balance (`seed`). The new curve has none | M1, with the screen |
| `ui/src/features/config/studio/StateBadge.tsx` | The words for ARCHIVED begin "Deleted." | M1, with the Studio screen |

No M0 task changes. The mock in `ui/src/engine` and `ui/src/mock` is frozen (ADR-0028) and keeps
its earlier values until each screen moves.

### F. What the renewed freeze will cover

- This record, its section D included.
- The changed text of 01, 05, 07, 08, 10, 11, 12, 13, 18, 19, 20, 26, 27, 28 and 31, of
  `docs/ui/PAGES.md` and `docs/ui/CONTRACT-MAP.md`, and the status line of 00.
- Two reworded requirements, **REQ-MD-007** and **REQ-UI-049**, and one new one, **REQ-MD-025**.
  The question to the owner names all three.
- A changed milestone gate: the entry and the exit of M1 (CR-95).
- Six points that building M0 showed (D24 … D29).
- The dated note on ADR-0037, and the index rows in `docs/adr/README.md`.

Not covered: section B, every row of section C, and the open figure of section D.

## Consequences
- Ten rows leave section B of ADR-0037. Of the rows due before the M1 task list, eight stay. The
  M1 task list cannot plan the exit path before ADR-0041 is written and frozen.
- One figure is open. The M1 task list cannot start the task that needs it before the owner gives
  it.
- A switch of instrument fetches about twice the option history, and entries wait until the whole
  window is filled (REQ-MD-018). M1b measures how long that takes (T-CONF-028).
- The approved M1b task list is not changed. T-CONF-033 is a new row for its order runs (M1b-17,
  M1b-25), and T-CONF-023 and T-CONF-028 ask for more. The author of that list brings it in line.
- `trades` and `orders` gain four columns before any code creates the tables.
- T-FSM-241 … T-FSM-255 and the scenario numbers 82 … 85 are free for ADR-0041.

## Alternatives rejected
- **Write all eighteen rows now.** Four of them would rest on a test that has not run or on text
  that is not written.
- **Repair the four rows of the exit path here.** They change the same tables as RV-09, RV-10 and
  RV-11, and the review found that they interlock with them. They are written as one.
- **Put a likely figure into the open default.** A guessed age limit would be frozen as if someone
  had decided it.

## Found while writing this record
None of these is changed here.

- **A signal that crosses a session end.** The watched chain moves on at the session end, so a
  signal can name a contract of the series before. No rule of 12 and no reason code says how that
  Decision ends. `NO_SERIES_TODAY` does not fit: on a normal next day a series does expire. For the
  M1 list.
- **IV rank** reads the ATM IV of 252 sessions (11 §6). No table of 10 stores a daily ATM IV, so
  nothing fills it.
- **The sessions the underlying chart draws** are not stated. 11 §4 therefore keeps what EMA 100
  needs for today's session and no more for the chart.
- **The Hull average of an old trade study.** The kept window has 14 instrument bars before the
  first fill (10 §3c). A Hull average of 21 needs more before its first value, so once `market.db`
  no longer holds the bars the line starts late or not at all.
- **`lane.{lane}.vog.min_bars`** allows up to 2,500 bars. Ten sessions hold about 1,950 two-minute
  bars, so a value above that can never be met.
- **Old figures in descriptions.** 17b speaks of a 5-session seeding, which describes V1, and the
  page log of `docs/ui/PAGES.md` of a five-session window, which describes the mock as built. Both
  are left.

What the first draft found on the exit path goes to ADR-0041.

## Verification
- `node scripts/check-spec.mjs` passes on the changed text (2026-12-24).
- Every quoted old and new phrase of section A was compared with the files before and after this
  record; none differs. The files that only the four rows of the exit path had changed (04, 09, 17,
  20, ADR-0030, ADR-0031) are again identical to the files before it.
- The Rust tests of `core` and `api` were run on the changed text. One fails, the test of the
  examples of 19 §4 that ADR-0038 section E already names; it fails in the same way on the text
  before this record. The other crates' tests were not run.
- No file outside `docs/` is changed, so the UI gates were not run.
- This record was written by Claude Opus 5.6. Its one independent review is named at the top; the
  points listed there have not been read again.