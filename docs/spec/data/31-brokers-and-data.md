# 31 — Brokers and data

The one place that records what each broker and each data source can do, and what the owner is
allowed to do with the data. The engine routes an order or picks a data provider only where the
cell it depends on is CERTIFIED or LIMITED with a stated policy (REQ-MD-004, REQ-TEST-005).

Nothing in this file is assumed. Every cell starts NOT_TESTED. The "documentation says" columns
are reading notes from 2026-12; they are not evidence and are checked in milestone M1b (27).

## 1. Scope (ADR-0023)

| Role | In scope |
|---|---|
| Execution venues | IBKR through IB Gateway; tastytrade; the built-in simulator |
| Market-data providers | IBKR market data; tastytrade's DXLink stream (DXFeed data). A direct DXFeed subscription only if the owner holds one (REQ-MD-016) |
| Instruments | SPX (SPXW options), SPY, QQQ; the VIX index for context |

DXFeed is a data source. It is never an execution venue (REQ-G-003).

## 2. Cell status

| Status | Meaning | Who sets it |
|---|---|---|
| NOT_TESTED | Nothing proven | Default |
| CERTIFIED | Official documentation and stored evidence of a kind REQ-TEST-005 allows agree | The certification run, reviewed |
| LIMITED | Works with a stated restriction; the policy column says how the engine behaves | Same |
| UNSUPPORTED | Proven not to work; the engine refuses the action with a reason code | Same |

Evidence is the stored test run: date, adapter commit, account kind, the request and the venue's
replies. A run of M1b has no adapter and names, in place of the adapter commit, the content hash
of the spike program, the toolchain and the client-library versions; the adapters repeat their
rows under their own commit, and a cell an adapter cannot repeat goes back to NOT_TESTED
(26 §2). Owner-approved smallest-size live orders are used only for what paper and sandbox cannot
show (REQ-TEST-005). A data-only session on the owner's live tastytrade account is evidence for
the market-data rows T-CONF-021 … T-CONF-030 of the DXLink stream. Certification order: IBKR
then tastytrade; SPX, SPY, QQQ (REQ-TEST-009).

**Where evidence lives (ADR-0039).** A cell that has a result links to its evidence note under
`testdata/conformance/`. The rule is in 26 §2.

**Writing a result (ADR-0039).** Writing a status, its policy or reason and its evidence link
into a cell of §4 or §5 is the use this file is made for. It needs a strict review by a model
that did not write the cell, which checks every claim against its capture, the documentation
and the specification, and then the owner's merge. It needs no further decision record and no
new freeze. A policy that only applies a rule or a setting the specification already has enters
with its cell. A policy that would add or change engine behaviour is written as proposed and
binds nothing until a decision record and a renewed freeze adopt it. A proposed policy is not a
stated policy: until it is adopted, the engine and every exit treat its cell as NOT_TESTED. The
owner may name in advance a provider that rests on such a cell; it becomes the chosen provider
only when the policy is adopted. Changing a rule, a default or a requirement because of a result needs a
decision record and a renewed freeze.

## 3. Environments (REQ-G-009)

| Venue | Practice | Live | Engine rule |
|---|---|---|---|
| IBKR | Paper account, through IB Gateway in paper mode | Yes | Paper and live are separate accounts and separate books |
| tastytrade | Sandbox with simulated fills and its own credentials; used for adapter certification only | Yes | Every linked trading account is LIVE and starts in Dry Run (REQ-DRY-001) |
| Simulator | — | — | The one fill model (33 §2); never reaches a broker |

## 4. Execution capability matrix

| Test | Capability | IBKR | tastytrade | Documentation says (unverified) |
|---|---|---|---|---|
| T-CONF-001 | LMT buy and sell | NOT_TESTED | NOT_TESTED | Both support limit orders on options |
| T-CONF-002 | MKT sell | NOT_TESTED | NOT_TESTED | Both; market orders on options may be restricted at times |
| T-CONF-003 | Change a working order in place (`replace_mode` = ATOMIC_AMEND) | NOT_TESTED | NOT_TESTED | IBKR modifies by resending the same order id. tastytrade: to be read |
| T-CONF-004 | Broker cancel-replace in one request (`replace_mode` = BROKER_CANCEL_REPLACE) | NOT_TESTED | NOT_TESTED | tastytrade offers a replace request that issues a new order id. IBKR has no separate request; it modifies in place |
| T-CONF-005 | Cancel, with terminal confirmation | NOT_TESTED | NOT_TESTED | IBKR reports order status `Cancelled`; tastytrade reports through the account stream |
| T-CONF-006 | Native multi-leg order and leg mapping (vertical, iron condor) | NOT_TESTED | NOT_TESTED | IBKR: BAG combo. tastytrade: multi-leg orders, up to four legs |
| T-CONF-007 | Partial fill events | NOT_TESTED | NOT_TESTED | Both report executions per fill |
| T-CONF-008 | Order identity echoed (05 §1a) | NOT_TESTED | NOT_TESTED | IBKR: session order id, stable `permId`, free-text `orderRef`. tastytrade: id assigned by the server and returned only in the reply to the submit; whether it accepts and echoes a client reference is to be verified (05 §1a) |
| T-CONF-009 | Lookup by our id is authoritative, closed and cancelled orders of the session included | NOT_TESTED | NOT_TESTED | IBKR: open and completed order requests. tastytrade: order history query |
| T-CONF-010 | Execution history recovery (window, completeness) | NOT_TESTED | NOT_TESTED | IBKR: executions of the current day by default. tastytrade: transaction history |
| T-CONF-011 | Execution corrections and busts | NOT_TESTED | NOT_TESTED | To be found in the spike |
| T-CONF-012 | Late fill after a confirmed cancel | NOT_TESTED | NOT_TESTED | Possible on any venue; the late-fill watch covers it (REQ-A-026) |
| T-CONF-013 | Commission reports | NOT_TESTED | NOT_TESTED | IBKR: commission report per execution. tastytrade: fees on the fill and the transaction |
| T-CONF-014 | Option contract mapping for SPXW, SPY and QQQ (every class in 05 §1) | NOT_TESTED | NOT_TESTED | SPX weeklies trade under class SPXW; mapping is tested per series |
| T-CONF-015 | Sign-in at start and re-authentication | NOT_TESTED | NOT_TESTED | IB Gateway needs the owner's sign-in and restarts daily. tastytrade: session and refresh tokens |
| T-CONF-016 | Reconnect and resync | NOT_TESTED | NOT_TESTED | To be found in the spike |
| T-CONF-017 | Native OCO or broker-side stop | NOT_TESTED | NOT_TESTED | Not required: protection is engine-managed (13). Recorded for information |
| T-CONF-018 | Buy-to-close of one leg of a spread, with a fresh position query after the fill | NOT_TESTED | NOT_TESTED | Prerequisite of REQ-SPR-012 |
| T-CONF-019 | Expiry: exercise, assignment and cash-settlement reporting | NOT_TESTED | NOT_TESTED | SPX is cash-settled, European. SPY and QQQ are physically settled, American |
| T-CONF-020 | Rate and pacing limits for orders | NOT_TESTED | NOT_TESTED | IBKR: about 50 messages a second per connection. tastytrade: to be read |
| T-CONF-031 | Account summary: equity, buying power and how often they refresh | NOT_TESTED | NOT_TESTED | IBKR: the account summary is reported to refresh about every three minutes; account updates arrive more often. tastytrade: balances by request and on the account stream. The measured interval replaces the shipped `venue.{venue}.account_summary_max_age_s` (30 §3) |
| T-CONF-032 | A sell accepted while a buy on the same contract works | NOT_TESTED | NOT_TESTED | Neither venue's documentation was read for this. Protection is placed at the first fill while the rest of the entry still works (REQ-PRT-001, 07), so a venue that refuses needs a rule of its own, written after this row is tested (ADR-0037) |
| T-CONF-033 | Day order for every order class (13 §5a) | NOT_TESTED | NOT_TESTED | Neither venue's documentation was read for this. Every order the engine sends is a day order (13 §5a, ADR-0040) |

How each cell is tested is in 26 §2, row by row under the same test id. A cell changes here and nowhere else.
Where neither certified mode exists the engine uses CANCEL_THEN_PLACE, which needs only row T-CONF-005
(REQ-PRT-004).

Replace modes in use (13 §3): IBKR uses ATOMIC_AMEND once row T-CONF-003 is certified. tastytrade
uses CANCEL_THEN_PLACE, because ADR-0012 counts a broker cancel-replace as two sells; row T-CONF-004
is recorded as evidence and switches no mode on. Counting a certified broker replace as one sell
is an open owner decision, revisited with that evidence.

**Policy, reason and evidence of a cell (ADR-0039).** The matrix above holds each cell's status.
The table below holds the rest, one line per cell: the policy of a LIMITED cell; for a
NOT_TESTED cell whose result was written, or that went back to NOT_TESTED, the reason and the
milestone that tests it (§8); the reason code of the refusal, or "—", for an UNSUPPORTED cell;
"—" for a CERTIFIED cell; and the link to the cell's evidence
note (§2). A line is added when a cell's result is written. There is none yet.

| Test | Venue | Policy, or reason and milestone | Evidence note |
|---|---|---|---|

## 5. Market-data capability matrix

| Test | Capability | IBKR data | DXLink (tastytrade) | Documentation says (unverified) |
|---|---|---|---|---|
| T-CONF-021 | Real-time option quotes with sizes | NOT_TESTED | NOT_TESTED | IBKR needs OPRA and, for SPX and VIX, Cboe index subscriptions on the account. DXLink needs a funded tastytrade account |
| T-CONF-022 | Separate bid and ask timestamps | NOT_TESTED | NOT_TESTED | DXFeed quote events carry a time per side. IBKR ticks arrive per field with a receive time only unless tick-by-tick is used |
| T-CONF-023 | Greeks and implied volatility | NOT_TESTED | NOT_TESTED | IBKR: option computation ticks. DXLink: Greeks events |
| T-CONF-024 | Concurrent subscriptions | NOT_TESTED | NOT_TESTED | IBKR: about 100 market-data lines by default, more with quote boosters. DXLink: to be measured |
| T-CONF-025 | Enough lines for the scan window of SPX, SPY and QQQ at once | NOT_TESTED | NOT_TESTED | The scan window's contract count is measured in M1b; if it exceeds the lines, the window is narrowed by config, never silently |
| T-CONF-026 | Index values for SPX and VIX | NOT_TESTED | NOT_TESTED | Both, with the index subscription |
| T-CONF-027 | Feed epoch and sequence on reconnect | NOT_TESTED | NOT_TESTED | To be found in the spike |
| T-CONF-028 | History for live contracts | NOT_TESTED | NOT_TESTED | IBKR: historical bars with pacing limits. DXLink: candle events |
| T-CONF-029 | History for expired options | NOT_TESTED | NOT_TESTED | IBKR's documentation says it serves none. DXLink: unknown |
| T-CONF-030 | Session token life (DXLink) | — | NOT_TESTED | The DXLink quote token is reported valid for 24 hours and is renewed by the adapter |

Consequence already known: because history for expired options may not be available from either
source, the recorder runs from the first live-data session (REQ-RSH-002) and research on older
option data depends on a data set the owner supplies (32 §2).

**Policy, reason and evidence of a cell (ADR-0039).** As in §4: one line per cell, added when
the cell's result is written. There is none yet.

| Test | Provider | Policy, or reason and milestone | Evidence note |
|---|---|---|---|

## 5a. Behaviour to verify in M1b

Each row is a documented venue behaviour that an engine rule depends on. None is proven. M1b runs
the named test and records the result in the §4 cell; until then the engine rule is written for
the documented behaviour and fails safe if the venue behaves otherwise.

| Venue | Documented behaviour (unverified) | Test | Engine rule that depends on it |
|---|---|---|---|
| IBKR | A combo fill is reported once per leg and again at combo level | T-CONF-006, T-CONF-007 | The ledger books leg executions only; a combo-level report never creates a lot or a second fill (REQ-SAF-005). Leg exposure of a spread is judged after the fill group is complete, not after each leg report (14 §7, T-FSM-129) |
| IBKR | No expiry or cash-settlement event is sent for index options | T-CONF-019 | What counts as settlement evidence for an expired SPX lot (T-FSM-165). M1b records what IBKR does give: the position gone after expiry, the settlement cash on the account, a statement line. Until one is certified as evidence the trade stays EXPIRY_PENDING_SETTLEMENT and T-FSM-167 applies. Nothing is settled by assumption |
| IBKR | An execution query returns the current day only | T-CONF-010 | The late-fill watch window. A watch that outlives the day cannot be ended or fed by an execution query; it ends only by the order's terminal status or the contract's expiry (T-FSM-162, T-FSM-168). Recovery on a later day rests on the journal and position reconciliation |
| IBKR | Error callbacks that carry an order id include warnings | T-CONF-001, T-CONF-003 | Which codes are terminal. An order becomes REJECTED only on a code of the certified terminal list (T-FSM-026, T-FSM-027); an amend is refused only on a code of the certified amend list (T-FSM-038). Any other code changes no order state |
| Both | A terminal code says whether trying again can help (ADR-0041) | T-CONF-001, T-CONF-002 | The second mark on each code of the certified terminal list: temporary or permanent. The venues document no such mark: it is our own classification, made from the rejections M1b records, and it is reviewed like the list itself. The adapter reports it with the rejection. A terminal code without the mark is unclassified and is treated as temporary (13 §3a). The mark never decides whether a code is terminal |
| Both | Not known: what the broker itself does with an expiring long (ADR-0041) | T-CONF-019 | M1b records two things for SPY, QQQ and SPXW: whether the broker exercises an option in the money by itself, and whether it sells an expiring position by itself before the close, and when. Such a sale is a sell the engine did not send (13 §1). Until it is known, the alert at the window says "can be exercised" |
| Both | An order that ended reports its final filled quantity (ADR-0041) | T-CONF-005, T-CONF-007 | Terminal evidence needs every execution up to that quantity in the ledger (T-FSM-256). A venue that reports none is asked for its execution history before the order counts as dead |
| IBKR | The quantity of a modify is the order's total, fills included | T-CONF-003 | An amend sends filled + desired remaining, never the remaining alone. The executable quantity of the order is counted from the venue's total (T-FSM-146, REQ-PRT-015) |
| Both | Not known: whether every report names the whole quantity of the order and never what is left, and whether an answer about an order that has ended names its quantity and its price (ADR-0056) | T-CONF-008 | The two promises of an adapter (05 §1a). A venue that names only what is left needs an adapter that adds what has filled, or leaves the quantity out |
| tastytrade | Fees arrive later, as transactions, not on the fill | T-CONF-013 | A fill carries no final fee. The receipt stays PROVISIONAL until the fee transactions arrive or the fee timeout passes (T-FSM-017); a later fee revises it (T-FSM-018) |
| tastytrade | Not known: what the broker sends when the owner replaces an order of the engine in the broker's own app (ADR-0055) | T-CONF-008 | How the engine reads the end of the old id. The engine has sent no change then, so it would take that end for the end of the order while the new order works (08 §Order, "Which end is the end of the order"). The run records whether the old id ends as replaced or as cancelled, whether the new id names the old one or carries our reference, and which of the two messages comes first. The rule is written with the tastytrade adapter (27, M5), after that run |

## 6. Data licences and entitlements (REQ-MD-024, REQ-MD-016)

A provider's data is recorded or stored only when its row is VERIFIED.

| Source | Question | Status | Evidence |
|---|---|---|---|
| IBKR market data | May the owner store quotes and bars from their own subscription for personal research and replay? | NOT_VERIFIED | — |
| IBKR market data | Which subscriptions does the account hold (OPRA, Cboe indexes)? Are they API-enabled? | NOT_VERIFIED | — |
| tastytrade DXLink | May data received over the Open API be stored and reused for personal research? | NOT_VERIFIED | — |
| DXFeed direct | Does the owner hold a subscription, and under what terms? | NOT_VERIFIED | — |
| DXFeed direct | May data received over the subscription be stored and reused for personal research? | NOT_VERIFIED | — |
| Owner's historical data sets | Vendor, licence, period, fields (registered in `research/datasets.toml`, 32 §2) | NOT_VERIFIED | — |

The owner answers these rows; the terms document and the date are stored as evidence. Until a
row is VERIFIED the recorder does not write that provider's data, and the engine says so on the
Dashboard.

**Statuses (ADR-0039).** VERIFIED means that the terms were read and allow the use. A third
status, NOT_PERMITTED, means that they were read and do not allow it; the recorder treats such a
row as NOT_VERIFIED. A row that asks for a fact and not for a permission (which subscriptions
the account holds, whether a direct subscription exists, the owner's data sets) is VERIFIED
when the fact is recorded with its document, "none held" included. A fact row that is VERIFIED
permits nothing: a provider's data is recorded or stored only when a row that asks for the
permission to store it is VERIFIED. For the owner's historical data sets, that permission is the
`licence` field of `research/datasets.toml` (32 §2).

**Writing an answer (ADR-0039).** Writing the owner's answer into a row, with its status and its
evidence, is the use this file is made for. It needs the review and the owner's merge that §2
names, and no further decision record and no new freeze. A row counts from the day its answer
is merged. The evidence is an entry in `testdata/conformance/licences.md`: a pointer to the
document, its date and a one-line paraphrase. The document itself stays with the owner; the
entry holds no account number and no copied text.

## 7. Client libraries

| Venue | Choice | Risk | Fallback |
|---|---|---|---|
| IBKR | The `ibapi` crate (community, not from IBKR) against IB Gateway | Coverage and correctness of a community crate (D-06) | A small owned TWS socket client inside `adapters::ibkr` |
| tastytrade | No SDK: `reqwest` for REST, `tokio-tungstenite` for the account stream and DXLink | Protocol details learned from documentation | — |

No broker type leaves `adapters` (06 L2).

## 8. What M1b delivers

For every row of §4, §5 and §6: a status other than NOT_TESTED or NOT_VERIFIED, with evidence, or
a written reason why it cannot be tested before a later milestone. The owner then chooses the
data provider for M2 from the providers that REQ-MD-004 allows: every cell of §5 that the engine
depends on (T-CONF-021 … 028, and T-CONF-030 for the DXLink stream) is CERTIFIED, or LIMITED
with a stated policy. T-CONF-029 is information for research planning (26 §2b) and never decides
the choice.
