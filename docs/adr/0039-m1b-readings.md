# ADR-0039 — Readings for the capability spike M1b

**Status:** Accepted — owner decision D-48 ("Approve M1b list", 2026-12-23), for the nineteen
readings B1 … B19 of `docs/proposals/2026-12-23-m1b-task-list.md` §3. Section F holds the points
that go beyond that approval. The record has had its independent review (Verification). **The
freeze is not yet renewed.** The record waits for the owner, who confirms the two reworded
requirements by name. No run of the spike happens before the renewal.
**Changes the wording of two requirements:** REQ-TEST-005 (B17) and REQ-MD-004 (B18). No
requirement is added or retired.
**Amends:** ADR-0023 (point 5: for the market-data rows of the DXLink stream, evidence may also
come from a data-only session on the owner's live account) and ADR-0034 (the layout gains
`testdata/conformance/`; point 6: evidence notes are committed too).

## Context
The capability spike M1b finds out, on practice accounts, what IBKR, tastytrade and their data
streams really do, before any adapter is written (27 §2, 31 §8). Planning it showed nineteen
points that the frozen text leaves open, or on which two places disagree. The task list gives one
recommended reading for each (its §3). Two readers (Claude Opus 5.6) reviewed the list one after
the other, and their 47 points are worked in. The owner approved the list with all nineteen
readings as recommended (D-48). The question put to the owner named B17 and B18, because each
changes the wording of a requirement.

Task M1b-01 of that list writes the readings down, and this record is that task. It decides
nothing again, except the points marked † in section F. Nine readings change frozen text: B1 … B4, B9, B10 and B17 … B19. The other ten,
B5 … B8 and B11 … B16, are rules for the spike itself and are recorded as decided.

The wording of a reading is the column "Recommended reading" of §3 of the list, as approved on
2026-12-23. Where this record shortens a reading, the words of the list hold.

## Decision

### A. Readings that change frozen text

| Reading | What it says | Where |
|---|---|---|
| B1 | A cell that cannot be tested on a practice account stays NOT_TESTED, and its row gains the reason and the milestone that tests it. M1b is done when no cell is without a status or that reason | 27 §2 (exit of M1b); the reason is written in the new table of 31 §4 and §5 |
| B2 | A run of M1b has no adapter. Its evidence names, in place of the adapter commit, the content hash of the spike program, the toolchain and the client-library versions. The statuses stay as they are. The adapters repeat their rows under their own commit: the IBKR rows in M2, the IBKR combination rows T-CONF-006 and T-CONF-018 in M4, the tastytrade rows in M5. A cell the adapter cannot repeat there goes back to NOT_TESTED. The exit of M2 excepts the combination rows and a cell whose recorded reason names a later milestone | 26 §2, 31 §2, 27 §2 (exit of M2) |
| B3 | Evidence has two layers. The evidence note is in the repository under `testdata/conformance/`, one file per venue or provider, and holds no account number, no secret, no price and no quote value. The raw capture stays on the owner's machine, outside the project folder, and the note carries its SHA-256. A capture never holds a credential or a token and holds a placeholder in place of every account number. 31 gains, for each cell, a place for the policy of a LIMITED cell and for the link to its note | 04 §9, 26 §2, 31 §2, §4, §5 |
| B4 | M1b sends no live order. A tastytrade cell that needs one waits for M5. An IBKR cell that needs one waits for M7, which allows the owner-approved certification orders for IBKR, one by one | 27 §3; the exit of M2 in 27 §2 |
| B9 | In 31 §6, VERIFIED means the terms were read and allow the use. A third status, NOT_PERMITTED, means they were read and do not; the recorder treats it as NOT_VERIFIED. A row that asks for a fact and not for a permission is VERIFIED when the fact is recorded with its document, "none held" included | 31 §6 |
| B10 | No program stores a market-data value, in any run, until that provider's storing question is VERIFIED in 31. Until then a capture keeps message types, field names, presence, times and counts. The limit price of our own order and the price, fee and cash of our own execution are order records: the raw capture keeps them, the note never does | 26 §2, 31 §2 |
| B17 | A data-only session on the owner's live account is evidence for the market-data rows T-CONF-021 … T-CONF-030 of the DXLink stream | REQ-TEST-005, 26 §2, 31 §2 |
| B18 | For the choice of a data provider, LIMITED with its stated policy is enough; NOT_TESTED and UNSUPPORTED are not. This is judged on the cells the engine depends on: T-CONF-021 … T-CONF-028, and T-CONF-030 for the DXLink stream. T-CONF-029 never decides the choice. "Certified" in the exits of 27 §2 is read the same way (narrowed for three cells, section F). REQ-SPR-012 is not touched: automatic buyback still needs CERTIFIED cells | REQ-MD-004, 11 §1, 18, 31 §8, 27 §2 |
| B19 | Writing a status, its policy and its evidence link into a cell of 31 §4 or §5, or an answer into a row of §6, is the use the file is made for. It needs the strict review and the owner's merge, and no further decision record: this record is the one that allows it. A policy that only applies a rule or a setting the specification already has enters with its cell. A policy that would add or change engine behaviour is written as proposed and binds nothing until the record of the M1b results (task M1b-37). Changing a rule, a default or a requirement because of a result needs that record and the freeze. A licence row counts from the day its answer is merged | 31 §2, §6, 27 §1, `CLAUDE.md` §2; and 00 and `docs/README.md` (section F) |

The evidence note has the eight fields of §5 of the task list: Documentation, Run, Sent, Came
back, Shows, Raw capture, Proposed cell, Review. A price is written there as a rule ("at the
ask"), never as a number.

### B. The two requirements

The owner confirms each by name when renewing the freeze.

**REQ-TEST-005 (B17).** One clause is added at the end. Nothing else changes.

Old words:

> Each venue adapter SHALL be certified per capability with status CERTIFIED, LIMITED, UNSUPPORTED or NOT_TESTED; every cell SHALL start NOT_TESTED, and UNSUPPORTED or CERTIFIED SHALL be set only with official API documentation and evidence from the IBKR paper account or the tastytrade sandbox, and from owner-approved smallest-size live orders only for what those cannot show.

New words:

> Each venue adapter SHALL be certified per capability with status CERTIFIED, LIMITED, UNSUPPORTED or NOT_TESTED; every cell SHALL start NOT_TESTED, and UNSUPPORTED or CERTIFIED SHALL be set only with official API documentation and evidence from the IBKR paper account or the tastytrade sandbox, and from owner-approved smallest-size live orders only for what those cannot show; a data-only session on the owner's live tastytrade account, one that sends no order and no account-changing request, SHALL also count as evidence for the market-data rows T-CONF-021 … T-CONF-030 of the DXLink stream.

**REQ-MD-004 (B18).** The words "whose capability cells are CERTIFIED in 31" are replaced.
Nothing else changes.

Old words:

> The market-data provider SHALL be configured once, for every instrument (ADR-0021), and SHALL be chosen only from providers whose capability cells are CERTIFIED in 31; WHEN tastytrade's DXLink stream is the provider it SHALL own option quotes, Greeks and option history, with IBKR as the named fallback, and the bars of one series SHALL never mix providers.

New words:

> The market-data provider SHALL be configured once, for every instrument (ADR-0021), and SHALL be chosen only from providers for which every capability cell the engine depends on (T-CONF-021 … T-CONF-028, and T-CONF-030 for the DXLink stream) is CERTIFIED, or LIMITED with a stated policy, in 31; WHEN tastytrade's DXLink stream is the provider it SHALL own option quotes, Greeks and option history, with IBKR as the named fallback, and the bars of one series SHALL never mix providers.

### C. The edits, place by place

"New" in the first column means that the words are added and no frozen words are removed.

**27 — Roadmap**

| Place | Old words | New words |
|---|---|---|
| §1, marker `DESIGN_FROZEN`, column "Who" (B19) | A later change to the frozen text needs an ADR and a renewed freeze; the register (`docs/adr/README.md`) holds each renewal | A later change to the frozen text needs an ADR and a renewed freeze; writing a result into a cell or a licence row of 31 is not such a change: it needs the strict review and the owner's merge (31 §2, §6); the register (`docs/adr/README.md`) holds each renewal |
| §2, row M1b, exit criteria (B1) | 31 filled: every cell CERTIFIED, LIMITED or UNSUPPORTED with evidence | 31 filled as 31 §8 says: every cell is CERTIFIED, LIMITED or UNSUPPORTED with evidence, or stays NOT_TESTED with the written reason why it cannot be tested yet and the milestone that tests it |
| §2, row M2, exit criteria (B2, B4) | IBKR conformance cells certified (26 §2) | IBKR conformance cells certified (26 §2), except the combination rows T-CONF-006 and T-CONF-018, which M4 certifies, and a cell that is NOT_TESTED with a recorded reason that names a later milestone (31 §8) |
| §2, new paragraph after the exceptions of M0 (B18) | — | **"Certified" in the exit criteria (ADR-0039).** Where an exit criterion above asks for a certified or CERTIFIED cell, a cell that is LIMITED with its stated policy meets it too, as the first paragraph of 31 says for routing. A NOT_TESTED cell does not, unless the criterion itself names the exception. An UNSUPPORTED cell meets a criterion only where the specification says that the engine does not depend on that capability at that venue. Today these are T-CONF-004 (it switches no replace mode on, 31 §4), T-CONF-017 (protection is engine-managed, 31 §4) and T-CONF-029 (information for research planning, 31 §8). Any other UNSUPPORTED cell holds the exit until a decision record says how the engine does without that capability. REQ-SPR-012 is not read this way: automatic buyback needs CERTIFIED cells. |
| §3, row M1b (B3) | Product code. Spike scripts are disposable and stay outside the repository; only the evidence goes into 31 | Product code. Spike scripts are disposable and stay outside the repository; only the evidence notes and the cells of 31 enter it (26 §2) |
| §3, new paragraph under the table (B4) | — | **Live orders for certification (ADR-0039).** M1b sends no live order. A tastytrade cell that needs one waits for M5. An IBKR cell that needs one waits for M7, which allows the smallest-size IBKR certification orders that the owner approves one by one, as M5 does for tastytrade (REQ-TEST-005). |

**26 — Testing, §1 and the evidence rule of §2**

| Place | Old words | New words |
|---|---|---|
| §1, layer 9, column "How" (B17) | adapter suites against the IBKR paper account and the tastytrade sandbox | adapter suites against the IBKR paper account, the tastytrade sandbox and the DXLink data session of §2 |
| New bullet after "A cell changes only with …" (B2) | — | A run of M1b has no adapter (27 §3). Its evidence names, in place of the adapter commit, the content hash of the spike program, the toolchain and the client-library versions. The adapters repeat their rows under their own commit: the IBKR rows in M2, the IBKR combination rows T-CONF-006 and T-CONF-018 in M4, and the tastytrade rows in M5. A cell the adapter cannot repeat there goes back to NOT_TESTED. |
| New bullet after it (B3) | — | Evidence is kept in two layers. The evidence note, one per cell, is in the repository under `testdata/conformance/`, in one file per venue or provider; the answers to the licence rows of 31 §6 have a file of their own beside them, `licences.md`. A note holds no account number, no secret, no price and no quote value, and it carries the SHA-256 of its raw capture. The raw capture, which holds the requests and the venue's replies, stays on the owner's machine, outside the project folder. It never holds a credential or a token, and it holds a placeholder in place of every account number: the capture writer removes them before anything reaches the disk (REQ-SEC-003). A capture writer is shown to remove planted values before its first run, and an evidence note is scanned for every account number and keychain value before it is committed. |
| New bullet after it (B10) | — | No program stores a market-data value, in any run, until that provider's storing question is VERIFIED in 31 §6: the IBKR row on storing quotes and bars for IBKR data, the DXLink row for the DXLink stream, and the DXFeed direct row on storing for a direct subscription. Until then a capture keeps message types, field names, presence, times and counts; for market data this narrows "the venue's replies" above. The limit price of our own order and the price, fee and cash of our own execution are order records, not market data: the raw capture keeps them, and the note never does. Once the row is VERIFIED, the raw capture of that provider's data may be kept in full. |
| Bullet "IBKR" (B4) | IBKR: the paper account, through IB Gateway. | IBKR: the paper account, through IB Gateway; a live order only as 27 §3 allows in M7. |
| New bullet after "tastytrade: the sandbox first …" (B17) | — | DXLink stream: a data-only session on the owner's live tastytrade account is evidence for the market-data rows T-CONF-021 … T-CONF-030. Such a session sends no order and no account-changing request. |
| Bullet "A recorded session …" (B3, B10) | A recorded session may repeat a certified result in CI. It never certifies a cell. | A recorded session may repeat a certified result in CI. It never certifies a cell. A recorded session committed for CI follows the note's rule: no account number, no secret, no price and no quote value from a venue; synthetic values stand in their place. |

**31 — Brokers and data**

| Place | Old words | New words |
|---|---|---|
| §2, row CERTIFIED of the status table (B17) | Official documentation and stored evidence from the IBKR paper account or the tastytrade sandbox agree | Official documentation and stored evidence of a kind REQ-TEST-005 allows agree |
| §2, the paragraph under the status table (B2, B17) | Evidence is the stored test run: date, adapter commit, account kind, the request and the venue's replies. Owner-approved smallest-size live orders are used only for what paper and sandbox cannot show (REQ-TEST-005). Certification order: IBKR then tastytrade; SPX, SPY, QQQ (REQ-TEST-009). | Evidence is the stored test run: date, adapter commit, account kind, the request and the venue's replies. A run of M1b has no adapter and names, in place of the adapter commit, the content hash of the spike program, the toolchain and the client-library versions; the adapters repeat their rows under their own commit, and a cell an adapter cannot repeat goes back to NOT_TESTED (26 §2). Owner-approved smallest-size live orders are used only for what paper and sandbox cannot show (REQ-TEST-005). A data-only session on the owner's live tastytrade account is evidence for the market-data rows T-CONF-021 … T-CONF-030 of the DXLink stream. Certification order: IBKR then tastytrade; SPX, SPY, QQQ (REQ-TEST-009). |
| §2, new paragraph (B3, B10) | — | **Where evidence lives (ADR-0039).** A cell that has a result links to its evidence note under `testdata/conformance/`. The rule is in 26 §2. |
| §2, new paragraph (B19) | — | **Writing a result (ADR-0039).** Writing a status, its policy or reason and its evidence link into a cell of §4 or §5 is the use this file is made for. It needs a strict review by a model that did not write the cell, which checks every claim against its capture, the documentation and the specification, and then the owner's merge. It needs no further decision record and no new freeze. A policy that only applies a rule or a setting the specification already has enters with its cell. A policy that would add or change engine behaviour is written as proposed and binds nothing until a decision record and a renewed freeze adopt it. A proposed policy is not a stated policy: until it is adopted, the engine and every exit treat its cell as NOT_TESTED. The owner may name in advance a provider that rests on such a cell; it becomes the chosen provider only when the policy is adopted. Changing a rule, a default or a requirement because of a result needs a decision record and a renewed freeze. |
| §4, new paragraph at the end, followed by an empty table with the columns Test, Venue, "Policy, or reason and milestone", Evidence note (B3, B1) | — | **Policy, reason and evidence of a cell (ADR-0039).** The matrix above holds each cell's status. The table below holds the rest, one line per cell: the policy of a LIMITED cell; for a NOT_TESTED cell whose result was written, or that went back to NOT_TESTED, the reason and the milestone that tests it (§8); the reason code of the refusal, or "—", for an UNSUPPORTED cell; "—" for a CERTIFIED cell; and the link to the cell's evidence note (§2). A line is added when a cell's result is written. There is none yet. |
| §5, new paragraph at the end, followed by the same empty table with "Provider" in place of "Venue" (B3, B1) | — | **Policy, reason and evidence of a cell (ADR-0039).** As in §4: one line per cell, added when the cell's result is written. There is none yet. |
| §6, new row "DXFeed direct", status NOT_VERIFIED, after the row of the same name (section F) | — | May data received over the subscription be stored and reused for personal research? |
| §6, new paragraph at the end (B9) | — | **Statuses (ADR-0039).** VERIFIED means that the terms were read and allow the use. A third status, NOT_PERMITTED, means that they were read and do not allow it; the recorder treats such a row as NOT_VERIFIED. A row that asks for a fact and not for a permission (which subscriptions the account holds, whether a direct subscription exists, the owner's data sets) is VERIFIED when the fact is recorded with its document, "none held" included. A fact row that is VERIFIED permits nothing: a provider's data is recorded or stored only when a row that asks for the permission to store it is VERIFIED. For the owner's historical data sets, that permission is the `licence` field of `research/datasets.toml` (32 §2). |
| §6, new paragraph after it (B19) | — | **Writing an answer (ADR-0039).** Writing the owner's answer into a row, with its status and its evidence, is the use this file is made for. It needs the review and the owner's merge that §2 names, and no further decision record and no new freeze. A row counts from the day its answer is merged. The evidence is an entry in `testdata/conformance/licences.md`: a pointer to the document, its date and a one-line paraphrase. The document itself stays with the owner; the entry holds no account number and no copied text. |
| §8, second sentence (B18) | The owner then chooses the data provider for M2 from the certified cells. | The owner then chooses the data provider for M2 from the providers that REQ-MD-004 allows: every cell of §5 that the engine depends on (T-CONF-021 … 028, and T-CONF-030 for the DXLink stream) is CERTIFIED, or LIMITED with a stated policy. T-CONF-029 is information for research planning (26 §2b) and never decides the choice. |

**04, 11, 18, 00, `docs/README.md` and `CLAUDE.md`**

| Place | Old words | New words |
|---|---|---|
| 04 §9, new line in the tree under `testdata/`, after `ledger/` (B3) | — | conformance/ evidence notes for the cells of 31, one file per venue or provider (26 §2), and licences.md for its §6 |
| 04 §9, the closing rule (B3) | Only fixtures, permanent tests and registered studies are committed. | Only fixtures, permanent tests, evidence notes and registered studies are committed. |
| 11 §1, paragraph "Provider" (B18) | It may be set only to a provider whose capability cells are CERTIFIED in 31. | It may be set only to a provider for which every capability cell the engine depends on is CERTIFIED, or LIMITED with a stated policy, in 31; the requirement names those cells. |
| 18, row `routing.data_venue`, column "Bounds" (B18). The default is not changed | linked venues whose data cells are CERTIFIED (31); one for every instrument (ADR-0021) | linked venues for which every data cell the engine depends on is CERTIFIED, or LIMITED with a stated policy (31; the requirement names the cells); one for every instrument (ADR-0021) |
| `CLAUDE.md` §2, first paragraph, last sentence (B19) | A change to it needs an ADR, the owner's approval and a new freeze. | A change to it needs an ADR, the owner's approval and a new freeze; writing a result into a cell or a licence row of 31 is not such a change: it needs the strict review and the owner's merge (31 §2, §6). |
| 00, the rule under the status lines, and `docs/README.md`, "Rules for these documents" (B19) | — | Writing a result into a cell or a licence row of 31 is not such a change: it needs the strict review and the owner's merge (31 §2, §6). |

**Bookkeeping.** The index `00` gains one status line that says the freeze is not yet renewed.
`docs/adr/README.md` gains the index row of this record and the mark "amended by 0039" in the
rows of ADR-0023 and ADR-0034, and each of these two records gains its dated note. Nothing else
is changed: not the M1b task list, not `CLAUDE.md` §4, and no file outside `docs/` and
`CLAUDE.md`.

### D. Readings recorded as decided

These change no frozen text. They are rules of the approved task list and hold for every task
of the spike.

| Reading | Decided |
|---|---|
| B5 | The owner's live tastytrade account is used for data only. The data program is a separate program with no order request and no account-changing request in its code. Its sign-in is a grant of its own with the read scope only, so that the venue itself refuses an order. Whether such a grant can take the quote token is read from the documentation, or shown by the first step of the data run; if it cannot, the run stops and the owner decides. No order program ever reads this sign-in. The owner starts the program |
| B6 | The owner starts every run that can send an order, after reading its run sheet, and only through the launcher, which starts nothing but a program the reviewer has passed. Opus writes the program and reads the result |
| B7 | One contract, or one of each leg. A row that cannot be shown with one names its larger quantity in the run sheet. Stock that an expiry delivered is closed up to the delivered quantity. The program refuses anything above the sheet's figures |
| B8 | The pacing row T-CONF-020 is provoked once, on the practice account, with harmless requests that are not orders, a little above the documented limit, and only where the venue publishes a number. Otherwise the cell keeps its reason (B1). No run searches for an unknown limit |
| B10, second half | Once a provider's storing question is VERIFIED, the captures of its data runs are kept in full in the owner's folder, on the days the owner starts a run; no schedule is installed. They are listed in the M1b report with their checksums, are not deleted with the spike, and are registered as a data set only in M3, when the quality checks of 32 §2 exist |
| B11 | What decides D-06 is fixed before the runs. The `ibapi` crate is kept if, without changing its code: (a) every IBKR row of 31 §4 and §5 that M1b runs can be run through it; (b) it hands over error codes with their order id, the next valid id, the permanent id, the order reference, combination orders, executions with their id, commission reports, completed orders and the account summary; (c) a forced disconnect and the gateway's daily restart can be handled by the caller; (d) its licence is on the list of `deny.toml`. A gap that a thin wrapper in the adapter closes is acceptable. A missing or wrong message on the wire is not. The owner decides on the table the spike produces |
| B12 | Opus develops the spike and Fable reviews it strictly, which matches the row "Broker and feed I/O" of `CLAUDE.md` §4. The reading let this record carry a change of the two rows for the UI and the Tauri shell only once the owner confirms it. The decision register holds no such confirmation, so `CLAUDE.md` §4 is not changed |
| B13 | The spike lives in a folder outside the project folder that the owner names, not in `Work bench/`: a copy or an archive of the project folder must never carry captured data |
| B14 | The spike uses keychain items of its own, `com.intellect.v2.spike.<name>`: the sandbox sign-in, the live data sign-in, and one item for each account number the filter must know. The owner creates them and removes them at sign-off. No agent reads, prints or copies a value. A run refuses to start when an item it needs is missing |
| B15 | A broker sign-in that V1 uses counts as V1's. No run signs in with it, connects to a gateway, a port or a client id V1 uses, or touches an API application, a secret or a grant V1 may use. The guard refuses V1's ports and client ids. A program stops after one failed sign-in and never tries again by itself. The owner says what V1 uses; no agent looks, and no detail of V1 enters the repository. A run that shares market data or data sessions with V1 runs only in hours the owner allows; if V1 is active in all of them, the owner accepts the overlap in writing for that run, or its rows keep their reason |
| B16 | `venue.{venue}.account_summary_max_age_s` and `sim.latency_ms` are measured on both venues, and the report gives each distribution. Acknowledgement time is the time from handing an order to the connection until the first message of the venue that names it. The first setting has one value per venue. The second is one setting for both: the report proposes the slower venue's figure. The report says that a practice account's timing is not a live account's. The owner confirms the figures, and the defaults of 18 change only with the record of the results |

### E. Open rows this record does not rely on

Section B of ADR-0037 lists accepted decisions whose text is not written, and its section C the
rows that wait for the owner. Some of them touch the same places. For each of them the frozen
words stand.

| Row | Its state | What this record does |
|---|---|---|
| CR-53, no shipped default for the data provider | Accepted, text not written; due when M1b ends | B18 changes the bounds of `routing.data_venue` in 18. The default `tastytrade` stays as frozen; CR-165, accepted by D-54 and not written, will change CR-53. With every data cell NOT_TESTED no venue meets the bounds today, as before this record |
| CR-51, when a certification lapses | Accepted, text not written; due before the M2 task list | The sentence of B2, "a cell the adapter cannot repeat there goes back to NOT_TESTED", is written as D-48 approved it. It is not the lapse rule of CR-51, and nothing here relies on that rule |
| CR-30, option history of ten regular sessions | Accepted, text not written; due before the M1 task list | 26 §2b still asks T-CONF-028 for 5 sessions. The measurement of ten sessions is in the task list since ADR-0037 |
| CR-36, the rule for a venue that refuses a sell beside a working buy | Accepted, text not written; due before the M1 task list | T-CONF-032 is a row like the others. No rule is written |
| CR-32, CR-48, CR-50, CR-52, CR-78 | Accepted, text not written | CR-78 waits for what the spike shows on older option data. The others add measurements to the spike and no text here |
| CR-40, CR-69 | Open with the owner | Not touched: the wider scope of T-CONF-017, the spread close with a leg that has no bid |

### F. Points beyond the owner's approval

Each was needed to write a reading down, or was found while writing it. Where a reading left a
choice, the smaller or stricter one is written and the other is named, except in two † rows,
which are looser and say so: the UNSUPPORTED cells, which narrow B18, and the provider named on a
proposed policy. None adds a requirement.
The rows marked † came out of the independent review. The architect took them as the reviewer
recommended; no earlier answer of the owner names them. The owner confirms every row by renewing
the freeze.

| Point | Written here | Other reading | Where |
|---|---|---|---|
| The form of the place in 31 (B3) | One table under each matrix, one line per cell, empty today. The 32 rows of the two matrices are not touched | Two more columns in each matrix; or the policy and the link inside the status cell | 31 §4, §5 |
| The reason of a NOT_TESTED cell (B1) | It is written in that same table and enters 31 the same way as a policy: the review and the owner's merge | A sentence in the column "Documentation says" of the matrix row | 31 §2, §4, §5 |
| Which runs the evidence and capture rules bind (B3, B10) | Every certification run. The rules sit in the evidence rule of 26 §2, which holds for every milestone, so the adapters' runs of M2, M4 and M5 are bound too. This is the stricter reading | The runs of M1b only. The task lists of M2 and M5 would then state their own rule | 26 §2, 31 §2 |
| What "data-only" means, and whose account (B17, B5) | REQ-TEST-005 and 26 §2 say that such a session sends no order and no account-changing request, in the words of B5. They name the account: the owner's live tastytrade account | The bare sentence of B17. "Data-only" would then be defined only in the task list | 01, 26 §2 |
| The cell ids inside REQ-MD-004 (B18) | The requirement names the cells itself. 11 §1 and 18 point to it; 31 §8 repeats them for the choice at the end of M1b | The requirement says "the cells the engine depends on", and 31 alone names them | 01, 11 §1, 18, 31 §8 |
| † An UNSUPPORTED cell and an exit (B18). **Looser than B18 as approved** | Three cells are named that may end UNSUPPORTED without holding an exit: T-CONF-004, T-CONF-017 and T-CONF-029. The specification already says that the engine depends on none of them. Read word for word, B18 would have made the exit of M2 unreachable, because IBKR by its documentation offers neither the request of T-CONF-004 nor the history of T-CONF-029. Any other UNSUPPORTED cell holds the exit | No exception: the exit of M2 waits for the record of the M1b results | 27 §2 |
| The strict review, in the words of 31 (B19) | 31 says what the review is: by a model that did not write the cell, every claim checked against its capture, the documentation and the specification. These are the words of rule 12 of the task list | 31 points to the task list. A frozen file would then rest on a proposal | 31 §2 |
| Which record adopts a proposed policy (B19) | "A decision record and a renewed freeze". For M1b that is the record of its results. 31 is also written into by later milestones | Name the record of the M1b results only | 31 §2 |
| † A fact row permits nothing (B9) | A VERIFIED row that records a fact, for example that a subscription is held, does not open recording. Only a VERIFIED row that asks for the permission to store does | By B9 alone, the fact row of a provider could be read as its permission | 31 §6 |
| † The storing question for a direct DXFeed subscription | A row of its own. The frozen row asks for a fact and for terms in one, and the owner answered yes on 2026-12-24 to the question whether one exists; whether it is his own with DXFeed is still to be confirmed (D-55). The row starts NOT_VERIFIED and permits nothing | Leave the one row. Whether that data may be stored would then be no row's status | 31 §6 |
| † A policy that is only proposed (B19) | It is not a stated policy: its cell counts as NOT_TESTED until the policy is adopted. **Looser part:** the owner may name a provider on it in advance (M1b-36), and it becomes the chosen one when the policy is adopted (M1b-37) | A proposed policy counts at once. The engine would then route on behaviour nobody has frozen | 31 §2 |
| † Proof before the first capture (B3) | A capture writer is shown to remove planted values, and a note is scanned before it is committed, in every milestone. These are the checks of the M1b list | The checks bind M1b only | 26 §2 |
| † A recorded session committed for CI (B3, B10) | It holds synthetic values in place of a venue's prices and quotes | Real values. The repository can be read by anyone, and no licence row allows that | 26 §2 |
| † The evidence of a licence answer (B9, B19) | A pointer, a date and a paraphrase in `licences.md`; the document stays with the owner | The document in the repository, which would publish a contract | 31 §6, 26 §2, 04 §9 |
| † Two more places state the freeze rule (B19) | The clause is written there too, so that no two places disagree | Only the two places B19 names | 00, `docs/README.md` |
| The second half of B10 | Recorded in section D. 26 §2 says only that such a capture "may be kept in full". 32 §2 is not changed | Write the registration in M3 into 32 §2 now | 26 §2 |
| Where the line of B4 sits | A paragraph under the table of 27 §3, which also says that M1b sends no live order. The table lists what a milestone may not contain, so a permission does not fit a row | A clause in the row of M7 | 27 §3 |
| The storing question, named by its question (B10) | B10 says "the first IBKR row of 31 §6". 26 §2 says "the IBKR row on storing quotes and bars", so that a new row order cannot change the meaning. The same row is meant | The words of B10 | 26 §2 |

## Consequences
- The frozen text changes in 00, 01, 04, 11, 18, 26, 27 and 31, in `docs/README.md` and in
  `CLAUDE.md`. None of it binds before the owner renews the freeze.
- Written at the renewal, because none of it is true before: the register row of the renewal,
  as D-47 and D-51 are, with the owner's words; the status lines of this record, of its index row
  and of the index `00`; and the mention in `CLAUDE.md` §2. The task asks to add the register rows.
  D-48 is already there, so no row is added for it now.
- After the renewal the tasks of the list that need M1b-01 may start. The first file under
  `testdata/conformance/` is merged only after the owner's choice of M1b-04.
- The M1b task list is not changed by this record. Its §3 and §5 stay the full wording.
- No code and no test changes. T-MD-004 and T-TEST-005 are planned tests and follow the new
  words when they are written. The TypeScript mock is not touched.
- The record of the M1b results (task M1b-37) writes the rules and defaults that the results
  change. The cells and licence rows of 31 are filled before it, as B19 says.

## Alternatives rejected
These are the other readings the task list named. The owner approved the recommended ones.
- **Evidence notes in a folder under `docs/` (B3).** The adapters' recorded conformance sessions
  will sit in `testdata/` too (26 §2).
- **Opus starts practice-order runs once the owner has approved the sheet (B6).** An agent would
  then hold the trigger of a program that speaks to a broker.
- **Keep no market data of the spike at all (B10).** Each such day is lost for research.
- **Sandbox evidence only for the DXLink rows (B17).** No DXLink cell could then be certified
  before M5, and the DXLink stream could not be chosen for M2.
- **CERTIFIED only for the choice of a provider (B18).** A provider that is short of lines for
  the shipped scan window could not be chosen at all, and M7 could not be reached with a cell
  that 26 §2 itself expects to be LIMITED.
- **Every cell waits for the record of the results (B19).** No capture could then be kept in
  full during M1b.

## Found while writing this record
- **The number.** ADR-0037 says that the first task of the M1b list takes the next free number.
  The number 0038 is held by a record written at the same time, so this one is 0039.
- **A direct DXFeed subscription has no column in 31 §5.** The matrix has IBKR and tastytrade's
  DXLink stream. The frozen text allows a direct subscription that the owner holds, once it has
  passed the same data rows (26 §2, REQ-MD-016), and on 2026-12-24 the owner answered yes to the
  question whether one exists; whether it is his own with DXFeed is still to be confirmed (D-55).
  No task of the M1b list tests it. Whether the spike tests it, and with it the
  column, is a change to that list and is put to the owner once he has confirmed that the
  subscription is his own with DXFeed and not the DXFeed data that comes with tastytrade.
- **The M1b list counts five licence rows in its §1.** There are six with the new row. Its tasks
  M1b-32 … M1b-34 work row by row and cover the sixth.
- **Cells whose event may never occur.** A bust (T-CONF-011) and a late fill after a confirmed
  cancel (T-CONF-012) cannot be provoked on any account, and a venue may publish no number for
  T-CONF-020 (B8). Their recorded reason can name only live use, in M7. What the exit of M7 does
  with a cell whose event never occurred is not decided here. The author of the M7 task list puts
  it to the owner before that list is approved.
- **Two IBKR rows in 31 §6.** The frozen sentence "Until a row is VERIFIED the recorder does not
  write that provider's data" holds for both rows. B10 names only the storing row for the
  captures of the spike. Both are written as they stand.
- **"The tastytrade rows in M5" (B2).** 27 §2 puts the DXLink stream into M5 with the tastytrade
  adapter, so its rows of 31 §5 are repeated there too. B2 does not say so in words. If the owner
  chooses the DXLink stream for M2, the record of the results changes 27.
- **The head of `docs/adr/README.md`** also states the freeze rule, in general words. It is not
  changed.
- **REQ-TEST-005 says how UNSUPPORTED or CERTIFIED is set and is silent on LIMITED.** B17 adds
  one clause and leaves this as it is.
- **28 §6** still names only the paper account, the sandbox and the smallest live orders. It
  describes the adapters' own certification and is not changed.

## Verification
- `node scripts/check-spec.mjs` passes on the text with ADR-0038 and this record (2026-12-24).
- Every "Old words" and "New words" entry of sections B and C was compared with the files by a
  script that ignores line breaks and list marks: each old entry is in the text of `main` before
  the edits, and each new entry is in the edited text and not in the text of `main`.
- No UI file and no Rust file is changed by this record.
- Claude Opus 5.6 read this record and its edits on 2026-12-24, read-only: no blocker, eight major
  and nine minor points. The mandate and every quotation were found right. All seventeen are
  worked in; the choices among them are marked † in section F. A confirming read found them closed
  and three major and five minor points in the rework. Four of the minor ones and all three major
  ones are worked in with the words the reader proposed, and these were not read again. The fifth,
  the dated notes in ADR-0023 and ADR-0034, holds because this text reaches `main` only together
  with the renewed freeze.
- **Who wrote what.** Claude Fable 5.2 drafted the record. Its usage limit was reached before the
  points of the review were worked in, so Claude Opus 5.6 wrote those corrections, in a session
  other than the reviewer's.
