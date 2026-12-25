# Decision sheet: everything that waits for the owner

**Status:** Parts A and B ACCEPTED as recommended on 2026-12-24, by the owner's delegation (below), except CR-31, which his second answer reopened and which he then decided as way (b) (D-58); Parts C and D wait for the owner · **Written by:** Claude Fable 5.2 · **Checked by:** Claude Opus 5.6 on 2026-12-24, row by row against the registers; its 14 findings are worked in; read a second time the same day, three major and twelve minor points, worked in by Claude Opus 5.6 in another session and not read again · **Decides:** Veera
**Date:** 2026-12-24

This sheet changes no text and adds two things that stand in no register: the row on the live
manual route (B1) and the second way of CR-31 (B3). Otherwise it is one index over the three change registers, the
decision register (`docs/adr/README.md`) and the choices made in the M0 pull requests, sorted by
who decides and by when the answer is needed. **A line here is shorter than its row. The row in
its register is what you accept**; where a row has a cost or a condition, this sheet names it.

- UI: `2026-12-24-ui-and-controls-register.md` (CR-98 … CR-138)
- First use: `2026-12-24-first-use-register.md` (CR-139 … CR-197)
- V1: `2026-12-24-v1-comparison-register.md` (CR-30 … CR-97)

**How to answer.** One line is enough: "Part B as recommended", or name the rows you want
otherwise. Part C needs your own words. No code or test relies on a row until its text is
written, reviewed and frozen by you. The one exception is the last line of Part A: choices made
inside approved M0 tasks are built, and each is named in its pull request.

## The owner's answer, 2026-12-24

Asked for his answers to this sheet, the owner wrote: "pls answer behalf of me u have best know
this project standards institutiinla grade purpose precisison".

How that is read, and its limits:

- **Part B is accepted as recommended, row by row,** the Go Live rows, the live manual route and
  the conflict of B4 included. Where a row changes something the owner signed or accepted, it
  says so in bold; those are: CR-41 and CR-177 (D-17), CR-103 (CR-46), CR-187 (D-27, ADR-0015,
  REQ-DRY-001), the live manual route (REQ-DRY-009, DRY-9, 21 §5 and one sentence of CR-101),
  CR-165 (ADR-0021, CR-53), CR-181 (one sentence of ADR-0037), CR-193 and CR-194 (CR-81), CR-156
  (the date of CR-76), and B4 (task M0-08 of the approved M0 list). Eight rows add to the approved
  M1b list (D-48): CR-139, CR-160, CR-169, CR-171, CR-184, CR-185, CR-188 and CR-190.
- **Two questions of Part D are answered for him:** M1b-04, the repository stays readable by
  anyone for now (rule B3 keeps account numbers, secrets, prices and quotes out of it either
  way); and M1b-08, the spike folder is `/Users/veera/Intellect-V2-M1b`, created when M1b starts,
  and this Mac is kept awake only while a run is in progress, with no system setting changed.
  That disk has 25 GiB free today, which a full-day capture may not fit; the first capture is
  measured before a full day is recorded.
- **Not answered for him, because no one else can:** the freeze word for any changed text (it is
  the check on the author's own work); every risk figure of Part C; the facts only he has (Q6,
  what V1 uses); credentials; Go Live and the live approval of a strategy.
- He can overrule any row by naming it, now or at the freeze that carries its text. Until that
  freeze no code or test relies on a row.

**His second answer, the same day,** on the points left to him (spelling tidied):

| He wrote | How it is recorded |
|---|---|
| "As per the wealth model we need to deploy the capital" | **CR-31 is open again.** It was accepted by delegation as "a plan tracks and never sizes" (ADR-0024, REQ-WM-003, REQ-WM-015, REQ-RSK-008, `CLAUDE.md` §5 rule 7). His words point the other way. The question was put to him in a shorter form than part B3 has it, and he chose way (b) the same day (D-58 names what was left out); the frozen text stands until a renewed freeze |
| "Shields I will configure from the UI: time based stops and stop losses, max hold etc." | As specified: these are settings he edits. He gave no figure, so the figures of Part C stay open |
| IBKR data: "IBKR Gateway already with data" | Q6, first answer, in part: data reaches the account through the Gateway. **Still open:** which subscriptions it holds (OPRA, the Cboe indexes) and whether they are enabled for the API. M1b-10 needs them |
| tastytrade data stream: "Yes, ready" | Q6, second answer: yes |
| Direct DXFeed subscription: "Yes, data coming" | Q6, third answer: yes. **Still open:** whether the subscription is his own with DXFeed, or the DXFeed data that comes with tastytrade. A direct one is not among the choices of ADR-0021, which are linked brokers, and has no test in the M1b list |
| Older option data: "IBKR and DXFeed both; based on our config we can choose from the UI which can be the data feed and who can be the execution" | Q6, fourth answer: both. The two choices in the UI are ADR-0021 as frozen, between linked brokers. 31 §5 notes that IBKR's documentation says it serves no history for expired options; M1b measures it (T-CONF-029) |
| "We can refer [to V1] for connections" | An offer, not used. Rule 11 of `CLAUDE.md` stands: no agent opens V1, and the spike uses its own sign-in, port and client id (B15). M1b-03 stays his |

## Part A. Taken as recommended, under your instruction

On 2026-12-24 you wrote: "dont wait for me u take best decision as we already has deepth plan
specs". I read that as: engineering and specification-detail points with one recommendation are
taken as recommended, written down, and shown to you at the freeze that covers them. You can
overrule any row there, or now by naming it. A row that touches live trading, Dry Run, the kill
switch, sign-in recovery, a restore, or something you already accepted or approved is not here:
it is in Part B.

| What | Rows | Written before |
|---|---|---|
| UI register, rules the specification lacks | CR-118, CR-119, CR-127, CR-128 | the M1 list |
| UI register, system controls ⚑ | CR-99, CR-100, CR-104, CR-105, CR-106, CR-117 | the M1 list; CR-105 with CR-41; the three spread settings of CR-117 with the M4 list |
| UI register, screens as built (they go to the gap table of `docs/ui/PAGES.md`; no screen changes before its milestone) | CR-107 … CR-111, CR-113, CR-120 … CR-125, CR-129 … CR-134; CR-138 is a correction of a document | the M1 list |
| First-use register, rows without OWNER that change nothing you accepted | CR-140, CR-141, CR-143, CR-144, CR-146, CR-148 … CR-150, CR-157 … CR-159, CR-162, CR-163, CR-170, CR-173, CR-175, CR-176, CR-178 … CR-180, CR-182, CR-189, CR-191, CR-192, CR-195 … CR-197 | the list each row names. CR-141 and CR-143 come first, at the M0 exit report; CR-140 and CR-141 also "before a build leaves your hands" |
| Choices made inside M0 tasks | Listed in each M0 pull request under "For the owner" | already built |

**Rows of this part that build on another row.** Such a row is written together with that row or
after it. Most of the rows named were accepted the same day; CR-40 (Part C) is still open: CR-99, CR-100, CR-105 and CR-106 (they build on CR-98;
CR-105 also on CR-41); CR-157 (on CR-156); CR-170 (on CR-102 and CR-116); the Telegram half of
CR-175 (on CR-172); CR-196 (on CR-41); CR-149 (it names CR-145 and CR-193); and CR-144, CR-158
and CR-189, each on the open row it names.

**Four of these rows are about sign-in and stored secrets,** named so that you see them: CR-148
(a secret store that is missing, locked or refuses), CR-149 (what counts as a first run), CR-150
(password, attempt limit and TOTP), CR-175 (storing and replacing a channel's secret; it changes
an approved interface, so it gets a decision record). No agent enters a credential in any of
them.

**CR-170 (Disconnect and Remove a broker) touches a live account,** named so that you see it. Both
are refused unless the account is flat. If the broker cannot be reached, you may confirm past it for
a live account with records in the journal only once every option contract held there has expired,
after a confirmation that names each record and any stock that may have been delivered.

⚑ These six close gaps in Restart, Shutdown, the restart protection and the settings that act on
an open trade. In short: one way to stop and one way to start (CR-99). A confirmation that names
what stops with the engine, asked always inside the session window and outside it whenever a
position or an order exists; no setting can turn it off (CR-100, CR-104). An alert when the
engine stops with a position open; after a crash or a power cut that alert can come only at the
next start, not at the moment it happens (CR-106). When the computer itself shuts down or you log
out, the planned stop runs only as far as it gets in the time the system gives (CR-105). Four exit settings that an open trade keeps as
it was entered with (CR-117); the waits of order handling still act on an open trade, and three
spread settings are left to the M4 list. They are marked because they are the controls you asked
to be built most solidly; you will see their exact words at the freeze.

Four M0 choices are worth your eye, because they are costly to change later:

1. **The journal formats of pull request #23** (event number 1 and schema version 1, the bytes of
   the baseline key, the order of the payload fields) are permanent from the first build that
   writes a journal (M0-22). ADR-0038 changes one of them before that.
2. **The start check fails closed** (#32): if the screens cannot verify the engine's contract,
   the app does not start. There is no time limit while it waits.
3. **A refusal quotes the refused value** (#26). From M1 a refusal must never quote a secret; the
   M1 list gets a test for it.
4. **Development tools carry 13 known advisories** (found at #31; none in what ships:
   `npm audit --omit=dev` is clean). The fixes are major upgrades of two test tools, so they are
   a task of their own at the M0 exit, not done in passing.

## Part B. Yours, each with a recommendation

Answered on 2026-12-24: taken as recommended, by the owner's delegation (see above). The text
of each row is written next, read by a model that did not write it, and shown to the owner at
the freeze that carries it.

### B1. Needed before the M1 task list

| Row | Question | Recommended, with its cost |
|---|---|---|
| CR-98 | What Shutdown, Quit from the tray and the first half of Restart do | One stop sequence. New exposure is refused. Every working entry order is cancelled and the broker's confirmation awaited. A running exit runs to its end. Orders that reduce risk and rest at the broker stay. Each open position is then covered by a resting target or **named to you as unprotected**. An alert is sent and a last journal record written. If it cannot finish in time **the app does not quit**: you choose Quit anyway or Keep running. **An order whose state is unknown, or a broker that is down, is named at once and not waited for,** so the app can quit with an order that may still fill |
| CR-101 | The way back to real automated orders | One door, Go Live, with the password and the typed account names. Every switch into live lands in Dry Run. In live the Dry Run switch can only turn Dry Run on. (What this row says about the live manual route is the next row) |
| New, from the independent review of ADR-0038 | **May a settings change set the live manual route to the real account?** The frozen text allows it with the password (REQ-DRY-009, 16 §2 DRY-9, 21 §5), and the first real manual order after it still needs the route confirmation. REQ-DRY-001 can be read the other way: out of the start state only through Go Live. CR-101 as written keeps the settings way | Only through Go Live, as for automated orders. This **replaces the sentence of CR-101 that keeps the settings way**, and changes REQ-DRY-009, DRY-9 and 21 §5. The other way is the frozen text: password in settings, then the route confirmation. ADR-0038 decides neither; M0 builds none of it |
| CR-102 | Switching the environment with a position open. (The register dates it to the M2 list; the settings rules of ADR-0038 need its meaning of "flat" for M1) | The environment changes only when the one being left is flat, and what the engine cannot see is not flat. **One way out is kept:** you may confirm past a broker that cannot be reached; if the journal holds exposure there, that is allowed for a paper account only, and with live exposure it stays refused |
| CR-103 | The kill switch | Engaging acts at once, with no question. **This replaces the question before engaging that you accepted in CR-46**; its message (positions stay open, with Flatten All beside it) comes right after. Releasing asks one confirmation and no password. The control sits in the top bar of every page |
| CR-112 | The top bar (changes pages you approved) | The controls go into one top bar; the brand, the pill and the page links leave every page header |
| CR-126 | The market-context strip | It lives on the Options page and the Decisions tab of Trade Story, **not on the Dashboard**, where REQ-UI-036 now asks for it; the Dashboard keeps option-data readiness and one link |
| CR-41 | The computer falls asleep | **Amends your signed D-17.** In ATTENDED too, the app keeps the computer awake while a position or a working order exists, on battery as well. A closed lid or an empty battery still stops it, so the warning before sleep stays |
| CR-42 | Maximum hold contradicts itself | The longer of the two times: `max_hold_minutes`, or time stop plus extension |
| CR-145 | An update by hand that fails | The app restores its data and names the build to reinstall; it does not put the older program back by itself. **The older installer must be at hand before the update** |
| CR-151 | A forgotten password or a lost TOTP device | A recovery code shown once when the owner is created. **You must write it down and keep it safe.** It sets a new password and switches TOTP off, never serves for Go Live or Resume, and a reset returns live to its start-safe state. If the computer's secret store itself is lost, the code does not help until the text of CR-81 exists |
| CR-152, CR-153 | The sign-in page (approved by you) | Drop the username; the footer says only what is true and names no broker |
| CR-154 | Where the first-run set-up list shows | A screen before the Dashboard |
| CR-155 | The empty app names no next step (adds a link to approved pages) | An empty page names the next step and links to it. A broker that is not linked raises no standing block |
| CR-156 | Something to play before a broker is linked | One synthetic sample day ships with the app, labelled synthetic wherever it shows. It needs the text of the accepted row CR-76 at the M1 list instead of the M3 list |
| CR-166 | First run ends with no paper account (tastytrade alone, or no broker) | Paper Dry Run is set ON and the paper manual route to the simulator. Turning either the other way with no ready paper account is refused |
| CR-167 | A strategy without a live approval on a paper account | It may send paper orders, **only** when it is switched on, paper Dry Run is off, and the broker itself has reported the account as paper; until then the simulator. Nothing changes for live |
| CR-181 | When the in-app alert path is built | In M1: the inbox, acknowledging and the count in the top bar. Telegram and email stay in M6. **Replaces one sentence of ADR-0037** |
| CR-183 | Today's session is not in the contract | The engine publishes it per instrument (open, closed, holiday, early close, next open); the sign-in page's own clock goes when that page moves to the contract |
| CR-193 | A restore you ask for (adds to the accepted row CR-81) | It is a stop and a start with the file swapped between; it asks for the password, and TOTP when enabled; it is refused unless flat, with the exceptions the row lists for a HALTED engine. **Cost: every active strategy comes back PAUSED, no live approval is in force, and a position opened since the backup comes back without target or stop until you assign them.** Read the row: it is long |
| CR-194 | A restore on another computer (adds to CR-81) | Offered at first run with the recovery key, which stands in for the password; you then set password and TOTP again. The app starts with the kill switch engaged. Every broker and channel stays off until you link it again there, and you first confirm that the app on the other computer is stopped |

**Go Live: five rows to decide together** (the register asks that CR-168, CR-185 and CR-187 are
decided as one).

| Row | Question | Recommended, with its cost |
|---|---|---|
| CR-185 | Go Live before the open | As frozen: Go Live needs the safety state NORMAL, in one wording everywhere. Before the open it is refused **when that state is not NORMAL**, for example while no prices arrive yet, and the refusal says the market is closed and when to try again. Cost: possibly a Go Live only after the open. M1b measures what each feed sends before the open |
| CR-187 | A Go Live that outlives the day when the app is only hidden | Go Live ends with the trading day. **Cost: a Go Live every trading day, in the UNATTENDED mode too; with CR-185 as recommended possibly only after the open, so real automated entries in the first minutes are missed; and the route confirmation of CR-168 once a day. It amends D-27, ADR-0015 and REQ-DRY-001** |
| CR-168 | The first real manual order after a Go Live | Choosing the real account inside Go Live is a route change, not the confirmation: the route confirmation stays a separate step. Cost: one confirmation after every Go Live. It can be given before the first order, on the Manual page |
| CR-186 | What you type at Go Live | The last four digits of each live account, as the dialog shows them. It changes the shape of a contract field |
| CR-184 | A closed session in the safety model | DEGRADED and the start gate stay as frozen. The screen reads "Market closed, opens at …". A quiet feed in a closed market raises no alert if that instrument has no position or working order (rewords REQ-MD-002) |

**Rows that add a measurement to the M1b task list you approved (D-48).** On your yes the list is
corrected and reviewed before that work starts. CR-139, CR-169, CR-184 and CR-185 are among them
and stand in their own lines.

| Row | Question | Recommended |
|---|---|---|
| CR-160 | IB Gateway: no words for the set-up, no rule for its read-only setting | M1b records each gateway step in the user's words and measures what tells the app that the gateway is read-only. While it is known to be read-only the broker is not ready, and the card says how to end it |
| CR-171 | Internet down | No new safety state. The permanent line also names the loss of the internet connection, written together with CR-40 (Part C). One sentence in the top bar when no broker and no data can be reached |
| CR-188 | A wrong computer clock is only a warning | The clock is checked against every source that exists, and one source past the bound **blocks all new entries** until the clock is right. While no source can check the clock at all, entries to a linked broker account are blocked and the simulator goes on. If M1b shows that no source works on a system, the question of a time host **comes back to you before the M1 list**, because it adds an outside address |
| CR-190 | A quit after the close does not say what is unfinished | No new question at quit; the confirmation, when it is shown anyway, also lists lots awaiting settlement and fees not final |

### B2. Needed before the M2 task list

| Row | Question | Recommended, with its cost |
|---|---|---|
| CR-116 | Linking a broker needs a restart | No restart. A newly enabled broker connects at once. **On a connected broker a change of host, port or client id waits until that broker is flat.** A live account that joins while the engine runs puts live back into Dry Run until the next Go Live. Measured before the text is written |
| CR-164 | One broker absent at start | Keep the wait as frozen: an absent IB Gateway also holds Dry Run and the other broker until it connects or you disconnect it. In the everyday case you only sign in to IB Gateway |
| CR-165 | The two routes on a new install (changes ADR-0021 point 1 and the accepted row CR-53) | Both routes unset; no data provider is shipped as a default |
| CR-169 | From IBKR paper to IBKR live (also a measurement in M1b) | One IBKR account at a time. **Cost: while the live account is linked there is no paper account, so a new strategy is tried in Dry Run only** |

### B3. Needed later

| Row | Question | Recommended, with its cost | Needed |
|---|---|---|---|
| CR-31, **DECIDED: way (b), D-58** | Does the wealth plan set how much capital a trade uses? | **The owner chose (b) on 2026-12-24 (D-58); its text is ADR-0042, and the freeze is renewed with it (D-61).** The two ways as this sheet describes them; the question he answered was shorter and did not name the cost of (b) (D-58): (a) **The register recommends this:** as frozen, the plan tracks, and size comes from the risk settings alone. Cost: the actual book can run far below the ladder. (b) New, in no register, and not reviewed: the plan names the capital for the trade at its current stage, and the RiskAuthority's limits stay a ceiling the plan can never pass; the smaller of the two is used, rounded down, and a stage never forces a trade. **Cost of (b): it collides with the owner's own rule, "no leverage escalation or forced trades to meet a wealth target"**, because a stage that rises after a win raises the size (REQ-RSK-008). It changes ADR-0024 points 1, 2 and 4, REQ-WM-003, REQ-WM-015, REQ-RSK-002, REQ-RSK-008 and rule 7 of `CLAUDE.md` §5, and needs a decision record, a review and a renewed freeze. The figures of the limits stay his in both | before the M1 list, because it changes the sizing section (30 §3) |
| CR-65 | Plan books kept apart | One book per plan and environment, each posting storing its account | before the first wealth posting |
| CR-97 | The stages of a plan in the database (your request) | The plan is installed into the database once, as a versioned record; from then on the database is the only source the engine reads | before the first wealth posting |
| CR-135 … CR-137 | Three simplifications of approved pages | Trade Story lists its trades in one tab only; the strip of six figures on Wealth goes; Positions shows the net result and the time left once | at their page's milestone |
| CR-139 | Who installs the app | You alone for now. **No build goes to another person until the questions of that row are answered** | M1b |
| CR-142 | One install by hand on an unprepared computer of each kind | Yes | before M7 ends |
| CR-147 | Removing the app | Written steps only, no new command | M7 |
| CR-161 | Whose tastytrade API application a user signs in through. Not needed while you alone install | One application of the publisher, if M1b shows that tastytrade's terms allow it, that no secret ships in the app and that no listening socket is needed; otherwise each user registers his own | when M1b ends |
| CR-172 | Whose Telegram bot sends the alerts | Each install uses a bot its owner creates | M6 |
| CR-174 | Email (changes the approved email card) | Mail set-up lives in one place, under Connect, and goes through **your own mail account**; the first run offers Telegram only | M6 |
| CR-177 | No outside alert channel | The app says so clearly. **In the UNATTENDED mode it then sends no new entry at all, paper and Dry Run included.** This adds a third condition to your signed D-17 | M6 |
| CR-78 | Option history for research | Do not use V1's archive; answer from what M1b measures | M3 |
| CR-87 | Three V1 lane behaviours | **None of the three** before a registered study asks for it | M3 |
| CR-74 | Gamma shield distance | Add a distance setting | M4 |
| CR-62 | A week completes too early (settles one of your ladder rules, D-28) | A week completes at its EndWeek figure | M6 |
| CR-63 | Roll day and withdrawal (settles one of your ladder rules, D-28) | No calendar roll. A withdrawal stays your command; a plan never moves money | M6 |
| CR-80 | Commands from the phone | Keep the rule: none. The loss is written down as a recorded decision | M6 |

### B4. One conflict to settle: protecting `main` (task M0-08) and the macOS rule

M0-08 makes seven checks required and lets nobody bypass them: `spec`, and `ui` and `rust` on
each of the three systems. GitHub's macOS runners often never arrive. On 2026-12-24 you answered
"Yes, all four" to four speed-ups; one of them was that the full gate run on your Mac counts when
GitHub's macOS runner does not arrive (decision D-53). With M0-08 as written such a merge would be refused.

Recommended: require `spec` and the four Linux and Windows checks; keep the two macOS checks
visible and not required, until a dependable macOS runner exists. **Cost: GitHub would then let a
merge through even when a macOS check ran and failed**, on the system you use; the working rule
stays that nothing merges with a macOS check that ran and failed, but GitHub no longer enforces
it. This changes task M0-08 of the list you approved (D-45).

## Part C. Yours, in your own words or figures

I give no recommendation on a risk figure.

| Row | What is asked | Needed |
|---|---|---|
| D-41, CR-66 | The risk and research defaults (the proposed values are in the row) and the three shipped limits | before M1 ends |
| CR-67 | Controls beyond the daily loss limit | before M1 ends |
| CR-39, CR-55 | Two figures for a held position with no price; one figure for the liquidity gate | before the M1 list |
| CR-43 | When the soft stop may act | before the M1 list |
| CR-58 | The delta tolerance table, with Astra | before the M1 list |
| CR-60, CR-24, Q5 | Which V1 conditions the first slice needs, with Astra; and the threshold of the SPY template, which ADR-0037 sends to you and Astra with CR-60 | before the M1 list |
| Q6 (task M1b-02) | Four answers: which market-data subscriptions the IBKR account holds and whether they are enabled for the API; whether the tastytrade account is fully set up for its data stream; whether a direct DXFeed subscription exists; who supplies older option data, if anyone | M1b |
| CR-40, CR-69 | The app is not running; a spread close that cannot fill | after M1b |
| CR-68, CR-71, CR-72, CR-79 | After a strategy is approved; manual spreads; stop levels per structure; the research page | at their milestone |
| D-28 | The ladder rules of the five plans as data with worked examples (CR-62 and CR-63 settle two of them) | before M6 |

## Part D. Only you can do these

| What | When |
|---|---|
| The freeze word for ADR-0038 (REQ-CFG-009) and ADR-0039 (REQ-TEST-005, REQ-MD-004; task M1b-01) | **done on 2026-12-24 (D-56)** |
| The freeze word for ADR-0040 to ADR-0043 | **done on 2026-12-24 (D-61)** |
| **M1b answers:** of Q6, two points are still open: which market-data subscriptions the IBKR account holds and whether they are enabled for the API, and whether the DXFeed subscription is your own with DXFeed. M1b-04 and M1b-08 are answered for you above (the repository stays as it is; the spike folder and the stay-awake rule), and you can change either | now: M1b has waits of whole days (an expiry day and the day after; providers' written answers on licences), so a late start costs calendar time |
| M1b-03: write into the guard file of that folder the ports, client ids and hours V1 uses, and tell the agent three things without names: whether the spike's sign-ins and API application differ from V1's; on which device V1's live IBKR session runs; whether V1 shares this Mac's internet address | after M1b-08 |
| M1b-05 … M1b-07: sign in to IB Gateway (paper) and tastytrade (the sandbox, and a read-only grant for data), and write the hours in which a data run may happen into the guard file; credentials go into the keychain by your hand only | M1b, after M1b-03 |
| M1b-33, M1b-36, M1b-39: answer each licence row; decide from the report (the data provider for M2, the IBKR client); sign off "M1b done" | as M1b ends |
| M0-54: decide on the storage measurement (ADR-0031 §7) from the report | M0 exit |
| M0-56: install the build from CI on your own machine by hand, run the listed steps, and write "M0 done" | M0 exit |
| Protect `main` in the repository settings (M0-08), once the conflict of B4 is settled | M0 exit |
| Apple and Windows signing certificates (D-42) | before M7 |
| Go Live, and the approval of each strategy version for live | never by anyone else |
