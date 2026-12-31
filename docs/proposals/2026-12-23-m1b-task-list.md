# M1b — Capability spike: task list

**Status:** APPROVED by the owner on 2026-12-23 (decision D-48) · **Written by:** Claude Fable 5.2
**Amended:** 2026-12-24 (decision D-50, ADR-0037). The capability row T-CONF-032 and four
measurements are added to tasks M1b-09, M1b-16, M1b-17, M1b-21, M1b-24, M1b-25 and M1b-29, marked with
the row of the comparison register they serve (CR-30, CR-32, CR-36, CR-48, CR-50). Nothing else
changed. Again on 2026-12-24 (decisions D-60 and D-61): ADR-0043 changes, for IBKR's paper sign-in
only, the points of this list that it names. Where the two differ, ADR-0043 wins. Again on 2026-12-24
(decisions D-54 and D-61), by Claude Opus 5.6: the eight measurements of the second table of §2, the
capability row T-CONF-033 (ADR-0040), the sixth licence row (ADR-0039), two corrections in M1b-25 and
M1b-26, the QQQ option of M1b-20 (31 §5a, ADR-0041), ten sessions for every time frame in M1b-21
(ADR-0040), the row numbers of 31 §5a, and in rule 6 of §6 what the clean-up does with positions held
for the expiry row. No task and no run is added.
**Gate:** the freeze is renewed (decision D-47) and this list is approved (27 §2, ADR-0036). M1b
runs beside M0 and M1 and is outside the product code. Its first task, M1b-01, writes the
readings of §3 into a decision record; no run happens before the owner has renewed the freeze
with it.

This list covers milestone M1b only: finding out, on practice accounts, what IBKR, tastytrade and
their data streams really do, before any adapter is written. Spec files are cited by number
(`docs/spec/00-index.md`). The table of every capability is 31; how each row is tested is 26 §2.

Two independent readers (Claude Opus 5.6) reviewed this list on 2026-12-23. The first read the
first draft against the specification and the venues' official documentation and raised 24
points; the second read the corrected list and raised 23 more. All are worked in. Every statement
about a venue below comes from that reading of the documentation and is confirmed again before a
run depends on it (rule 9).

**Who does what (the owner's instruction of 2026-12-23).** Claude Opus 5.6 does every development
task. Claude Fable 5.2 reviews each of them strictly (rule 12) and writes the report and the two
decision records. Veera does what only the owner can do: accounts, sign-ins, licence questions,
starting a run that can send an order, and every decision.

## 1. What M1b delivers

From 27 §2 and 31 §8:

| Delivered | Not in M1b (27 §3) |
|---|---|
| For every row of 31 §4 and §5, per venue and provider: a status with evidence, or the reason it cannot be tested yet and the milestone that tests it | Product code: nothing under `crates/`, `desktop/`, `xtask/` or `ui/` |
| The six licence rows of 31 §6 answered by the owner, with the document and the date | A live order of any size (B4) |
| The answer to D-06: the `ibapi` crate, or a small client of our own | An order or an account change on the owner's live tastytrade account (B5) |
| Whether tastytrade accepts and echoes a client reference (05 §1a, rule 1) | The recorder and its files. A capture kept under B10 is a raw data set of the spike, not a recording |
| The measured values that 18 says replace two shipped defaults (B16) | Any contact with V1: its folders, ports, databases, secrets, and the broker sign-ins and API applications it uses (B15) |
| The contract count of the scan window against each provider's capacity | The adapters' own certification: M2 and M5 repeat the rows with the adapter (B2) |
| The owner's choice of the data provider for M2 | Spike programs or raw captures in the repository |

After M1b the owner knows, from stored evidence and not from reading notes, which engine rules
rest on proven venue behaviour and which still rest on documentation. Nothing is traded, and no
real money is at risk at any step.

## 2. Exit criteria and the tasks that prove them

| Exit criterion (27 §2, 31 §8) | Task |
|---|---|
| 31 §4 filled for IBKR (rows T-CONF-001 … 020 and 031 … 033) | M1b-16 … M1b-20, M1b-22, M1b-23 |
| 31 §5 filled for IBKR market data (rows T-CONF-021 … 029) | M1b-21, M1b-22, M1b-23 |
| 31 §4 filled for tastytrade | M1b-24 … M1b-28 |
| 31 §5 filled for the DXLink stream (rows T-CONF-021 … 030) | M1b-29 … M1b-31 |
| The licence rows of 31 §6 recorded (REQ-MD-024, REQ-MD-016) | M1b-32 … M1b-34 |
| The data provider for M2 chosen by the owner | M1b-35, M1b-36 |
| D-06 answered | M1b-22, M1b-35, M1b-36 |
| The rules and defaults that the results change written into the frozen text, and the freeze renewed | M1b-37 |

Where each capability row is run:

| Row | Capability | IBKR | tastytrade |
|---|---|---|---|
| T-CONF-001 | LMT buy and sell | M1b-17, M1b-18 | M1b-25 |
| T-CONF-002 | MKT sell | M1b-17 | M1b-25 |
| T-CONF-003 | Change a working order in place | M1b-17, M1b-18 | M1b-25 |
| T-CONF-004 | Broker cancel-replace in one request | M1b-17 | M1b-25 |
| T-CONF-005 | Cancel, with terminal confirmation | M1b-17, M1b-18 | M1b-25 |
| T-CONF-006 | Native multi-leg order and leg mapping | M1b-19 | M1b-26 |
| T-CONF-007 | Partial fill events | M1b-17 | M1b-25 |
| T-CONF-008 | Order identity echoed | M1b-17, M1b-18 | M1b-25 |
| T-CONF-009 | Lookup by our id | M1b-17 | M1b-25 |
| T-CONF-010 | Execution history recovery | M1b-17, M1b-20 | M1b-25, M1b-26 |
| T-CONF-011 | Execution corrections and busts | M1b-20 | M1b-26 |
| T-CONF-012 | Late fill after a confirmed cancel | M1b-17 | M1b-25 |
| T-CONF-013 | Commission reports | M1b-17 | M1b-25, M1b-26 |
| T-CONF-014 | Option contract mapping | M1b-16, M1b-18 | M1b-24 |
| T-CONF-015 | Sign-in at start and re-authentication | M1b-16 | M1b-24 |
| T-CONF-016 | Reconnect and resync | M1b-16, M1b-17 | M1b-24, M1b-25 |
| T-CONF-017 | Native OCO or broker-side stop | M1b-20 | M1b-25 |
| T-CONF-018 | Buy-to-close of one leg of a spread | M1b-19 | M1b-26 |
| T-CONF-019 | Expiry reporting | M1b-20 | M1b-26 |
| T-CONF-020 | Rate and pacing limits for orders | M1b-20 | M1b-25 |
| T-CONF-031 | Account summary and its refresh | M1b-16 | M1b-24 |
| T-CONF-032 | A sell accepted while a buy on the same contract works | M1b-17 | M1b-25 |
| T-CONF-033 | Day order for every order class | M1b-17, M1b-19, M1b-20 | M1b-25, M1b-26 |
| T-CONF-021 … 029 | Market data rows | M1b-21 (IBKR data) | M1b-29 (DXLink) |
| T-CONF-030 | Session token life (DXLink) | — | M1b-29 |

The eight rows of `2026-12-24-first-use-register.md` that add a measurement (decision D-54). Each
stands in a run that happens anyway, or needs none, and decides no cell by itself. The steps are in
the run sheets.

| Row | The question M1b answers | Where | Recorded | Feeds |
|---|---|---|---|---|
| CR-139 | Who can download an installer that CI built? | M1b-04; no run and no venue | Whether a person without a sign-in at GitHub, and a signed-in person without rights on the repository, can download it: by a try without a sign-in and by GitHub's documentation | 25 §1: no build reaches another person |
| CR-160 | What does a person do at IB Gateway, and what tells a program that the gateway is read-only? | M1b-05 and M1b-16: RUN-16A steps 1, 2 and 8, RUN-16B; checked by the last reader of M1b-20 | Each step in the owner's own words; the message, code or missing reply that comes only while the setting is on | The set-up steps and the READY rule of the adapter; M2 list |
| CR-169 | Can one gateway serve the paper and the live account at once? | M1b-05, at the sign-in window; M1b-16: RUN-16A step 1 | Whether the window asks for one of the two; the number of accounts reported. The live side is not tried (ADR-0043 point 1) | REQ-UI-041; M2 list |
| CR-171 | What does the gateway report when its own link is down and ours is not? | M1b-16: RUN-16A step 7a; the owner switches the Mac's network off for ten minutes, or skips the step on the day: then "not shown", M2 | Codes and times, what is still answered, what comes when the link is back | T-CONF-016; the sentence of the top bar; M2 list |
| CR-184, CR-185 | What does each feed send while the market is closed and before the open, and does a keep-alive go on? | M1b-21: RUN-21H. M1b-29: runs B and D | What comes, the longest silence, the first value after the open | REQ-MD-002; the wording for Go Live before the open; M1 list |
| CR-188 | Which source can check the computer's clock? | IBKR, the gateway's server time: RUN-16A steps 7 and 7a, RUN-21H. tastytrade, the `Date` header and the time of a stream message: M1b-24, M1b-25, M1b-26. DXLink, the `Date` header only: M1b-29. The system's own state: macOS only, RUN-16A step 1 | Whether the source exists, how far it is from this Mac's clock, its usual delay | The clock rule; M1 list. RUN-16A is the first run, so its answer comes first. **No run is on Windows or Linux:** their own state is not measured here |
| CR-190 | Do yesterday's commission reports come with the next day's request? | M1b-20: RUN-20B | Yes or no for each form of the request | T-CONF-013; the text at quit; M1 list |

## 3. Points the owner confirms by approving this list

The frozen text leaves these open, or two places disagree. Each has one recommended reading.
Where a second reading is realistic it is named. B1 … B4, B9, B10 and B17 … B19 change frozen
text. **B17 and B18 change the wording of a requirement** (REQ-TEST-005, REQ-MD-004), so the owner
confirms those two by name. Task M1b-01 writes them all into a decision record, and the owner
renews the freeze before any run.

The owner approved all nineteen as recommended on 2026-12-23 (decision D-48). The question put
to the owner named B17 and B18.

| # | Point | Recommended reading |
|---|---|---|
| B1 | **Two exit texts.** 27 §2 says every cell ends CERTIFIED, LIMITED or UNSUPPORTED. 31 §8 also allows "a written reason why it cannot be tested before a later milestone". Some rows cannot be provoked on a practice account at all: a bust, a late fill after a confirmed cancel | 31 §8 holds. Such a cell stays NOT_TESTED, and its row gains the reason and the milestone that tests it. M1b is done when no cell is without a status or that reason. The exit text of 27 is corrected to say so |
| B2 | **Evidence without an adapter.** 26 §2 and 31 §2 define evidence with an "adapter commit". M1b has no adapter and may write none (27 §3) | An M1b evidence note names, in its place, the content hash of the spike program, the toolchain and the client-library versions. The statuses of 31 §2 stay as they are. The adapters repeat their rows under their own commit: the IBKR rows in M2, the IBKR combination rows T-CONF-006 and 018 in M4, where 27 puts spreads, and the tastytrade rows in M5. A cell the adapter cannot repeat there goes back to NOT_TESTED. The M2 exit of 27 §2, "IBKR conformance cells certified", gains the exception for the combination rows and for a cell whose recorded reason names a later milestone (B1, B4) |
| B3 | **Where evidence lives, and what it may hold.** 27 §3 says only the evidence goes into 31. A venue's raw replies hold account numbers and tokens, and a data stream's hold market data. The GitHub repository is readable by anyone today (seen on 2026-12-23) | Two layers. In the repository, under `testdata/conformance/`, one file per venue or provider holds the evidence notes in the form of §5: no account number, no secret, no price and no quote value. 31 gains, for each cell, a place for the policy of a LIMITED cell and for the link to its note; its tables have neither today, though 31 §2 speaks of a policy column. The raw capture stays on the owner's machine outside the project folder, and the note carries its SHA-256. The capture never holds a credential or a token, and holds a placeholder in place of every account number: the writer removes them before anything reaches the disk (REQ-SEC-003). Other reading: a folder under `docs/`; not recommended, because the adapters' recorded conformance sessions will later sit in `testdata/` too (26 §2) |
| B4 | **Live orders.** REQ-TEST-005 allows an owner-approved smallest-size live order for what a practice account cannot show. 27 names M5 for tastytrade's. For IBKR it names no milestone: M2 forbids a live account | None in M1b. A tastytrade cell that needs one waits for M5. An IBKR cell that needs one waits for M7, whose exit already requires every cell needed for live to be CERTIFIED and has the owner sign live use with the smallest size per broker. 27 §3 gains the line that M7 allows the owner-approved certification orders for IBKR, one by one, as M5 does for tastytrade |
| B5 | **The owner's live tastytrade account.** 27 §2 puts the DXLink quote token and candles "on the owner's account" | Data only. The data program is a separate program with no order request and no account-changing request in its code. Its sign-in is a grant of its own with the read scope only, so the venue itself refuses an order (to verify from the documentation, or by the first step of M1b-29 if the documentation is silent: that such a grant can take the quote token; if it cannot, the run stops there and the owner decides). No order program ever reads this sign-in. The owner starts the program |
| B6 | **Who starts a run that can send an order.** The spike places and cancels practice orders | The owner starts every such run, after reading its run sheet, and only through the launcher, which starts nothing but a program Fable has passed (rule 12). Opus writes the program and reads the result. Other reading: Opus starts practice-order runs once the owner has approved the sheet for that session; not recommended, because then an agent holds the trigger of a program that speaks to a broker |
| B7 | **Order size.** | One contract, or one of each leg. A row that cannot be shown with one names its larger quantity in the run sheet: partial fills, a change of quantity and the change of a partly filled order need two or more. Stock that an expiry delivered is closed up to the delivered quantity. The program refuses anything above the sheet's figures |
| B8 | **The pacing row (T-CONF-020).** 26 §2 asks for the venue's reply when the limit is exceeded | Provoked once, on the practice account, with harmless requests that are not orders, a little above the documented limit. This works only where the venue publishes a number; per their documentation IBKR does and tastytrade does not. Where no number is published, or the limit can only be shown by sending orders above it, the cell keeps its reason (B1). No run searches for an unknown limit |
| B9 | **A licence row whose answer is "no".** 31 §6 has two statuses, NOT_VERIFIED and VERIFIED, and lets the recorder write once a row is VERIFIED. A row answered "storing is not allowed" has no status | VERIFIED means the terms were read and allow the use. A third status, NOT_PERMITTED, means they were read and do not; the recorder treats it as NOT_VERIFIED. A row that asks for a fact and not for a permission (which subscriptions the account holds, whether a direct subscription exists, the owner's data sets) is VERIFIED when the fact is recorded with its document, "none held" included. 31 §6 gains both lines |
| B10 | **Market data seen during the spike (register row RV-27).** A 0DTE session that is not stored is gone, and the recorder is M2 work. Order runs see quotes too, because they price their orders from them | No program stores a market-data value, in any run, until that provider's storing question is VERIFIED in 31, from the day its answer is merged: the first IBKR row of 31 §6 for IBKR data, the DXLink row for the DXLink stream. Until then a capture keeps message types, field names, presence, times and counts. The limit price of our own order, and the price, fee and cash of our own execution, are order records and not market data: the raw capture keeps them, and the note never does. This narrows "the venue's replies" in the evidence rule of 26 §2 and 31 §2 for market data. Once the row is VERIFIED, the captures of that provider's data runs are kept in full in the owner's folder, on the days the owner starts a run; no schedule is installed. They are listed in the M1b report with their checksums, are not deleted with the spike, and are registered as a data set only in M3, when the quality checks of 32 §2 exist. Other reading: keep nothing; not recommended, because each such day is lost for research |
| B11 | **What decides D-06.** 31 §7 names the `ibapi` crate and a client of our own as the fallback, with no test for choosing | Decided before the runs, so the answer is not fitted to the result. The crate is kept if, without changing its code: (a) every IBKR row of 31 §4 and §5 that M1b runs can be run through it; (b) it hands over error codes with their order id, the next valid id, the permanent id, the order reference, combination orders, executions with their id, commission reports, completed orders and the account summary; (c) a forced disconnect and the gateway's daily restart can be handled by the caller; (d) its licence is on the list of `deny.toml` (M0-06). A gap that a thin wrapper in the adapter closes is acceptable. A missing or wrong message on the wire is not. The owner decides on the table of M1b-22 |
| B12 | **Owners.** `CLAUDE.md` §4 has no row for a spike | As the owner instructed: Opus develops, Fable reviews strictly. This matches the row "Broker and feed I/O". If the instruction is also meant for the UI and the Tauri shell, which Sonnet builds today, that changes two rows of `CLAUDE.md` §4 and the owner of ten M0 tasks; the record of M1b-01 carries it only once the owner confirms |
| B13 | **Where the spike lives.** 27 §3 says outside the repository. `Work bench/` is outside git but inside the project folder | In a folder outside the project folder that the owner names (M1b-08), not in `Work bench/`: a copy or an archive of the project folder must never carry captured data |
| B14 | **Keychain items.** 21 §2 names the product's items | The spike uses its own items, `com.intellect.v2.spike.<name>`: the sandbox sign-in, the live data sign-in, and one item for each account number the filter must know (IBKR paper, IBKR live, tastytrade sandbox, tastytrade live). The owner creates them and removes them at sign-off. No agent reads, prints or copies a value. A run refuses to start when an item it needs is missing: the four account numbers and its own sign-in |
| B15 | **V1.** `CLAUDE.md` §5 rule 11 names V1's folders, ports, databases and secrets | A broker sign-in that V1 uses counts as V1's. No run signs in with it, connects to a gateway, a port or a client id V1 uses, or touches an API application, a secret or a grant V1 may use. The spike's gateway listens on a port V1 does not use, and the guard refuses V1's ports and client ids by name. A program stops after one failed sign-in and never tries again by itself: per tastytrade's documentation repeated failures block the internet address, which V1 may share. The owner says what V1 uses (M1b-03); no agent looks, and no detail of V1 enters the repository. A run that shares something with V1, the IBKR user's market data (M1b-21) or the tastytrade user's data sessions (M1b-29), runs only in hours the owner allows; if V1 is active in all of them, the owner accepts the overlap in writing for that run, or its rows keep their reason |
| B16 | **The two measured settings.** 18 says `venue.{venue}.account_summary_max_age_s` and `sim.latency_ms` are replaced by values measured in M1b, and not which figure | Both are measured on both venues, and the report gives each distribution. Acknowledgement time is the time from handing an order to the connection until the first message of the venue that names it. `account_summary_max_age_s` has one value per venue. `sim.latency_ms` is one setting for both: the report proposes the slower venue's figure, so that the simulator is never faster than either. The report says that a practice account's timing is not a live account's. The owner confirms the figures (M1b-36) |
| B17 | **Evidence for the DXLink rows.** REQ-TEST-005 and 31 §2 accept evidence from the IBKR paper account, the tastytrade sandbox and owner-approved smallest live orders. 27 §2 runs the DXLink rows on the owner's account, and per tastytrade's documentation the sandbox serves no market data over its request interface and at most a delayed demonstration stream | A data-only session on the owner's live account is evidence for the market-data rows T-CONF-021 … 030 of the DXLink stream. REQ-TEST-005, 26 §2 and 31 §2 gain that sentence. In M1b the session is signed in as B5 says. Other reading: sandbox only; then no DXLink cell can be certified before M5 and DXLink cannot be chosen for M2 |
| B18 | **LIMITED and the choice of a provider.** 31 says the engine picks a provider only where the cell is "CERTIFIED or LIMITED with a stated policy". REQ-MD-004, 11 §1 and the row `routing.data_venue` of 18 say CERTIFIED. 31 §8 and the M7 exit of 27 say certified too. 26 §2b itself expects LIMITED cells for T-CONF-022 and 025 | LIMITED with its stated policy is enough; NOT_TESTED and UNSUPPORTED are not. This is judged on the cells the engine depends on: T-CONF-021 … 028, and 030 for the DXLink stream. T-CONF-029 is information for research planning (26 §2b) and never decides the choice. REQ-MD-004, 11 §1, 18 and 31 §8 take that wording. The word "certified" in the exits of 27 §2 is read the same way for every cell, as the first paragraph of 31 already says for routing; otherwise M7 could not be reached with a cell that 26 §2 itself expects to be LIMITED. REQ-SPR-012 is not touched: automatic buyback still needs CERTIFIED cells. Other reading: CERTIFIED only; then a provider that is short of lines for the shipped scan window, as IBKR's documented 100 lines against 246 contracts would be, cannot be chosen at all |
| B19 | **When a result enters 31.** The freeze says a change to frozen text needs a decision record and a new freeze. 31 is made to receive results: its cells are set by "the certification run, reviewed" and its licence rows by the owner's answer | Writing a status, its policy and its evidence link into a cell of 31 §4 or §5, or an answer into a row of §6, is the use the file is made for. It needs the strict review and the owner's merge, and no further decision record: the record of M1b-01 is the one that allows it, with a sentence in 31 §2 and §6 and one clause in 27 §1 and in `CLAUDE.md` §2, so that no two places disagree. A policy that only applies a rule or a setting the specification already has enters with its cell. A policy that would add or change engine behaviour is written as proposed and binds nothing until the record of M1b-37. Changing a rule, a default or a requirement because of a result needs that record and the freeze. So a licence row counts from the day its answer is merged into 31 (B10). Other reading: every cell waits for the result record; then no capture can be kept in full during M1b |

## 4. What the spike may use

M1b adds no dependency to the repository. The spike is Rust, built with the toolchain of M0-57,
in a throwaway workspace outside the project folder. It uses only the crates that 02 names for the
adapters and for secrets, so that it tests what the product will use: `ibapi`, `tokio`, `reqwest`
with `rustls`, `tokio-tungstenite`, `keyring`, `serde_json`, `sha2`. Each version is pinned and
named in every note. Another crate needs the owner's word and is named in the report. No Python
and no other language.

## 5. The evidence note

One note per capability row and venue, in the venue's file under `testdata/conformance/`:

| Field | Holds |
|---|---|
| Documentation | The official document, its section and address, the date it was read, and what it says |
| Run | The date, the account kind (paper, sandbox, or live for data only), the content hash of the program and the review that passed it, the toolchain, the client-library versions, the gateway or API version, and for IBKR the read-only setting |
| Sent | The requests in order: message types, fields and quantities. A price is written as a rule ("at the ask", "five ticks below the bid"), never as a number |
| Came back | Message types, field names, status and error codes, counts and timings |
| Shows | Each item that 26 §2 lists for the row under "What the run must show": shown, not shown, or could not be provoked |
| Raw capture | The file name and its SHA-256. The file stays with the owner |
| Proposed cell | CERTIFIED, LIMITED with its policy, UNSUPPORTED, or NOT_TESTED with the reason and the milestone (B1) |
| Review | Who reviewed it, when, and the result |

## 6. Rules for every task

1. One task, one owner. A task that changes the repository is one pull request, or one per row
   where the task says so.
2. No product code. Nothing under `crates/`, `desktop/`, `xtask/` or `ui/` is created or changed
   by M1b, and nothing from the spike is copied into them later: the adapters are written test
   first in M2 and M5, from the notes.
3. Spike programs and raw captures stay outside the project folder (B13). They are kept until the
   adapters have repeated the rows, then deleted. The captures kept under B10 are not deleted.
4. V1 is not touched (B15): no folder, port, client id, database or secret of V1, no broker
   sign-in or API application it uses. A program stops after one failed sign-in.
5. Credentials are entered only by the owner, only into the keychain items of B14. A program
   reads them when it runs. They never appear in a file, a command line, a capture, a note or a
   log: the capture writer removes them, and every token a venue issues during a run, before
   anything reaches the disk, and a client library's own logging is off or goes through the same
   filter. No order program reads the live data sign-in.
6. Orders go to the IBKR paper account and the tastytrade sandbox only. The owner starts every
   run that can send an order (B6). An order program refuses to start unless it is on the spike
   gateway's port and sees the paper account number the owner noted, or is on the sandbox host.
   It refuses a quantity above its run sheet's figure and opens nothing after the sheet's number
   of orders. Cancels and closing orders are never held back by that number; they are bounded by
   what the spike opened or an expiry delivered, as the sheet and the captures list. Each run
   ends flat, unless the sheet says a position is held for the expiry row. For a run that died,
   the owner can start a clean-up program that cancels every working order of the spike and
   closes what its captures list; positions held for the expiry row it names and leaves alone,
   unless the owner types a sentence of its own for that. The sheet says how to do the same by
   hand in the gateway or on the venue's site. Contracts and prices come from the rule in the run
   sheet, never from a judgement made during the run.
7. The gateway's read-only setting is on by default and for every run that needs neither orders
   nor information about orders. Per IBKR's documentation the setting hides order information,
   so a run that only reads orders or executions needs it off, and uses a program with no order
   request in its code. Each run sheet states the setting, and the owner changes it.
8. A cell is proposed only from official documentation **and** a capture. Nothing is set from
   reading notes (26 §2). No account number, secret, price, quote value or detail of V1 enters
   the repository, and no program stores a market-data value before that provider's storing
   question is VERIFIED (B10). A capture kept in full under B10 is read by programs only: no
   agent prints a market-data value of it into a session. From the first note that rests on a
   capture, the note writer's scan for every account number of B14 and for every keychain value
   reports no match before the note is committed, and the pull request says so.
9. Every statement about a venue, a gateway or a library in this list comes from documentation
   read on 2026-12-23, whether or not it is marked "to verify" or "per the documentation". It is
   checked in the current official documentation, or by a run that sends no order, before a run
   sheet depends on it. If it does not hold, the task stops.
10. If the specification is unclear or wrong, the task stops and the question goes to the owner.
    Nothing is decided inside a pull request.
11. Gate for every pull request: `node scripts/check-spec.mjs`. Nothing reaches `main` without CI
    and the owner's review.
12. Review is strict. Fable checks every claim of an Opus file against its source (the capture,
    the documentation, the specification), not a sample. A finding blocks the merge until it is
    answered in the file; the reviewer does not fix the file. Every run that contacts a venue,
    order or not, starts through the launcher. Before its first run, each program's source is
    reviewed by Fable against its run sheet and rules 4 to 8. The content hash that passed covers
    the program's source, the shared parts and the lock file of the workspace. Only the reviewer
    writes it into the pass list, and the launcher builds from that source and starts nothing
    else. A changed program is reviewed again. The owner sees the passed hash before starting an
    order run or a live-data run. What Fable writes (the report, the two decision records, the
    licence file and the cells of 31) is reviewed the same way by a model that did not write it
    (`CLAUDE.md` §4).
13. M0 comes first. When one agent is needed by a task of M0 and a task of M1b at once, the M0
    task is done first. M1b shares one place with M0: `docs/adr/` and its register, which tasks
    of M0 also edit (M0-54 among them); they are changed one pull request at a time.

## 7. Tasks

Owner codes: **F** Fable, **O** Opus, **V** Veera. "Needs" lists the tasks that must be done
first; a task that changes the repository is done when it is merged. `M0-…` is a task of the M0
list. A file named without a path is under `testdata/conformance/`. A run task of sections E, F
and G includes writing its program and Fable's review of it before the first run (rule 12).

### A. Records and first answers

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-01 | F | Decision record for the readings of §3, under the next free ADR number. It changes frozen text: the exit wording of 27 §2 for M1b (B1); the evidence fields of 26 §2 and 31 §2 for a run without an adapter, where the adapters repeat the rows, and the exception in the M2 exit of 27 §2 (B2, B4); the folder `testdata/conformance/` in 04 §9, and a place in 31 §4 and §5 for a cell's policy and its evidence link (B3); the milestone for an IBKR cell that needs a live order, in 27 §3 (B4); the third licence status and the fact rows in 31 §6 (B9); what a capture may hold, in 26 §2 and 31 §2 (B3, B10); when a result enters 31, in 31 §2 and §6 with one clause in 27 §1 and in `CLAUDE.md` §2 (B19). It changes the wording of two requirements, each only with the owner's confirmation by name: REQ-TEST-005 with 26 §2 and 31 §2 (B17), and REQ-MD-004 with 11 §1, 18, 31 §8 and the reading of "certified" in the exits of 27 §2 (B18). It records the other readings as decided. Add the register rows | `docs/adr/`, `CLAUDE.md`, 01, 04, 11, 18, 26, 27, 31 | approval, M0-02 | Spec checker green; the record has had its independent review (rule 12); the owner has read it and renewed the freeze |
| M1b-02 | V | Answer question Q6: which market-data subscriptions the IBKR account holds (OPRA, the Cboe indexes for SPX and the VIX) and whether they are enabled for the API; whether the tastytrade account is fully set up for the data stream; whether a direct DXFeed subscription exists; who supplies older option data, if anyone | none | approval | The owner has given the four answers in writing |
| M1b-03 | V | Say what V1 uses, so that no run touches it. The owner writes into one guard settings file in the folder of M1b-08: the gateway or TWS ports and the client ids V1 uses on this Mac, and the hours in which V1 runs. The owner tells the agent, without names: whether the spike's sign-ins and API application differ from V1's; on which device V1's live IBKR session runs; whether V1 shares this Mac's internet address. The owner answers from memory or from V1's own screens; no agent looks into V1, and nothing of this enters the repository: a run sheet says only "one that V1 does not use" | none in the repository | M1b-08 | The guard settings file holds the ports, client ids and hours to keep away from; the owner has given the three answers |
| M1b-04 | V | Decide whether the GitHub repository stays readable by anyone. The evidence rule of B3 stays as it is either way. Beside it, by Opus and before M1b-35: who can download an installer that CI built (CR-139) | repository settings | approval | The owner has stated the choice; no file under `testdata/conformance/` is merged before it |

### B. Accounts and the machine

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-05 | V | IBKR practice side: a paper sign-in that V1 does not use; IB Gateway installed by the owner from IBKR's own site and signed in to the paper account; its API on a port V1 does not use (the paper port of 18, 4002, if it is free), reachable from this Mac only, with the read-only setting on. For the data rows: the account's market-data sharing with the paper user switched on; per IBKR's documentation the paper session then receives data only while the live session is on the same device or signed out. The owner puts the paper and the live IBKR account numbers into their keychain items (B14). To verify first, in IBKR's current documentation: the settings named here, and that a paper and a live session of one user can run at the same time. The owner also tells the agent each step at the gateway in the owner's own words, and whether a second factor was asked for (CR-160), and whether the sign-in window asks for paper or live (CR-169); M1b-16 writes both into its note, without account, port or name | none in the repository | M1b-03 | The gateway shows the paper account; its API settings show this Mac only, the chosen port and read-only on; the owner has said whether the paper session receives market data |
| M1b-06 | V | tastytrade sandbox: the owner creates or confirms the sandbox user and its practice account with tastytrade's own tool, and stores the sandbox sign-in, the sandbox account number and the number of the live tastytrade account in their keychain items (B14). Per tastytrade's documentation the sandbox is wiped every 24 hours and keeps users and accounts | none in the repository | M1b-03 | The keychain items exist; no agent has seen a value |
| M1b-07 | V | tastytrade live account, for data only (B5): an API application of its own for the spike, never V1's, and a grant with the read scope only, whose sign-in goes into its keychain item. The owner never regenerates a secret or deletes a grant that V1 may use; per tastytrade's documentation regenerating a secret ends every active grant. The owner writes the hours in which a data run may happen into the guard settings file (B15). Whether a read-only grant can take the quote token is read from the documentation; if it is silent, the first step of M1b-29 shows it | none in the repository | M1b-03 | The keychain item exists; the owner has confirmed the scope of the grant and the hours |
| M1b-08 | V | Name a folder outside the project folder for the spike workspace and the raw captures (B13), on a disk with room for full-day captures; say whether this Mac may stay awake for a run of more than a day | none in the repository | approval | The folder exists and the agent has its path |

### C. Reading and run sheets

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-09 | O | IBKR execution rows (31 §4 and §5a). For each row: what IBKR's current official API documentation and the documentation of the `ibapi` crate say, with the source and the date read; then the run sheet: the account kind, the gateway's read-only setting (rule 7), what the program sends in order, where its prices come from, what it must observe for each item of 26 §2a, the largest quantity, how the run ends flat and how a run that died is cleaned up, and what would make the cell LIMITED or UNSUPPORTED. No cell is proposed yet | `execution-ibkr.md` | M1b-01, M1b-04 | Every row 001 … 020 and 031 … 033 has its documentation note and its run sheet, or the reason no run can show it (B1) |
| M1b-10 | O | The same for IBKR market data (31 §5), with the subscriptions of M1b-02. T-CONF-024 and 025 are counted per kind of subscription (quotes, Greeks, history requests), because a provider may cap each kind by itself. The sheet states the contract count of the scan window: 41 strikes, two rights and three instruments at the shipped `strike_window` of 20, which is 246 option contracts beside the three underlyings and the VIX, and 726 at the largest value of 60 | `data-ibkr.md` | M1b-01, M1b-02, M1b-04 | Every row 021 … 029 has both, or its reason |
| M1b-11 | O | The same for tastytrade execution, from tastytrade's official API documentation. The sheets also state: where an order program's prices come from in the sandbox, which per that documentation serves no market data over its request interface, or a fixed-price rule if there is no source; whether an option order fills in the sandbox at all (only equity fills are reported as seen); the hour of the daily wipe, and that every row is shown inside one day because of it; how the run decides rule 1 of 05 §1a (T-CONF-008); and that finding an order by its client reference means listing orders and matching the field, if the venue offers no such filter | `execution-tastytrade.md` | M1b-01, M1b-04 | As M1b-09 |
| M1b-12 | O | The same for the DXLink stream (31 §5), rows 021 … 030, counted per kind of subscription as in M1b-10; per tastytrade's documentation candle subscriptions and concurrent sessions have caps of their own. The sheet states how many sessions the spike and V1 hold together on one set of credentials | `data-dxlink.md` | M1b-01, M1b-02, M1b-04 | As M1b-10 |
| M1b-13 | F | Strict review of the four files before any run: each sheet covers every item of 26 §2 for its row; nothing is said about a venue without its source; each order sheet holds the guards of rule 6 and the setting of rule 7; no sheet needs a live order or names a detail of V1; a sheet whose run shares market data or data sessions with V1 says that it runs only in the hours the owner allows (B15) | the four files | M1b-03, M1b-09, M1b-10, M1b-11, M1b-12 | Fable's findings are answered in the files; the owner has the sheets to read before starting a run |

### D. The spike workspace

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-14 | O | A throwaway Cargo workspace in the owner's folder, with the crates of §4 only. Shared parts: a capture writer that records every request and reply with wall and monotonic time and, before anything reaches the disk, removes credentials and every token a venue issues, puts a placeholder in place of each account number of B14, and drops market-data values unless the provider's storing question is VERIFIED (B10); client-library logging off or through the same filter; a note writer that turns a capture into the fields of §5 and scans its output (rule 8); the guards and the clean-up program of rule 6, which read the guard settings file of M1b-03; a launcher that builds and starts only a program whose content hash is on the reviewer's pass list (rule 12); the keychain read; the stop after one failed sign-in | none in the repository | M0-57, M1b-03, M1b-08 | Shown by running it with no venue, with planted test items in place of the owner's keychain items: the guard refuses every port but the spike gateway's, a client id of the guard settings file, an account other than the noted paper one, and the production tastytrade host; a planted refresh token, access token, quote token, account number and quote value appear in neither the raw file nor the note, while the price of a planted order of our own stays in the raw file only; the scan finds each of them when it is put into a note by hand; the launcher refuses a program whose hash is not on the pass list |
| M1b-15 | F | Strict review of the shared parts before any venue is contacted: the source against rules 4 to 8, and the checks of M1b-14 run again by the reviewer | none in the repository | M1b-14 | Fable's findings are answered; the hashes that passed are recorded for the launcher |

### E. IBKR (first, REQ-TEST-009)

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-16 | O | IBKR read side. With the read-only setting on: connect; the next valid id; the account the gateway reports, and whether anything reported at connect tells a paper account from a live one (CR-48); the gateway's own keep-alive, and how and after how long a dead connection shows (CR-50); contract details for SPXW, SPY and QQQ options, mapped to ContractId and back; positions; the account summary over one full session, with its refresh interval (B16); the connection across one daily restart of the gateway, by a program that only reads; what tells a program that the setting is on (CR-160); the gateway while its own link is down (CR-171); its server time and the state of macOS's clock (CR-188). With the setting off, by a program with no order request in its code (rule 7): open and completed orders. Rows: T-CONF-014, 015, 016 (the read side), 031 | `execution-ibkr.md` | M1b-05, M1b-06, M1b-13, M1b-15 | Notes for the four rows hold every item of 26 §2a or say why not; the refresh interval of the summary is measured over the session |
| M1b-17 | O | IBKR single-leg order run on SPX (class SPXW), the read-only setting off: a limit buy left working, changed in price and then in quantity, cancelled; an order the venue must refuse and a change it must refuse, for the error codes of row 4 of 31 §5a; a limit buy that fills; an order of two or more contracts that is changed in quantity while partly filled, for row 8, if a partial fill can be provoked (B7); with one contract held and a second limit buy on the same contract left working below the market, a limit sell of the held contract above the market, for row T-CONF-032 (CR-36): accepted, or refused with its code; that sell never exceeds what is held; both test orders are then cancelled and confirmed dead, and the held quantity is read again, before any other sell; a limit sell and a market sell of what was bought; a forced disconnect with one order working, and one with an order that fills while the program is away, whose execution is then recovered from history. Rows: T-CONF-001, 002, 003, 004 (IBKR offers no such request: stated from its documentation and from the API), 005, 007, 008, 009, 010 (recovery within the day), 012 (watched; it cannot be forced), 013, 016, 032, 033 (limit and market order). The time from hand-over to the first message that names each order is kept (B16) | `execution-ibkr.md` | M1b-16 | Notes for the rows; the account is flat at the end and the note shows it |
| M1b-18 | O | The same run, shortened, on SPY and then on QQQ: rows T-CONF-001, 003, 005, 008 and 014 for each, so that differences of class, multiplier and exercise style show | `execution-ibkr.md` | M1b-17 | Notes per instrument; the account is flat |
| M1b-19 | O | IBKR combination run on SPX: a vertical and an iron condor, one order each; how the leg executions and the combination-level report arrive (row 1 of 31 §5a); then a buy-to-close of one leg with a fresh position query. Rows: T-CONF-006, 018, 033 (combination order) | `execution-ibkr.md` | M1b-18 | Notes for the three rows; the account is flat |
| M1b-20 | O | IBKR expiry and day-after run. The positions the sheet names are held through expiry: an SPX option that ends worthless, one that ends in the money, a SPY and a QQQ option that end in the money, and a SPY vertical whose short leg ends in the money, for assignment. The same program leaves one limit buy at one tick working until its session ends (T-CONF-033) and ends itself before the gateway's daily restart, with no order working; a program with no order request goes on across the restart (ADR-0043 point 3). On the next trading day a run with no order request, the read-only setting off, records what the account shows for each (position, cash, stock delivered) and asks for the previous day's executions (rows 2 and 3 of 31 §5a), and whether their commission reports come too (CR-190); then whatever expiry delivered is closed, stock included (B7). Per IBKR's documentation a paper account's exercise and expiry processing differs from a live account's; the note says what that leaves unshown. Also here: T-CONF-011 from documentation, with its reason (B1); T-CONF-017 for information; T-CONF-020 by one short burst (B8). Rows: T-CONF-010, 011, 017, 019, 020, 033 (the end of an unfilled order) | `execution-ibkr.md` | M1b-19 | Notes for the six rows; the account is flat |
| M1b-21 | O | IBKR market-data run, the read-only setting on, in the hours the owner allows (B15): rows T-CONF-021 … 029, with the subscriptions the account holds and the sharing of M1b-05. T-CONF-024 is measured per kind of subscription, by adding up to the scan window at its largest value (M1b-10) and stopping at the first refusal; no run looks for a limit beyond that. For T-CONF-021 the interval between two quote updates of one option contract is measured over a stated period (CR-32). For T-CONF-028 ten regular sessions of two-, five- and fifteen-minute history are asked for one option contract, and the time to fill one instrument's scan window at its largest value is measured inside the venue's documented pacing (B8) (CR-30). What comes before the open and after the close is recorded too (CR-184, CR-185). Counts and times are kept, never values. No market-data value is stored (B10) | `data-ibkr.md` | M1b-16 | Notes for the nine rows; where the account lacks a subscription or the paper session receives no data, the row says so and keeps that reason |
| M1b-22 | O | Complete the two IBKR files: every row has its note in the form of §5 and its proposed cell. Add the `ibapi` table of B11: each criterion met, met with a wrapper in the adapter, or not met, with the note that shows it | `execution-ibkr.md`, `data-ibkr.md` | M0-06, M1b-20, M1b-21 | No IBKR row is without a note; the table covers every criterion of B11 |
| M1b-23 | F | Strict review of the two IBKR files against the raw captures: the capture hashes match, and each program that ran is the one on the pass list; each "shown" is in the capture; the scan of rule 8 reports nothing; each proposed cell follows 26 §2 and 31 §2. Then the accepted IBKR cells are written into 31 §4 and §5 with their policy and their link (B19) | `execution-ibkr.md`, `data-ibkr.md`, 31 | M1b-22 | Fable's findings are answered; every IBKR cell of 31 holds its accepted status, or NOT_TESTED with its reason and milestone |

### F. tastytrade sandbox (after IBKR)

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-24 | O | Sandbox, read side: sign-in from the keychain item; token renewal through one store that never runs two renewals at once (17b L-21); the account stream across a forced disconnect, with its own keep-alive and how and after how long a dead connection shows (CR-50); what the venue reports at sign-in that tells the sandbox from a live account (CR-48); the times the server names in its replies and stream messages, against the computer's clock (CR-188); option symbols for SPXW, SPY and QQQ mapped to ContractId and back; balances with their times, and how often they change over one session (B16). Rows: T-CONF-014, 015, 016, 031 | `execution-tastytrade.md` | M1b-06, M1b-22 | Notes for the four rows |
| M1b-25 | O | Sandbox single-leg order run, SPX, then SPY, then QQQ, as far as option orders fill there (M1b-11): the life cycle of M1b-17, with the refused order, the refused change (here the change of quantity, which tastytrade's documentation rules out), the sell beside a working buy of row T-CONF-032 (CR-36), ended as in M1b-17 with both test orders confirmed dead, and the fill while the program is away; the replace request (the new order id, and in what order the end of the old order and the start of the new one are reported); whether a client reference is accepted and comes back on every status and execution, which decides rule 1 of 05 §1a, and how an order is found by it; order lookup and the day's history, closed and cancelled orders included; when fees arrive (row 9 of 31 §5a); T-CONF-020 from documentation and any refusal seen (B8). The acknowledgement time of each order is kept (B16). Rows: T-CONF-001, 002, 003, 004, 005, 007, 008, 009, 010, 012, 013, 016, 017, 020, 032, 033 (limit and market order) | `execution-tastytrade.md` | M1b-24 | Notes for the rows; the sandbox account is flat |
| M1b-26 | O | Sandbox multi-leg run, inside one day because of the daily wipe: a vertical and an iron condor, one order each (per tastytrade's documentation up to four legs); a buy-to-close of one leg with a fresh position query; the transaction history and the fees of the same day. What needs a second day keeps its reason and waits for M5: the history window beyond a day, fees that arrive later, and expiry. Corrections and busts wait for live use in M7 (ADR-0039). A limit buy at one tick is left working until its session ends (T-CONF-033). Straight after the last order a run with no order request shows the sandbox account flat. Rows: T-CONF-006, 010, 011, 013, 018, 019, 033 (combination order, and the end of an unfilled order) | `execution-tastytrade.md` | M1b-25 | Notes for the rows; the sandbox account is shown flat before its wipe |
| M1b-27 | O | Complete the tastytrade file: every row has its note and its proposed cell; the answer to rule 1 of 05 §1a is stated with the note that shows it | `execution-tastytrade.md` | M1b-26 | No tastytrade row is without a note |
| M1b-28 | F | Strict review of the tastytrade file against the raw captures, and the accepted cells written into 31 §4, as M1b-23 | `execution-tastytrade.md`, 31 | M1b-27 | As M1b-23, for tastytrade |

### G. The DXLink stream

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-29 | O | DXLink data run on the owner's live account (B5, B17), by a program with no order request and no account-changing request in its code, passed by Fable before its first run (rule 12), signed in with the read-only grant and started by the owner in the hours the owner allows (B15). Its first step shows whether that grant takes the quote token; if it does not, the run stops and the owner decides. Then: the quote token and its life across more than a day (per tastytrade's documentation 24 hours), with renewal and no gap in the stream; rows T-CONF-021 … 030; T-CONF-024 per kind of subscription as in M1b-12. The quote interval of T-CONF-021 and the history depth and fill time of T-CONF-028 are measured as in M1b-21 (CR-30, CR-32), and so is what comes while the market is closed (CR-184, CR-185), here overnight too. Whether market-data values are stored follows B10 | `data-dxlink.md` | M1b-07, M1b-21 | Notes for the ten rows |
| M1b-30 | O | Complete the DXLink file: every row has its note and its proposed cell | `data-dxlink.md` | M1b-29 | No DXLink row is without a note |
| M1b-31 | F | Strict review of the DXLink file against the raw captures, and the accepted cells written into 31 §5, as M1b-23 | `data-dxlink.md`, 31 | M1b-30 | As M1b-23, for the DXLink stream |

### H. Licences

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-32 | F | Licence file: for each row of 31 §6 the exact question; the provider's current terms document (title, version or date, address) and the clause that seems to answer it, as a pointer and a one-line paraphrase, never a copy of the text; the owner's answers of M1b-02; and whether reading settles the row or the provider must be asked in writing. Reviewed as rule 12 says | `licences.md` | M1b-01, M1b-02 | Each of the six rows has its question, its document and its next step |
| M1b-33 | V | Answer each licence row: read the clause, or ask the provider in writing and keep the reply. A row without a clear yes is not VERIFIED (B9) | none | M1b-32 | Every row has the owner's answer with its date, or the date it was asked with no reply yet |
| M1b-34 | F | Write each answer of M1b-33 into the licence file and into its row of 31 §6, with its status and its link, one pull request per row as the answers arrive and without waiting for the other rows (B19). Reviewed as rule 12 says | `licences.md`, 31 | M1b-32; each row after its answer in M1b-33 | Every answered row of 31 §6 is VERIFIED or NOT_PERMITTED with its link; a row still open says when it was asked |

### I. Results
M1b-35 to M1b-37 run twice: once for the rows that the first part of M2 needs, and once for the rest (ADR-0062). No run and
no task is added.

| ID | Owner | Task | Files | Needs | Done when |
|---|---|---|---|---|---|
| M1b-35 | F | The M1b report for the owner: every row of 31 §4, §5 and §6 with its status and its note, or its reason and the milestone that tests it; the nine behaviours of 31 §5a, each confirmed or corrected; the `ibapi` recommendation against B11; rule 1 of 05 §1a; what T-CONF-003 and 004 show for 13 §3; the measured summary intervals and acknowledgement times with a proposed figure for the two settings (B16); the scan window against each provider's capacity; the two data providers side by side for M2, with what choosing the DXLink stream would change in 27, which keeps tastytrade out of M2 today; the captures kept under B10; the answers to the eight rows of §2 (D-54), those for the M1 list as soon as their runs have ended; and what a practice account could not show | `docs/proposals/` | M1b-23, M1b-28, M1b-31, M1b-34 | The report has had its independent review (rule 12) |
| M1b-36 | V | Decide from the report: the data provider for M2; `ibapi` or a client of our own (D-06); the two measured settings; anything else the report puts to the owner | none | M1b-35 | The owner's decisions are given in writing |
| M1b-37 | F | Decision record of the results, under the next free ADR number, for the rules and defaults they change: 31 §7 and 02 for the IBKR client; the two defaults in 18; rule 1 of 05 §1a; `routing.data_venue` if the owner's choice differs from the shipped value; 27 §2 and §3 if the owner chooses the DXLink stream for M2, which 27 keeps out of M2 today; each policy written as proposed (B19); and the list of engine rules that rest on a behaviour the spike corrected, handed to the decision record of the M1 planning. The cells of 31 are already in (B19). Add the register rows | `docs/adr/`, 02, 05, 18, 27, 31 | M1b-36 | Spec checker green; the record has had its independent review; the owner has read it and renewed the freeze |
| M1b-38 | O | Last check of the IBKR paper account, by a run with no order request and the read-only setting off, which the closing line states: no position and no working order is left from the spike. The sandbox was checked in M1b-26, before its wipe | `execution-ibkr.md` | M1b-23 | The paper account is shown flat |
| M1b-39 | V | Sign-off: remove the keychain items of B14 and write "M1b done". The spike folder stays until the adapters have repeated the rows (rule 3); deleting it is carried into the M5 task list (§10) | none | M1b-37, M1b-38 | The owner has written "M1b done" |

## 8. Order

```
A  M1b-01 (after M0-02);  02, 04, 08 at once;  03 after 08
B  M1b-05, 06 and 07 after 03
C  M1b-09 … 12 (after 01 and 04; 10 and 12 also after 02) → 13 (also after 03)
D  M1b-14 (after M0-57, 03 and 08) → 15
E  M1b-16 (after 05, 06, 13 and 15) → 17 → 18 → 19 → 20;  21 after 16;
   22 after 20, 21 and M0-06 → 23
F  M1b-24 (after 06 and 22) → 25 → 26 → 27 → 28
G  M1b-29 (after 07 and 21) → 30 → 31
H  M1b-32 (after 01 and 02) → 33 and 34, row by row
I  M1b-35 (after 23, 28, 31, 34) → 36 → 37;  38 after 23;  39 last
```

The licence questions (H) and the owner's answers (A, B) start first, because a provider's reply
can take weeks. IBKR runs never overlap: there is one gateway, and one read-only setting at a
time. An order run needs a full trading day in United States market hours. M1b-20 needs two
trading days in a row. M1b-16 and M1b-29 run for more than a day. Each sandbox run fits inside
one day.

39 tasks: Opus 19, Fable 10, Veera 10.

## 9. Risks

| Risk | What happens | Answer |
|---|---|---|
| A run uses a sign-in, a port, an API application or a data session of V1 | V1 loses its session, its grant or its market data while it trades | M1b-03 first; a paper sign-in, a gateway port and an API application of the spike's own; the guard refuses V1's ports and client ids; a run that shares market data or data sessions with V1 only in the hours the owner allows; no retry after a failed sign-in (B15) |
| An order program is pointed at a live account | A real order | The guard checks the port, the account number and the host; the live sign-in has the read scope only and no order program reads it; the owner starts every order run, through the launcher (rule 6) |
| A token, an account number, market data or a detail of V1 reaches a file or the public repository | A security, privacy or licence breach that cannot be taken back | The capture writer removes them before the disk; V1's details stay in the guard settings file; notes are written and scanned by the note writer; Fable reviews the shared parts before any venue is contacted (M1b-15) |
| A program is changed after its review, or started without it | Unreviewed code speaks to a broker | Every run that contacts a venue starts through the launcher, which builds and starts only a hash on the reviewer's pass list (rule 12) |
| A run dies with an order working | An order is left open on a practice account | The clean-up program and the manual steps of rule 6; the flat checks of M1b-26 and M1b-38 read orders with the read-only setting off |
| The gateway's read-only setting hides orders | An empty order list is taken as "no working order" | Rule 7: order information is read only with the setting off, and the note states the setting |
| The sandbox is wiped every day, and option orders may not fill in it | tastytrade rows that need a second day or an option fill stay untested | Every sandbox row is shown inside one day; the rest keeps its reason and waits for M5, where 27 allows owner-approved smallest live orders |
| Practice accounts fill by simulation | A cell is certified on behaviour the live venue does not have | 31 §2 defines certification on practice accounts; the report lists what they could not show; the adapters repeat the rows in M2 and M5; M7 requires every cell needed for live |
| The IBKR account has no OPRA or Cboe index data for the API, or the paper session receives none | The IBKR data rows cannot be run | Those rows keep that reason, and IBKR data cannot be chosen for M2 until they are run. Subscribing costs money and is the owner's decision |
| The `ibapi` crate lacks a message the adapter needs | The IBKR adapter needs a client of our own | Found here and not in M2; the criteria are fixed before the runs (B11); the fallback is already named in 31 §7 |
| A read-only grant cannot take the quote token | The DXLink rows cannot be run as B5 says | The documentation is read first; if it is silent, the first step of M1b-29 shows it, and the run stops there for the owner to decide |
| A provider does not answer the licence question | Its row stays unverified, and the recorder may not write its data in M2 | The questions go out first; the row records the date asked (M1b-33) |
| The pacing test annoys a venue | A practice account is restricted | Once, harmless requests only, and only where the venue publishes a number (B8) |
| The long runs need the Mac awake for more than a day | Rows T-CONF-015 and 030 are not measured | The owner decides in M1b-08; without it the rows keep their reason |
| The spike grows into an adapter | Product code written outside test-first work and review | Rules 2 and 3: nothing is copied into `crates/`, and the programs are deleted once the adapters have repeated the rows |
| M1b takes the agents' time from M0 | The first milestone slips | Rule 13. M1b needs M0-02, M0-06 and M0-57 from M0 and shares only the decision register with it |
| Market holidays and short sessions | Order runs and the two-day run slip | Order runs only on full trading days |

## 10. Beside and after M1b

**Beside.** M0 goes on by its own list. The M1 task list is written when the owner writes "M0
done". If M1b is not finished by then, the decision record of the M1 planning says which order
rules still rest on documented behaviour (31 §5a).

**After.** M2 (IBKR paper) starts only when M1 and M1b are both done (27 §2). Its recorder may
write a provider's data only where the licence row is VERIFIED (REQ-MD-024). A provider's reply
to a licence question that arrives after M1b is written into 31 the same way (B19). The M5 task
list carries the deletion of the spike folder, once both adapters have repeated their rows; the
captures kept under B10 stay.
