# Comparison with V1 and with the owner's goals: change register

**Status:** ACCEPTED IN PART by the owner on 2026-12-24 (decision D-50, ADR-0037): the 44 rows not marked OWNER and the corrections of §11; the freeze was renewed with that record the same day (decision D-51). The 23 rows marked OWNER are open; CR-97 was added after that decision, on the owner's wish, and is open too. · **Written by:** Claude Fable 5.2 · **Reviewed by:** Claude Opus 5.6 on 2026-12-24, three reads, read-only; its corrections are worked in (§15) · **Decides:** Veera

The owner asked on 2026-12-23 whether V2 misses anything major that V1 has, and stated his goals
for V2 the same day. Three checks followed:

1. the owner's goals against the frozen specification;
2. the 144 features of the 2026-11-14 parity register against the frozen specification;
3. one read-only look into V1's source code and default settings, allowed once by decision D-49.

The working papers of these checks are outside the repository (D-49). This register is the only
way their findings reach the specification.

**Result.** The architecture holds: nothing found calls for a different design. Of 571 V1
behaviours recorded, 357 are carried over, changed on purpose, dropped on purpose or not needed;
120 have no rule in V2 and 94 have another number or meaning. The gaps are rules for the moment
a step fails, blocks the rule builder lacks, the wealth ladder rule, and administration. **No row
blocks M0**, which has no trading code.

**How to read a row.**

- "V1" in a row is the reason the question is asked. It is never the expected value: V1 is not a
  test oracle (ADR-0026), and many of its behaviours repair its own faults. V1's numbers are the
  defaults in its code; its live settings were not read.
- What V1's comments say about a broker is V1's experience. Only the capability spike M1b proves it.
- "Due before" is the latest point: the task list that needs the answer.
- **OWNER** marks a row that needs the owner's own answer: a figure, a choice between options, or
  a change to a decision he signed. A recommendation is given where there is one. Every other row
  can be accepted as written.
- No risk figure is recommended anywhere.

**How it is applied.** Accepted rows become one decision record, ADR-0037, followed by a renewed
freeze. Rows due "now" get their specification text in that
record. Every other accepted row is recorded there as a decision. Its specification text is written when
the named task list is planned, and enters the frozen specification only the usual way: an ADR,
the owner's approval and a renewed freeze (`CLAUDE.md` §2).

**Words used.**

- *Block*: one ready-made condition of the rule builder (12 §9.2 calls it a primitive). Its
  *truth table* and *golden tests* fix what it answers for every input and on recorded bars.
- *Invariant*: a condition the engine checks all the time while it runs (20).
- *HALT*: the safety state that stops all new exposure until the owner's Resume (16 §7).
- *Q5, Q6*: two questions of the re-scope register still open with the owner. Q5 asks for the V1
  cases behind "reversed entry and exit conditions"; the look of D-49 answers part of it. Q6 asks
  which market-data subscriptions the accounts have and who supplies months of option data.

## 1. The owner's goals and the frozen text

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-30 | **Option history depth.** The owner asks for 1800 two-minute option bars for VOG, the strike scanner and the option charts. The frozen text keeps 5 sessions per contract, about 975 bars (REQ-MD-007). V1 has no such setting: it loads 5 calendar days with extended hours and so passes 1,800. With 5 sessions a 15-minute option series has about 130 bars, so a check that needs 200 bars could never pass on that frame | Default of `market.option_bar_sessions` 5 → 10: about 1,950 regular-hours bars, and 260 on the 15-minute frame. Regular hours only: overnight option quotes are thin and wide and would distort the indicators. The VOG minimum stays at 200 bars (REQ-SIG-007). Correct the sentence of 11 §6b that a two-minute series "cannot reach" such a count. Entries wait until the whole window is filled (REQ-MD-018, REQ-MD-022), so a switch of instrument fetches about twice the data; M1b measures whether each provider serves it and how long that takes (§12) | REQ-MD-007, REQ-MD-018, 11 §4, §4a, §6b, 18, 10 §8 | M1 list |
| CR-31 | **OWNER. The plan does not set the trade size.** The goals name "trade capital allocation" and "reach each wealth model goal". By ADR-0024 a plan tracks and never sizes: quantity comes from risk capital, the risk percent and the loss per contract (30 §3). On $5,000 at the proposed 1% the dearest contract costs $0.50, so the actual book runs far below the ladder by design | Keep ADR-0024. Returning sizing to the plan would reverse it and collide with the owner's rule "no leverage escalation or forced trades to meet a wealth target". The owner sets the figures of D-41 (CR-66) | — | M1 exit (D-41) |
| CR-32 | **Price speed.** The goal says sub-millisecond updates. A provider decides how often a price arrives; IBKR's standard option feed is reported as snapshots, not every tick. The engine uses each quote on arrival; the screen redraws a price at most 10 times a second. No figure exists for "quote received → engine price book updated" | No requirement on the data's own speed. M1b records each provider's real update interval for option quotes (§12). Add the engine figure as a reported measurement once M1 has numbers (ADR-0031: nothing is optimised ahead of a measurement) | 03, 20 | M1 exit |
| CR-33 | **The plan moves when the trade is final, not when it is flat.** Final waits for the broker's fees or `mode.fee_final_timeout_min` (30 minutes at most by default). Until then the Wealth page shows the trade as pending with its provisional result (15 §8.1) | Keep: exact first. M1b measures how fast each broker reports fees (T-CONF-013); the owner may then lower the timeout within its range | — | — |
| CR-34 | **Delete means archive** (ADR-0033). An archived scanner or strategy stops at once, never returns by itself and keeps its history. A real delete does not exist, also not for a definition that never traded | Keep. The journal is the accounting record and cannot lose what a definition decided. Say on the screen what Archive does: the definition stops at once and its history stays | docs/ui | M1 list |
| CR-35 | **Automatic clean-up.** The owner asked on 2026-12-24 that nothing piles up. Option bars, underlying bars and backups are rolling (10 §1). Two stores have no limit: `logs/` is "Rotated" with no size or age, and `recordings/` has "no limit other than the owner's" with no owner action in the app. The journal is kept for ever on purpose | Logs: a stated limit in days and in total size. Recordings: Doctor already shows their size; add an owner action that removes sessions older than a chosen age, never one that a registered study names (32). The journal stays | 10 §1, 18, 19, 25 | M2 list |

## 2. Keeping an open position protected

These rows matter most. An earlier review row belongs with them: RV-10
(`2026-12-23-m0-review-findings.md`) found that an exit can start only when protection is
COVERED, and proposed a legal path from the other states. CR-36 to CR-39 assume it is accepted.

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-36 | **A sell placed while our own buy still works.** V2 places protection at the first fill and lets the entry keep working (REQ-PRT-001, 07). V1's comments say IBKR refuses a sell while a buy on the same option works; V1 cancels the rest of the buy first. No capability row tests this, and no rule covers a venue that refuses | A new capability row for both venues (§12); the engine reads it and never guesses (REQ-A-031). The rule for a refusing venue is written only after the test, and must cover: the entry remainder is cancelled on the first fill and protection is placed on the confirmed cancel; a fill that arrives during the cancel grows the required quantity; a cancel that is not confirmed makes the order UNKNOWN, quarantines the contract and raises CRITICAL; what the hard stop does while the buy is not confirmed dead; an add to a position whose sell works is refused there with a reason; the uncovered time is an invariant | 31, 07, 08, 13, 20, 26 | M1b (test), M1 list (rule) |
| CR-37 | **The last step of the stop ladder.** The ladder ends at a market order (13 §5). Nothing says what happens when that order is rejected or stays unfilled. V1 sends the exit again every 30 s | A further round may start only on terminal evidence for the previous order (filled, cancel confirmed, rejected) and only for the remaining quantity: 13 §5 already requires every other sell "cancelled and confirmed dead". An UNKNOWN order never starts a round; it follows the UNKNOWN path (REQ-A-026). A market order that still works after a set waiting time is cancelled, and the next round waits for the confirmed cancel. Rounds have a pause between them, end at the session close, and end on a permanent rejection with a CRITICAL alert. "The owner takes over" means his own exit command or resolution replaces the rounds | 13 §5, 08, 18, 26 | M1 list |
| CR-38 | **Protection that cannot be placed.** A rejected protective sell is retried three times within about 2 s, then an alert (T-FSM-047). Nothing follows, and the cause is not considered | The adapter reports whether a rejection is temporary or permanent. Temporary: after the alert the obligation is retried at a slow interval while it stands. Permanent: no retry, CRITICAL. In both cases a SYSTEM_MANAGED or PROTECTION_ONLY position keeps its hard stop and shields, and the text says so; a USER_MANAGED position with a target has none (13 §6) and gets the alert only | 08, 13, 31 | M1 list |
| CR-39 | **OWNER (two figures). A held position with no price.** The hard stop reads a fresh bid, else the broker mark, else a stale bid (13 §4). No rule exists when there is none. V1 sells at market after a run of empty reads | A rule with two settings: a CRITICAL alert after the first time, an exit through the ladder after the second. The owner sets both; the second may be "never" | 13 §4, 16, 18 | M1 list |
| CR-40 | **OWNER. The app is not running.** Stops, shields and spread exits run in the app. They stop when it quits, crashes or the machine loses power; only the resting target stays at the broker (ADR-0025, REQ-REL-013, 25 §10). V1 restarts itself and, after repeated crashes, sells everything. No V2 text tells the owner how to close then | Three options: (a) as frozen, with the notice; (b) a resting broker-side stop beside the target, linked so that only one can fill, which changes the strict single-sell rule (D-43) and the "not used in V2.0" line of 25 §10; (c) the operating system starts the app again after a crash, which touches ADR-0025. Now: write the manual procedure (the broker's own app) into 25 and the notice. Choose after M1b has measured what (b) needs (§12) | 25, 13, 31, ADR-0025 | M2 list |
| CR-41 | **OWNER. The computer falls asleep.** D-17, signed: "ATTENDED default; UNATTENDED_ALWAYS_ON needs AC power and a sleep inhibitor". In ATTENDED the engine "inhibits nothing" and warns before the system sleeps (25 §10). A sleeping machine runs no stop. RV-16 already proposes holding an activity assertion while a position is open | Amend D-17: in ATTENDED too, the engine holds the sleep inhibitor of 25 §10 while a position or a working order exists, on battery as well. A closed lid or an empty battery still stops the machine, so the warning before sleep stays. Decide together with RV-16 | 25 §10, REQ-REL-013, D-17 | M1 list |
| CR-42 | **OWNER (which reading). Maximum hold contradicts itself.** 13 §4 rule 2 replaces max hold with time stop plus extension once the trail is set: Day 20 minutes instead of 60, Rapid 8 instead of 10. Rule 4c and T-FSM-060 say "max hold extended" | Rule 2 reads: the longer of `max_hold_minutes` and time stop plus extension. The other reading, the shorter time, would need rule 4c and T-FSM-060 changed instead | 13 §4, 08 | M1 list |
| CR-43 | **OWNER. When the soft stop may act.** V2: from the time stop (13 §4, 4b). V1: only after the time stop and its extension, 2 to 5 minutes later | The owner says which is meant. The shields were carried over as a kept feature, so the difference looks unintended | 13 §4, 08 | M1 list |
| CR-44 | **End of day.** REQ-ACC-013 and 09 name the physically settled classes, SPY and QQQ, for the forced exit before the close. For SPX with hold-to-settlement off no sentence says when it is sold. A position the owner manages is not sold (REQ-PRT-013) | Say that a system-managed SPXW long is exited in the same window unless its lane holds to settlement. Say on the screen that an owner-managed position is not sold, and alert the owner at the window | REQ-ACC-013, 09, 13, 17 | M1 list |
| CR-45 | **Time in force is never stated** for an entry, a target or a ladder order | State it per order class and add it to the capability matrix | 08, 13, 31 | M1 list |
| CR-46 | **Kill switch.** It stops entries and keeps positions (16); Flatten All is separate. V1's default closed everything | No change of behaviour. The confirm dialog says that positions stay open and offers Flatten All beside it | 28, docs/ui | M1 list |

## 3. Brokers and connection

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-47 | **Which account trades.** The settings name a venue only. A sign-in with several accounts has no rule; V1 takes the first | A setting for the account, required when the sign-in reports more than one. No default pick: entries stay blocked with a reason until it is chosen | 18, 19, 05 §5 | M2 list |
| CR-48 | **Paper or live.** No check compares the account reported at connect with `venue.{venue}.environment` | The adapter compares them and refuses READY on a mismatch, with a CRITICAL alert. The environment is never inferred from a port. M1b records what each venue reports (§12) | 31, 08, 16 | M2 list |
| CR-49 | **The IB Gateway port.** 18 has one port per environment (`venue.ibkr.port_paper` 4002, `venue.ibkr.port_live` 4001). REQ-UI-041 promises "a port choice that defaults to finding it" and the built Connect screen offers it; no text says what finding means | Keep the two settings of 18. REQ-UI-041 says what "finding it" means: the app uses the port that 18 holds for the account type the owner chose, and he types a port only when he changed it in IB Gateway. No scan of other ports. The default on the built screen stays; its help text names TWS and is corrected when the screen moves to the contract. A live port is used only after the owner's own choice of live | REQ-UI-041, 18, docs/ui | M2 list |
| CR-50 | **Broker heartbeat.** Entries are blocked when it is "late" (T-FSM-082); no number defines late, or when late becomes down | Settings for interval, late and down; the figures come from M1b (§12) | 18, 08 | M2 list |
| CR-51 | **A certification never expires.** A CERTIFIED cell has a date and an adapter commit and counts for ever | A cell counts for the adapter code of that cell and the broker interface version it ran against; a change to either makes it lapse. A lapsed cell blocks new entries only. It never blocks an action that reduces risk or protects an open position (REQ-SAF-004) | 31 | M2 list |
| CR-52 | **tastytrade session.** The adapter renews the quote token (T-CONF-030), but no text says when, or what happens when a renewal fails. Doctor checks "token expiry > 48 h" without naming the token; the quote token is reported to live 24 hours, so that check could never pass for it. No regular order check exists beside the stream | M1b measures the token lives (T-CONF-015, T-CONF-030). Doctor names its token and gets a threshold that token can meet. The renewal time and its failure rule are stated. Whether a regular order query is needed is decided from the M1b evidence | 25, 31, 11 §4a | M5 list |
| CR-53 | **The data provider before M5.** The shipped default of `routing.data_venue` is tastytrade, and the owner chooses M2's provider at the end of M1b (27, 31 §8), but the tastytrade adapter arrives in M5 | No shipped default: the setting is unset until the owner's choice in M1b, which task M1b-37 then writes. 27 says which milestone builds the data part of the tastytrade adapter if he chooses it for M2 | 18, 27 | M1b exit |
| CR-54 | **Margin on Portfolio.** 28 names a "risk summary"; margin used, margin requirement and excess liquidity are defined nowhere | Define them as display-only contract fields from the broker's account summary | 19, 28 | M2 list |
| CR-85 | **A broker sign-in that needs a redirect** has no path in an app with no listening socket (ADR-0025) | M1b shows which sign-in tastytrade needs. A redirect needs an ADR before it is built | 21, 31 | M5 list |
| CR-86 | **Paper or live control.** Two settings exist. Each broker has an account type (`venue.{venue}.environment`), chosen in the Connect dialog (REQ-UI-041). The platform has its own environment (`mode.environment`), switched by the command `mode.set_environment` under the conditions of 16 §5. The top bar shows the platform's as a pill (REQ-UI-003); no requirement says where the owner switches it | The two stay apart. The account type stays in Connect. The platform switch gets its own control at the environment pill, with the conditions of 16 §5: an explicit confirmation for live and a READY venue in the target environment. Linking a broker never switches the platform | 16 §5, 19, 28, docs/ui | M2 list |

## 4. Checks before an entry, and data

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-55 | **OWNER (one figure). Liquidity gate.** 28 §6 says it is kept and points to 12; 12 defines none and 18 has no setting | Define it: a largest bid-ask spread as a share of the mid, per lane, with its refusal reason. The owner sets the figure | 12, 18, 05 §5 | M1 list |
| CR-56 | **Age of the Greeks.** The strike is picked by the provider's delta; a time is stored and no age limit exists | A maximum age with a refusal reason; the figure follows the update rate M1b measures (T-CONF-023) | 11, 12, 18 | M1 list |
| CR-57 | **Which expiry a lane trades** is written nowhere, nor what happens when today has none | A lane trades the series that expires on its instrument's current session date; without one the outcome is NO_TRADE with a reason. The watched chain moves on at the calendar's session end | 12, 11 | M1 list |
| CR-58 | **OWNER, with Astra. Delta tolerance.** 12 says its table comes from V1; V1's values are now wider at two rows and have a late-session row | The table stands as V2's own parameters. The owner and Astra confirm the values; the words "from V1" go | 12 | M1 list |
| CR-59 | **Underlying history.** All underlying bars are deleted after 30 days: about 21 daily bars. A rule on the daily frame with a long average can never warm up. 10 §8 cites REQ-MD-007 for this, which is about option bars | A retention per frame that covers the longest warm-up the catalogue allows on it, with its own requirement | 10 §8, 11, 01 | M1 list |

## 5. The rule builder

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-60 | **OWNER, with Astra. More V1 conditions without a block.** CR-24 is open with five. The owner's newest V1 strategies also use: price against the Hull MA; a condition on an earlier candle; indicators on Heikin-Ashi closes; SMA against SMA or EMA with the first pullback; break and retest on the underlying and the previous day's high and low; three more strike trigger modes; two VOG guards (fade, required move); a 4-hour frame | Join them to CR-24. The owner marks, with Astra, which a first live strategy needs. Each accepted one becomes a block with a definition, a truth table and golden tests (12 §9.2, §10) and a registered hypothesis (32 §7). The others are recorded as not offered. M1 needs only the blocks of its slice | 12 §2, §9.2 | M1 list (slice), M3 list (rest) |
| CR-87 | **OWNER, with Astra. Three V1 lane behaviours.** They are not conditions, so no block can hold them: a setup that stays armed for some minutes while VOG checks again (V2 suppresses a refused strike for a cooldown, REQ-SIG-009); several scanners that must all fire within a window; a longer wait after a losing trade (V2 has one cooldown, REQ-SIG-013) | Each is a change to the lane rules of 12, decided one by one. None is recommended before a registered study asks for it | 12, 18 | M3 list |
| CR-61 | **Names that promise V1.** The `spy_5pt_move` templates carry a V1 name; V1's rule used ES, which is out of scope. 28 §6 says Fib and SMI scanners are ported; the catalogue has neither | Rename the templates after what they test. Correct the line of 28 §6 | 12, 28 §6 | now |

## 6. Wealth plan rules (decision D-28, due before M6)

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-62 | **OWNER (D-28). A week completes too early.** "Advances when book capital reaches the week's T3" (15 §2). In plan WM235K the T3 of week 8 is 37,217 and its Start is 41,010, because T3 counts only the traded part. As written, the later weeks would complete at once | A week completes at its EndWeek figure. The worked example of each plan (REQ-WM-014) includes a week with a held amount | 15 §2, 08 | M6 list |
| CR-63 | **OWNER (D-28). Roll day, falling back, withdrawal.** V2 rolls on Monday, also after a losing week. It has no rule for a book that falls below the week's Start. A withdrawal is an owner command, while REQ-WM-014 lists withdrawal among the plan's rules. V1: no calendar, falls back, withdraws by itself | Advance by reaching the figure only, with no calendar roll. Below the week's Start the page shows the week the book has reached. A withdrawal stays an owner command, and the plan's figure is shown beside it as the planned amount. A plan never moves money | 15, 08 (T-FSM-179, T-FSM-180), REQ-WM-011, REQ-WM-014, 18 | M6 list |
| CR-64 | **The plan of a trade.** No rule fixes the plan at entry and stores it on the trade. The plan of a manual single-leg trade is not stated | The plan is fixed at entry and stored: the lane's plan for an automated trade, the ticket's choice for a manual trade or a spread, "none" allowed | 15, 14, 19, 10 | the list that first writes a wealth posting |
| CR-65 | **OWNER. Plan books kept apart.** A wealth posting names a plan and no environment or account. Paper results could enter a live plan's book, and "real money only" is not defined against a paper account | Two options: (a) one book per plan and account, so a change of broker starts a new book; (b) one book per plan and environment, each posting storing its account, so a plan continues across brokers and paper never mixes with live. Recommended: (b). It still has to say: whether a paper account has a book at all, and that such a book is practice and never "real money" (15 §2, REQ-WM-003); that the opening balance, the owner's postings and the `wealth_drift` check (15 §7) are per plan and environment; and how the one setting `wealth.active_plan` reads across both. Dry Run and simulated trades never post (REQ-WM-005) | 15, 10, 18, 19, REQ-WM-003 | the list that first writes a wealth posting |
| CR-97 | **OWNER. The stages of a plan live in a file, not in the database.** The owner asked on 2026-12-24 that the stages of every plan are tracked through the database, with the whole wealth model there. As frozen, the ladder of a plan is a shipped data file and "the plan file is the truth" (15 §1, REQ-WM-001, REQ-WM-014). The database holds only the postings, and the week a plan is in is worked out from them (08). No record says which version of a ladder a week was tracked against, so an update that changes a file, or the owner's edited copy, would move the targets under weeks already tracked | The plan is installed into the database once, as a versioned record: one row per stage with every column, its rules and its worked example. From then on the database is the only source the engine reads; the shipped file is only what the installer loads, as for a template (REQ-STU-017). Every posting and every week names the plan version it was tracked against. The install is a journal record that carries the whole plan, so a rebuild reproduces it. A changed ladder, by the owner or by an update, is a new version: it never rewrites a tracked week, and it becomes the one in use only by the owner's own choice. The week a plan is in and the statement of each completed week are stored rows, rebuilt from the journal and compared with it. A test compares the installed rows with the shipped file. Added on 2026-12-24, after decision D-50 | 15 §1, §8, 10 §3a (its sentence that wealth plans are not stored in a database), 08, 04 §9, REQ-WM-001, REQ-WM-014, ADR-0024 point 5 | the list that first writes a wealth posting |

## 7. Risk limits (decision D-41, due before M1 ends)

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-66 | **OWNER. The default figures.** Besides the six of D-41: V2's shipped defaults allow 5 open positions with manual trades counted (V1: 1 automated), 50 contracts an order (V1 live: 5), and a daily loss of $1,000 with open loss counted | The owner sets each figure. None is recommended here | 18, 30 | M1 exit |
| CR-67 | **OWNER. Controls beyond the daily loss limit.** The daily limit starts again each day. V2 has no limit on trades a day, no pause after losses in a row and no smaller size after losses. V1 has all three in some form | Each such control only blocks, which fits 30 §4. The owner says which he wants; each becomes a rail with a setting and a refusal reason. A control that changes the size is not recommended: size has one rule (REQ-RSK-002) | 30 §4, 18 | M1 exit |
| CR-68 | **OWNER. After a strategy is approved for live.** Nothing watches an approved version. V1 pauses a strategy whose results fall well below its backtest, and has a small-size live stage | The forward report keeps running after approval and alerts the owner when live results leave the range of the registered study. Whether it also pauses the version, and whether a small-size stage exists, is the owner's | 32, 16 §8 | M3 list |

## 8. Spreads (due before the M4 task list)

| Id | Finding | Recommendation | Touches |
|---|---|---|---|
| CR-69 | **OWNER. A close that cannot fill.** Every exit closes as a native combo (14 §4). V1 found that an IBKR combo close does not fill when a far long leg has no bid, and closes the short legs alone. In V2 buying back one leg is off by default and enabled by the owner per venue and account (D-20, REQ-SPR-012), and its capability row is not tested yet (T-CONF-018) | Record the case in M1b if it is seen (§12). A leg-by-leg close as a fallback would change D-20 and 14 §4 and §7; the owner decides after the M1b evidence | 14, 31, D-20 |
| CR-70 | **Some whole spreads fill.** 14 covers legs out of ratio, not 4 of 10 spreads filled in ratio | Exits arm for the filled spreads; a reprice or cancel acts on the remainder; a partly filled close continues for the rest | 14, 08 |
| CR-71 | **OWNER. Manual spreads and automatic exits.** V2 has only manual spreads, applies all five automatic exits to them, and reprices and then cancels the owner's entry. REQ-PRT-013 gives an owner-managed position no automatic close | A management policy per spread, chosen in the ticket, as for single-leg positions. Repricing the owner's typed limit only when the ticket asks for it | 14, 19 |
| CR-72 | **OWNER (figures). One stop level for every structure.** 100% of credit; for a debit structure that acts only at zero (14 §4) | A stop level per kind of structure. The owner sets the figures | 14, 18 |
| CR-73 | **An exit acts on one quote.** No text says which price a spread exit reads, how long a breach or a stop must last, or what the breach shield does while the underlying is stale | Every exit reads qualified quotes of every leg (REQ-MD-015). A leg without one, such as a far long leg with no bid (CR-69), must not silence a rule: the text says for each exit what it reads then, as 13 §4 does for the single-leg stop, and a CRITICAL alert is raised. A confirmation time for the stop and the breach. A stale underlying suspends only the two rules that read it, the breach shield and the gamma distance, and raises an alert. Take-profit and stop-loss continue on the leg quotes. The end-of-day close is a matter of time, not of a quote, and always runs (REQ-SAF-004) | 14, 08, 18 |
| CR-74 | **OWNER. Gamma shield.** It closes "within the configured distance" (14 §4); no setting holds the distance. V1 closes every system-managed spread in the window, wherever its strikes are | Two options: add the setting, or close in the window without a distance. Recommended: add the setting, which keeps the frozen rule | 14, 18 |
| CR-75 | **No limit on open spreads**, although 30 §4 speaks of their own count | A setting for the count, with its refusal reason | 14, 18, 30 §4 |
| CR-88 | **A stop while the owner's limit close rests.** 14 refuses a second close; no text says what a stop or breach then does | The resting close is cancelled, the cancel is confirmed, and only then the stop's close is sent for the remaining units. A cancel that is not confirmed makes the order UNKNOWN: nothing new is sent and a CRITICAL alert is raised. Never two closes at once | 14, 08 |
| CR-89 | **Straddles and strangles.** REQ-SPR-001 requires them (off by default); M4 lists verticals and iron condors | M4, after verticals and iron condors and behind their own switch: they use the same combo path, and their scenarios and capability cells join the exit of M4. One rule comes first: 14 §5 bounds a close price by `width`, the strike distance of the widest vertical (14 §2), and these two structures have no vertical, so their close-price rule is stated before they are built | 27, 31, 14 §5, REQ-SPR-005, 26 |

## 9. Research (due before the M3 task list)

| Id | Finding | Recommendation | Touches |
|---|---|---|---|
| CR-76 | **Starting capital of a simulated run.** Size comes from the account's equity. A backtest, or a Dry Run with no linked account, has none | An explicit input of the run, recorded with it. Never a hidden default | 33, 16, 30 §3 |
| CR-77 | **V1's results are not evidence.** V1's backtests model option prices and by default raise every win to at least +30% and set every loss to −50% | Say in 32 that no V1 backtest or simulation figure is evidence or may be shown for a V2 strategy. ADR-0026 and ADR-0027 already imply it | 32, 17b |
| CR-78 | **OWNER. Option history for research (Q6).** V2 records its own sessions from M2. V1 archives SPX 0DTE option bars since about 2026-10-31 | Do not use V1's archive: it holds bars, the fill model needs quotes, and V1 is off limits. Answer Q6 from what M1b measures (T-CONF-029) | 32, 33 |
| CR-79 | **OWNER. Research screen and tools.** 33 §4 says the UI can start a run and read a report; ADR-0020 defers the page and 28 has none. D-14 says research moved into V2.0; ADR-0027 names three rows. A stress test, failure blocks, a tool to fetch underlying history and a command to stop a run have no home. 19 says 33 defines the fields of a run; 33 shows an example only | The owner says whether M3 has a page or runs from `cargo xtask` only. 33 then says the same as 28, lists the fields, and names which research features are in V2.0 | 33, 28, 19, 01 §1 |

## 10. Operations, accounting and alerts

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-80 | **OWNER. Commands from the phone.** V1 takes status, stop and close-all by Telegram. V2 has no inbound path by design (REQ-SEC-002, test AT-36). Away from the computer the owner can act only in the broker's own app | Keep the rule. Name the loss in the "Not in V2.0" list of 01 §1 so that it is a recorded decision | 01 §1 | M6 list |
| CR-81 | **Backups that survive the computer.** Backups sit in the app's folder, their key is in this computer's keychain, and they run once a day. A lost computer loses the history. No milestone names who builds backups or the updater | A second location chosen by the owner, a recovery key the owner keeps, and a restore on another computer as a drill of M7. The ADR that builds backups already has compression and encryption to choose (ADR-0036); it also sets the frequency. The M1 list names the milestone | 10 §5, 21 §2, 25, 27 | M1 list (the milestone), M7 list (the drill) |
| CR-82 | **Ending a mismatch.** 09 §6 says the owner decides when history cannot explain a difference with the broker. 19 has no such command | An owner command with re-authentication that records the resolution, like `orders.owner_resolution` | 19, 09, 21 §5 | M2 list |
| CR-83 | **Four errors in the alert text.** The duplicate key has no recipient, so a second recipient gets nothing (REQ-ALR-008). Five alert keys of 17 §3 are missing from the catalogue of 17 §8. `shield.action` is CRITICAL in §8 and sits in the trade lane in §3. The warning before the computer sleeps is "CRITICAL `doctor.warning`" in 25 §10, while 17 §3 lists that key as WARNING, info lane, shown in the app only | The key includes the recipient. The five keys enter the catalogue. `shield.action` moves to the critical lane. The warning before sleep gets its own key in the critical lane, on every channel; CR-41 relies on it | 17, 25 §10, 10 | now |
| CR-90 | **Alert design that is open.** Bounce and unsubscribe; the template registry and editor; a rate per scanner; alert health; the alert screens. Quiet hours and escalation have settings in 18 and no text in 17. A full queue records SUPPRESSED (17 §1) with no exception for the critical lane, and acknowledging an alert has no journal event. Eight templates marked "(new)" in 17 §8 have no lane, channel or must-not-claim text | One design pass when M6 is planned. It keeps two rules. A critical alert is never suppressed by quiet hours: 18 says so, and AT-22 is corrected to match. A critical alert is never dropped for a full queue: this changes REQ-ALR-003, which today records every alert of a full queue as SUPPRESSED | 17, 18, 26, REQ-ALR-003 | M6 list |
| CR-84 | **Owner password.** No way to change it | A change with re-authentication | 19, 21 | M1 list |
| CR-91 | **A journal commit that hangs** without an error is only a reported latency. 20 allows exactly four HALT invariants (ADR-0030), and a hang is none of them | A hang beyond a stated time counts as a failed append, so it is covered by `journal_append_failures`. Three conditions belong to the rule. Nothing that waits on the hung commit is ever released to a broker, also not when the commit completes later. The check runs on another thread than the writer it watches (RV-17). And `emergency.log` is written by that same journal writer today (10 §6), so the rule names a writer for risk-reducing commands that the hang does not block. This amends ADR-0030 and ADR-0031 | 20, 10 §2, §6, ADR-0030, ADR-0031 | M1 list |
| CR-92 | **VIX at entry.** Results by VIX at entry are specified (28 §5); no field stores it | A field on the trade | 10, 19 | M1 list |
| CR-93 | **A broker's own reject text** is not said to be stored and shown | It is stored on the order and shown with the reason code | 10, 19 | M1 list |
| CR-94 | **Three display items of the parity register.** The option chart shows 2-minute candles only (REQ-UI-024), while 5- and 15-minute option bars are kept (11 §4). A Greeks and IV inspector beyond delta has no requirement. A latency view exists: "latency per stage" in Diagnostics (REQ-UI-014) | Latency: covered, no change. More frames on the option chart would change REQ-UI-024, and an inspector would be a new requirement: each is raised as a change when its page moves to the contract, if the owner wants it | REQ-UI-024, 28, docs/ui | that page's list |
| CR-95 | **The entry gate of M1 blocks itself.** M1 needs `UI_PROTOTYPE_APPROVED`, which needs addition A13, the session player (REQ-UI-049). A13 is built in M1, and the mock it would be built on is frozen (ADR-0028) | A13 leaves the gate and becomes an exit condition of M1. This changes a milestone gate | REQ-UI-049, 27, docs/ui | M1 list |
| CR-96 | **The account growth curve has no source.** Portfolio shows it (`portfolio.growth`, 19). No table holds a history of the broker's account summary, and 10 does not say what the curve is built from | Built from the ledger: the running final result of the account's trades, from the first trade the journal holds. The curve is named for what it shows, trade results and not account value, because deposits and withdrawals are not in it. Only the latest broker summary is kept, and 10 says so. The curve never shows history the journal does not hold | 10, 19, 28 | M1 list |

## 11. Corrections of text (now)

Each line names two texts that disagree and the one outcome proposed.

| Id | Texts | Correction |
|---|---|---|
| W-01 | 07 §4 and T-FSM-125 say "an automated lane is sized"; the automated spread lane is not in V2.0 (ADR-0035) | Remove the phrase |
| W-02 | 28 §2 sends a spread's result to the plan "their lane" names; 14, 15 and REQ-SPR-010 say the plan chosen in the ticket | 28 §2 follows REQ-SPR-010 |
| W-03 | Re-authentication: 21 §5 has "enabling automatic buyback" and no Studio restore; 19 §1 has `studio.restore` and no buyback | One list holding both, in 21 §5; 19 §1 points to it |
| W-04 | Scenario 34 of 26 buys back a naked short; REQ-SPR-012 has that off by default | The scenario states that the buyback is enabled |
| W-05 | REQ-RSK-007 says "every rail"; 30 §6 leaves out the per-trade risk budget | The requirement names the exception |
| W-06 | 28 says Manual "keeps" V1's spread ticket; REQ-UI-009 and REQ-UI-015 say MAY | 28 follows the requirements |
| W-07 | 28 lists "HTML export" as not provided; REQ-UI-031 requires it for the spread history | 28 names the export it means and keeps the one of REQ-UI-031 |
| W-08 | Alert severities differ between 17 §3 and §8: `vog.insufficient` WARNING and INFO, `shield.action` WARNING and CRITICAL | The catalogue of §8 holds: INFO and CRITICAL |
| W-09 | `alerts.mask_account` can be switched off; REQ-ALR-005 says account numbers SHALL be masked | The setting goes |
| W-10 | `backups.daily_time_et` (18) against "17:30 in `owner.timezone`" (25 §8) | The setting is renamed without the zone and read in `owner.timezone` |
| W-11 | Seven deferred features are deferred only through D-14, whose list left the tree; 01 §1 does not name them | 01 §1 names them |
| W-12 | The updater never offers an owner build (25), D-42 is open, and M7 needs update drills | 25 says that an owner build is updated by installing the next one by hand, until D-42 is decided |

## 12. Additions to the capability spike (M1b)

The M1b task list is approved (D-48). These measurements would be added to it. The ones that
place an order run on the IBKR paper account and the tastytrade sandbox only, under the rules the
list already has.

| For | Measurement |
|---|---|
| CR-30 | Ten sessions of two-minute history for one option contract, per provider; the time to fill one instrument's scan window (with T-CONF-028) |
| CR-32 | The real interval between option quote updates, per provider (with T-CONF-021) |
| CR-36 | A new row, T-CONF-032: is a sell accepted while a buy on the same contract works? |
| CR-40 | T-CONF-017 is already in tasks M1b-20 and M1b-25. Its scope grows: a resting stop on a long option, and a link by which only one of two sells can fill |
| CR-48 | What each venue reports about paper or live at connect |
| CR-50 | The broker's own keep-alive, and how a dead connection shows |
| CR-69 | A combo close while a long leg has no bid, recorded if it is seen |

## 13. The lower-rated rows

The look also recorded 127 differences rated medium or low: 69 with no rule in V2 and 58 with
another value. They were checked by script, not one by one. Nothing changes in the specification
on their account. The author of each milestone's task list reads the rows of that milestone's
area in the working paper and raises any that needs a decision.

## 14. What the owner is asked

1. **The rows without OWNER, and §11:** "Apply as recommended", or name the rows to change.
2. **OWNER rows that carry a recommendation** (accept it or change it):
   - before the M1 task list: CR-41 (sleep), CR-42 (maximum hold);
   - before M1 ends: CR-31 (the plan does not set the size);
   - before the first wealth posting: CR-65 (plan books), CR-97 (the stages of a plan in the
     database);
   - at their milestone: CR-78 and CR-87 (M3), CR-74 (M4), CR-62, CR-63 and CR-80 (M6).
3. **OWNER rows that need the owner's own words:**
   - before the M1 task list: CR-39 and CR-55 (figures), CR-43 (soft stop), CR-58 (delta
     tolerance), CR-60 (which blocks the first slice needs);
   - before M1 ends: CR-66 and CR-67 (risk figures and controls);
   - after M1b: CR-40 (the app is not running), CR-69 (a spread close that cannot fill);
   - at their milestone: CR-68 (after approval), CR-71 and CR-72 (spreads), CR-79 (research page).
4. **The additions of §12** to the M1b task list.

M0 does not wait for any of this.

## 15. Review

Claude Opus 5.6 read this register twice on 2026-12-24, read-only and without access to V1, and
checked the rows against the specification text.

**First read:** 4 blockers, 10 major and 9 minor points. Each was checked against the text.

- CR-37 could have sent a second sell or looped; it now needs terminal evidence and has an end.
- CR-73 would have suspended every spread exit on a stale underlying; it now suspends only the
  two rules that read the underlying.
- CR-69 called the buyback of one leg certified; it is not tested, and the row is now the
  owner's (D-20).
- CR-36 left the unconfirmed cancel, a fill during the cancel and averaging without a rule.
- CR-41 changes the signed decision D-17 and now says so. CR-53 no longer picks a data provider
  for the owner. CR-91 names ADR-0030. CR-51 no longer lets a lapsed certification touch
  protection. CR-38, CR-52 and CR-88 are corrected.
- Nine more rows are marked OWNER. Bundled rows are split (CR-85 to CR-93). CR-94 holds three
  items the draft had left out, and CR-95 came from §11, which now holds only corrections with
  one outcome.

**Second read,** of the corrected text: 19 of the 23 points resolved, 4 resolved in part, and 11
new points.

- CR-91: a hung commit may still complete, so nothing that waits on it is ever released, and the
  emergency log needs a writer the hang does not block.
- CR-73: a leg without a qualified quote would have silenced the stop.
- CR-37: a market order that simply stays working gave no terminal evidence; it is now cancelled
  after a waiting time.
- CR-94 said that three items lack a requirement; two have one.
- CR-49 keeps the default the built screen offers and defines it. CR-90 names the requirement it
  changes. CR-83 gains two alert errors. CR-65, CR-74, CR-86, CR-88, CR-89, the introduction, §12
  and §14 are corrected. The source of the growth curve moved from §11 to CR-96.

**Third read,** of the second round's changes only: 12 of its 15 points resolved, and three rows
corrected once more. CR-86 had merged the account type of a broker with the platform's
environment; they are two settings and stay apart. CR-96 is due before the M1 list, because
Portfolio moves to the contract in M1, and the curve is named as trade results. CR-89 names the
close-price rule that straddles and strangles lack. These last three corrections were not read
again.

**Limits.** The reviewer did not read the 571 rows of the working paper, so it could not confirm
that every high-rated row reached this register, and the V1 facts in the rows rest on that paper.
