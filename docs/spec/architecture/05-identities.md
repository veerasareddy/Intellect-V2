# 05 — Canonical Identities and Types

Every concept has one identity format, defined in the `core` crate (REQ-A-011) and
generated into the UI contract (REQ-API-008).

## 1. Identifiers

| Concept | Canonical form | Example | Rules |
|---|---|---|---|
| InstrumentId | Registry symbol | `SPX`, `SPY`, `QQQ`, `VIX` | Closed set (REQ-G-004): three tradeable instruments and the VIX, which is analytics-only and never appears in an order. A UI and lane grouping, not a tradable identity |
| UnderlyingId | The InstrumentId of the index or ETF | `SPX`, `SPY`, `QQQ` | Names the exact underlying |
| OptionClass | Listed option class from the option-series registry | `SPXW`, `SPY`, `QQQ` | Separates PM and AM, weekly and monthly, standard and adjusted series. A class outside the closed set is refused with `OUT_OF_SCOPE` (REQ-G-010) |
| ContractId | `CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT` | `SPXW:SPX:20261112:5900:C` | **The only identity of an option** (REQ-A-015). Strike written without trailing zeros (`5902.5`). Right is `C` or `P`. Series attributes come from the option-series registry, never from the string |
| VenueContractRef | `{venue, native_id, mapping_version}` | `{ibkr, 735184421, 1}`, `{tastytrade, ".SPXW261112C5900", 1}` | A versioned mapping to a ContractId, never an identity (REQ-A-015) |
| VenueId | `ibkr` · `tastytrade` · `sim` | `ibkr` | A broker session or the built-in simulator. Closed set (REQ-G-003); anything else is refused with `OUT_OF_SCOPE`, and a new venue needs an ADR (REQ-G-010) |
| CurrencyCode | ISO 4217 | `USD` | Carried by every `Money` amount; V2.0 accepts `USD` only and refuses any other (REQ-A-016) |
| AccountRef | `venue:environment:account_number` | `ibkr:paper:DU1234567` | Environment is part of the identity (R02): the same account text in paper and live is two accounts. Masked to last 4 digits in alerts and logs |
| ExposureKey | `venue:environment:account:ContractId` | `ibkr:paper:DU1234567:SPXW:SPX:20261112:5900:C` | Scope of the broker position, quarantine and reconciliation. Trades hold **allocations** on it (10 §3). For stock delivered by exercise or assignment (09 §5a) the last part is `STK:<UnderlyingId>`; such a key is never tradeable |
| AllocationId | `ExposureKey` + `trade_id` (+ `leg_id` for a spread leg) | `…:5900:C#T-7F3K2Q` | Scope of protection, lots and P&L for one trade |
| TradeId | UUIDv7; display `T-` + 6 base32 chars | `T-7F3K2Q` | Created only when an order is about to be sent (REQ-A-021). The six characters come from the id's random part, because a version-7 id starts with the time |
| OrderId | UUIDv7 | `01J…` | Intellect's identity of an order. **Never sent as a native broker ID** and never truncated into one (R03); the venue sees a NativeOrderIdentity (§1a) |
| NativeOrderIdentity | Per venue: native order ID, stable host ID, client reference, connection | `{ibkr, paper, DU…, order_id 30412, perm_id 1840023391, order_ref "I2K7Q3M9X1P", client_id 701}` | Allocated and journaled **before** the order's durable commit (§1a) |
| ExecKey | `(venue, environment, account, native_exec_id, correction_seq)` | `(ibkr, paper, DU1234567, 0000e0d5.6730f1a2.01, 1)` | Dedupe key (REQ-ACC-001). Native execution IDs are unique only inside one broker account, so they are never deduplicated across venue, environment or account (R02). A correction keeps the base ID, increments `correction_seq` and links `corrects` to the key it replaces. It belongs to the order and the trade of the execution that it corrects, whatever else it names (09 §3). Its text joins the five parts with colons, the account by its number: `ibkr:paper:DU1234567:0000e0d5.6730f1a2.01:1`. A native ID can hold a colon, so the text is read from both ends: three parts from the left, the sequence from the right (ADR-0050) |
| CommandId | UUIDv7 | | One per command of the UI contract (19) |
| IdempotencyKey | For what the engine produces (a signal, an action on a trade): SHA-256 of the logical operation (`trade_id`, action, params). For an owner command: 32 random bytes made by the UI once per user action, written as 64 hexadecimal characters on the wire. Both forms are 32 bytes, the one form the journal stores (10 §2) | | Same key twice → original outcome, no second effect (REQ-A-017). The UI reuses a key only to send the same action again, with the same `command_id`; a new action always has a new key, so a deliberate repeat (engaging the kill switch twice, saving a setting back to an earlier value) is a new command. Where a processed key is remembered is stated below the table |
| EventId | UUIDv7 per journal record | | Distinct from idempotency key and payload hash |
| PayloadHash | SHA-256 of canonical payload bytes | | Conflict detection only |
| DecisionId | UUIDv7 per signal evaluation | | Suppressed signals create no trade |
| ReceiptId + revision | UUIDv7 + integer from 0 | `R-…` revision 2 | Revision 0 is PROVISIONAL, 1 is FINAL or VOID, 2 and up are REVISED. A revision never edits an earlier one (REQ-ACC-005, 09 §4) |
| ConfigVersion | Monotonic integer + SHA-256 | `v42 · 9f1c…` | Stored on each trade (REQ-CFG-005) |
| ScannerId | `[a-z][a-z0-9_]{2,39}`; user-created: `sc_` + 8 base32 | `sc_7f3k2q4m`, template `spx_oss_call_2m` | **Immutable**, assigned at creation, unique for the life of the install, **never reused**, also after the scanner is archived (12 §9.1, REQ-STU-001). The display name is separate and may change |
| StrategyId (= LaneId) | Same format; user-created: `st_` + 8 base32 | `st_m2x9d1ab`, template `spx_oss_2m` | Same rules as ScannerId. `LaneId` in this spec means the StrategyId of a strategy lane |
| DefinitionVersion | Integer from 1, per ScannerId or StrategyId | `v3` | Every applied change is a new version; a version is never edited. A TradeProposal carries `(strategy_id, strategy_version, scanner_id, scanner_version, decision_id)` (REQ-STU-007), and a trade stores the strategy id and version it entered under |

**Where an identifier comes from (REQ-A-012).** Every identifier the engine creates (the UUIDv7
ids of this table, and the random part of a new ScannerId or StrategyId) is drawn from one **id
source** that the wiring injects beside the clock (04 §4): random in production, seeded in
replay, backtest and tests. No other engine code creates an identifier. A drawn id is journaled
with its record, so recovery reads it and never draws it again. An id made by the UI (a
`command_id`, the key of an owner command) is part of the input and is recorded with it.
Randomness for security (password salts, encryption nonces, pairing tokens: 21) comes from the
operating system and is never seeded.

**Where a processed key is remembered (REQ-A-017).** A command that changes state writes a
journal record that carries its key (10 §2). The answer to a resend is rebuilt from that record,
also after a restart. A command that wrote no record (a refusal, a check, a settings draft held
in memory) changed nothing durable: its answer is kept until the engine stops, and after a
restart a resend is handled as a new command, which cannot apply an effect twice.

### 1a. Native order identity and execution scope (REQ-A-028, REQ-A-029)

Added 2026-11-14 (second review R02, R03). Brokers do not accept an arbitrary UUID as their
order identity: the IBKR TWS API `placeOrder(id, contract, order)` takes an **integer** order
ID from the session's `nextValidId` sequence, with `orderRef` as an optional free-text
reference and `permId` as the host's stable ID. tastytrade is documented to assign its own order
ID and to return it only in the reply to the submit; a replace is documented to issue a new ID.
Each venue's rules are recorded as certified capabilities (31), never assumed.

| Field | Meaning | Rule |
|---|---|---|
| `order_id` | Intellect UUIDv7 | Canonical; every journal record and API object uses it |
| `native_order_id` | The ID the venue requires on submit (IBKR: int from `nextValidId`; tastytrade needs none and assigns its own on acceptance) | When the venue needs it before submit, the adapter allocates it from a journaled pool and it is written in `OrderCreated`, so a crash can never reuse it. IBKR: after every reconnect the pool restarts at `max(nextValidId, highest journaled id + 1)` |
| `native_host_ids` | The venue's stable IDs for the order, oldest first (IBKR: one `permId`; tastytrade: the order ID, plus each new ID a replace issues) | A list, never one value. Each ID is recorded when the venue reports it. Every ID of the list resolves to the order, and an execution that carries any of them belongs to it. The newest that can still work (08 §Order, "Which end is the end of the order") is the primary lookup key where the venue has a lookup by id (ADR-0061) |
| `client_ref` | Short correlation token in the venue's free-text field when it has one (IBKR `orderRef`) | `I2` + 10 base32 characters derived from `order_id`; uniqueness is checked against the journal at allocation, and a collision draws the next token. It is a correlation hint, not an identity |
| `connection` | Venue session identity (IBKR `clientId`; tastytrade: the API session) | IBKR orders are owned by the `clientId` that placed them; the adapter records it so recovery queries the right session (`reqAllOpenOrders`, `reqCompletedOrders`, `reqExecutions`) |
| `lookup` | Certified capability: `BY_HOST_ID`, `BY_CLIENT_REF`, `BY_NATIVE_ID`, `HISTORY_ONLY`, `NONE` | The UNKNOWN protocol uses the strongest certified lookup. `HISTORY_ONLY` works only under the one-submit rule below. `HISTORY_ONLY` has no lookup by id: the engine never asks such a venue for one order, by a host id or any other id, and counts no by-id "not found" from it. An UNKNOWN order there is settled only by the order sync and the execution history, under the rows of 08 §Order and rule 3 below (ADR-0061). With `NONE` an order can leave UNKNOWN only through venue status, execution evidence or the owner path in 08 §Order |

**A venue that gives no identity before it accepts (tastytrade, to be verified in M1b).** The
engine holds no key for an order whose submit reply is lost. Three rules cover it:

| # | Rule |
|---|---|
| 1 | M1b certifies whether tastytrade accepts a client reference and echoes it on every status and execution (T-CONF-008). If it does, `client_ref` is sent, `lookup` is `BY_CLIENT_REF`, and rules 2 and 3 are not needed |
| 2 | If it does not, `lookup` is `HISTORY_ONLY` and the adapter keeps **at most one submit in flight per account**: the next submit waits until the previous one has its reply or the comparison of rule 3 has run. Risk-reducing cancels are never held back by this rule. Of the submits that wait, an exit goes first, then a protective sell (ADR-0041) |
| 3 | A submit whose reply is lost makes the order UNKNOWN (08 §Order) and blocks its ExposureKey, as on any venue. Before the next submit on that account it is looked for, by comparing the venue's live orders and order history with the journal. Exactly one order that the journal does not know, created after the submit was written, with the same contract, side, quantity, type and price, is the order: its ID is recorded and the order continues from the venue's status. No such order, on a history certified to include closed and cancelled orders (T-CONF-009), is the evidence for NOT_ACCEPTED. Anything else (two unknown orders, a partial match) stays UNKNOWN and takes the owner path. The hold of rule 2 ends when the comparison has run: every venue order ID it saw is then in the journal (`VenueOrdersCompared`), so the next comparison starts from a known set. The paragraph below says when it has run |

**The account's submit hold (ADR-0041).** Rules 2 and 3 can hold back a stop, so the wait has an end and is
never silent. A created order that waits behind an earlier submit goes on when that submit has its reply.
When that submit gets none within `venue.{venue}.ack_timeout_ms` and becomes UNKNOWN, the waiting order
ends NOT_SENT with the reason `ACCOUNT_SUBMIT_HOLD`, and nothing new is created on the account until the
comparison of rule 3 has run. In that time an exit is HELD and a protective sell waits, both with that
reason and CRITICAL (08 T-FSM-045 and T-FSM-280).

**When the comparison has run (ADR-0052).** An answer is complete when the venue has sent its live
orders and its order history to their end. Each complete answer, asked for after the submit's
release, is compared with every open lost order before its ids count as known. An order of another
contract or side is no partial match. The comparison has run with the first complete answer that
shows exactly one match, or two, or a partial match. When a complete answer shows none, the venue's
list can be late. Then it has run for every other submit only when `order.unknown_min_settle_s` has
passed since the submit was released, and until then it is asked again. Only for an exit or a
protective sell that differs from every lost order in its contract or its side has it run with that
first answer, because the two can never be taken for each other. The hold never waits for
`VenueOrdersCompared` to be durable: after a restart without it the comparison runs again.

**Which question an answer belongs to (ADR-0053).** Each question to a venue has a number, and the answer
names it: the order sync, a lookup, the execution history and the positions. An answer without a number
can show an order, an execution or a position. It never proves that one is missing.

An adapter whose venue has no numbers asks one question of a kind at a time and gives the answer its number. When
an answer does not come in time, the engine asks again, and the next answer still counts for the question that
got none. So a lost answer makes later ones count for less, never for more. Each question takes one answer; an
answer that comes while no question is open has no number. A new sign-in ends every open question, and the
answer to a question of an earlier connection is never handed on.

**The answer to a question for one order speaks of the whole order (ADR-0055).** At a venue whose changes give new
ids, one order can have several there. The adapter then answers for all of them together:
- It shows the order working when one of its ids works, and names that id. It shows the order ended only when none
  works any more, and names the one that worked last. The id of a change that the venue refused is never named as the
  id of the order.
- Both quantities in the answer are those of the whole order: the filled one with what filled under earlier ids, and the
  total one with these fills included, not what is left. An adapter that knows a quantity only for one of several ids
  does not name it.
- When the venue does not let the adapter tell this, it gives no answer, and the engine asks again. That is so, for
  example, when an id ended through a change and the venue does not show the next one yet.

**Every word about an order names its terms (ADR-0056).** This holds at every venue, for an answer, a list and a report that
comes by itself:
- The quantity is always the whole one that the order has at the venue, never what is left of it. Taken for the whole
  one, what is left would make the engine send a new sell at every report.
- An answer to a question about one order names its quantity and its price also when the order has ended. Without them the
  engine cannot tell whether a change took effect, and the order can stay UNKNOWN until its contract expires.
- What the venue does not tell, the adapter does not invent: it leaves the term out.

Each adapter has a test for both promises, and the certification run looks at them (31 §5a, T-CONF-008).

Outside rule 3, attribute matching (same contract, side, quantity and limit near the same time) is
shown to the owner as a candidate, never used as evidence by the engine. Rule 3 is evidence only
because rule 2 guarantees that no second request was outstanding that could be taken for the lost one.

**Execution scope.** `ExecKey` (table above) scopes every native execution ID to its venue,
environment and account. Raw native IDs, the correction lineage (`corrects`) and the venue's
own timestamps are kept on every execution row.

### ContractId parse and format rules

Changed 2026-11-13 (review B05). The earlier `SYMBOL:YYYYMMDD:STRIKE:RIGHT` could not tell an
AM-settled SPX monthly from a PM-settled SPXW option with the same date, strike and right
(both list on the third Friday).

- `CLASS` is an OptionClass from the option-series registry; `UNDERLYING` is an UnderlyingId;
  `YYYYMMDD` is the expiry date in the exchange time zone; `STRIKE` is the decimal strike with
  no thousands separator and no trailing zeros after the decimal point (`5900`, `5902.5`,
  `21.5`); `RIGHT` is `C` or `P`.
- `parse(format(c)) == c` for every valid contract (T-A-015).
- **Option-series registry** (data files under `content/instruments/`, REQ-SEC-004), keyed
  by `(CLASS, expiry)`: settlement (`AM`, `PM`), exercise style (`EUROPEAN`, `AMERICAN`),
  last trade time, multiplier, deliverable, the underlying it settles against, and per-venue
  symbology templates. A ContractId whose `(CLASS, expiry)` has no registry entry is refused
  with `CALENDAR_UNKNOWN` (REQ-MD-017).
- **Immutability (second review R13, REQ-A-030).** A series record is append-only and versioned
  (`series_version`). Every order, execution and trade stores the series version it was
  created under, and its historical meaning never changes. An app update can add a new version
  (with a reason) but cannot edit or delete one. A deliverable adjustment after a corporate
  action is a **new class** (as OCC lists it, e.g. `SPY1`), so old orders, receipts and the
  stored bar history of the old class stay exactly as they were. A change that would alter
  settlement, multiplier or deliverable of a series with open exposure is refused with
  `SERIES_CHANGE_WITH_EXPOSURE`; a re-listing under a new native symbol is a new venue mapping,
  not a new series.
- **Venue mappings.** `VenueContractRef → ContractId` is many-to-one. A venue symbol that
  would map to two ContractIds, or a ContractId that maps to two different native IDs on one
  venue, is refused with `CONTRACT_MAPPING_CONFLICT` and alerted; the chain row is hidden
  rather than guessed. Charts, bars and VOG key on ContractId, so a strike chart cannot mix
  two series.

| Case | ContractId | Note |
|---|---|---|
| SPXW PM daily | `SPXW:SPX:20261112:5900:C` | Default SPX 0DTE series |
| SPX AM monthly, same strike and date | `SPX:SPX:20261218:5900:C` | Distinct from `SPXW:SPX:20261218:5900:C`. The registry knows the class so the two are never confused; it is outside the tradeable set of REQ-G-004 and an order on it is refused with `OUT_OF_SCOPE` |
| SPY standard | `SPY:SPY:20261112:590:C` | |
| SPY adjusted (after a corporate action) | `SPY1:SPY:20261218:590:C` | Different deliverable, different class |
| QQQ standard | `QQQ:QQQ:20261112:500:P` | |
| Fractional strike | `SPY:SPY:20261112:590.5:P` | |

Required tests (T-A-015, T-A-038 … T-A-041): round trip on random valid contracts; same
underlying, strike, right and expiry under two classes; weekly vs monthly; fractional strikes;
each venue's symbology parsed and formatted back; mapping conflicts refused; a venue, instrument
or class outside the closed sets refused with `OUT_OF_SCOPE`.

### 1b. Venue, instrument, account and currency stay separate (ADR-0023, ADR-0032)
Four concepts stay separate: a **venue** is a broker session; an **instrument** is the registry
definition (11 §1); a **contract** is a ContractId; an **account** is `venue:environment:number`.
Nothing is derived from another by string matching.
- A series record carries currency, multiplier, tick schedule, exercise and settlement style and
  the expiry cut-off (11 §1). The engine reads these, not constants.
- Broker symbols live only in versioned `VenueContractRef` mappings. A mapping change creates a
  new version; it never rewrites history. Changing the routing venue never changes a ContractId.
- `Money` always travels with its `CurrencyCode`. V2.0 accepts `USD` only; an amount in any other
  currency is refused (REQ-A-016). There is no currency conversion in the ledger.
- Each venue adapter declares its capabilities; the engine checks the declaration before routing
  and never emulates an unsupported action silently (REQ-A-031, 31).

## 2. Numbers

| Type | Representation | Wire format | Example |
|---|---|---|---|
| `Px` | i64 micro-units (1e-6) of the instrument's currency (V2.0: micro-dollars) | Decimal string | `"4.25"` |
| `Qty` | i64 contracts (signed: + long, − short) | Decimal string (REQ-A-016) | `"200"` |
| `Money` | i128 micro-units plus a `CurrencyCode` (V2.0: `USD`) | Decimal string and currency | `"-1240.00"` `USD` |
| `Pct` | i64 basis points × 100 (1e-6 of 1.0) | Decimal string | `"0.03"` for 3% |
| `Multiplier` | i64 | Integer | `100` |

Rules:
- Floating point is never used for any of these (REQ-A-016).
- Rounding to a tick is integer division on micro-dollars against the tier's tick, so an
  on-tick price is unchanged (REQ-MD-008).
- Greeks and IV are display/analysis values and may be f64; they never enter money math.
- The value of an indicator is a whole number of millionths (1e-6) in an i64, the scale of `Px` and
  `Pct`, and a decimal string on the wire. Inside the indicator library it is carried finer; the scale there
  and the rounding are in 11 §5a (ADR-0046).
- A decimal string in a UI command or a configuration value with more than six decimals is
  refused with `INVALID_SHAPE`. It is never rounded, because rounding would change a price
  without the owner seeing it. This rule covers the owner's input only. A value reported by a
  venue is a broker fact and is always stored (10 §3); how an adapter converts a venue value
  with more decimals is defined with the first adapter, in M2.

## 3. Time

| Field | Meaning |
|---|---|
| `ts_ns` | UTC wall clock, i64 nanoseconds since epoch |
| `mono_ns` | Monotonic clock, for latency and for waits inside one run (ADR-0056) |
| `venue_ts_ns` | Venue-reported time when available |
| `session_date` | Trading date in the instrument's exchange time zone |
| Market time | Elapsed time counted only while the instrument's session is open (REQ-PRT-012) |
### 3a. Three time zones, never inferred from each other (REQ-A-032)
A wall-clock time means nothing without its zone: `09:35` in `America/New_York` is `08:35` in
`America/Chicago`, and an entry rule that lands an hour late changes what is traded. Every
time-of-day value therefore names its zone, and the engine never borrows one from another place.
| Role | Zone comes from | Used for | Example |
|---|---|---|---|
| Market zone | The instrument's market calendar (`exchange_tz`, 11 §1) | Session open and close, early closes, expiry cut-offs, history windows, `close − N` offsets | SPX `America/Chicago` |
| Schedule zone | The setting's own IANA `time_zone` (default `America/New_York`) | Owner-configured trading windows, for example `lane.{lane}.trade_windows` | `09:35–15:30` in `America/New_York` |
| Owner zone | `owner.timezone` | Alert quiet hours and digests, backup time. Not the display: a screen shows ET (REQ-UI-047) | `America/New_York` |
Rules:
- A window may instead be written as offsets from the instrument's calendar, `open+5m–close−30m`.
  Offsets follow the market zone and the calendar's early closes automatically. `open+5-close-30` is read as
  the same window; the engine shows every one as `open+5m-close-30m` (ADR-0053).
- A clock-time schedule without a zone is rejected when the configuration is saved; it is never
  guessed (validation step of REQ-CFG-003). The value "ET" means exactly `America/New_York`; the starter
  templates write that zone in.
- A window in a market-local zone (for example `America/Chicago`) is a deliberate choice made by
  naming that zone. It is never the result of the instrument's own zone being applied silently.
- Daylight-saving changes and early closes are evaluated with the named zone's rules on the
  date concerned.

## 4. Closed enums

| Enum | Values |
|---|---|
| TradeOrigin | `STRATEGY` · `MANUAL` · `EXTERNAL` |
| ManagementPolicy | `SYSTEM_MANAGED` · `USER_MANAGED` · `PROTECTION_ONLY` · `UNRESOLVED` |
| Book | `LIVE` · `PAPER` · `DRY` |
| Environment | `paper` · `live` |
| Shield | `RAPID` · `DAY` |
| Side | `BUY` · `SELL` |
| OrderType | `LMT` · `MKT` |
| OrderRole | `ENTRY` · `PROTECT` · `EXIT` · `LEG` · `UNKNOWN` |
| Structure | `SINGLE` · `CREDIT_SPREAD` · `DEBIT_SPREAD` · `IRON_CONDOR` · `STRADDLE` · `STRANGLE` |
| FeedQuality | `WARMING` · `LIVE` · `STALE` · `DOWN` · `RECOVERING` |
| BarOrigin (rank) | `live` (3) · `vendor_hist` (2) · `snapshot` (1) |
| VogOutcome | `GO` · `NO_GO` · `INSUFFICIENT_DATA` · `BYPASSED` |
| InvariantTier | `HALT` · `SCOPE` · `REPORT` · `HEAL` |
| SafetyState | `NORMAL` · `DEGRADED` · `HALTED` (REQ-SAF-001, 16 §7) |
| DefinitionState | `DRAFT` · `ACTIVE` · `PAUSED` · `ARCHIVED` (REQ-STU-001) |

Default policy per origin: `STRATEGY → SYSTEM_MANAGED`, `MANUAL → USER_MANAGED`,
`EXTERNAL → UNRESOLVED`. Policy is persisted on the trade and never inferred from IDs,
names or broker order references.

## 5. Reason registry

One registry (`core::reason`) holds every reason code (REQ-A-018). Each entry has:

| Field | Example |
|---|---|
| `code` | `VOG_INSUFFICIENT_DATA` |
| `category` | `SIGNAL` · `RISK` · `PROTECTION` · `VENUE` · `CONFIG` · `MODE` · `ACCOUNTING` · `SYSTEM` |
| `text` | "This strike has only 142 of the 200 price bars that the last check before an entry needs, so it is not traded. This is the rule working. Nothing to do: the next signal is checked again" (template) |
| `evidence_schema` | `{bars: integer, required: integer, contract: ContractId, cause: text, next_step: text}` |

A CI test asserts every refusal path returns a registered code with evidence matching its
schema (T-A-018).

**How a `text` is written (ADR-0047).** It holds for every code that 19 §3 lists, for a `problem` inside
the evidence, and for the text of an alert (17):

- Plain, whole sentences for a reader who trades and does not know the inside of Intellect. No short name
  of the product (VOG, OSS, lane, rung, intent), except a word that stands on a control of the screen.
- A name from inside the engine stands in the evidence, never in the text: a field id, a type, a hash, an
  invariant, a cause code.
- It says what did not happen, then what the owner can do. When it clears by itself it says "Nothing to do".
  It has no full stop at its end.
- When the refusal is the rule working, it says so, so that nobody looks for a fault. It never advises to
  raise a limit or to loosen a filter to get a trade (REQ-SIG-018).

**A code enters the registry only with its full entry written here**, in the change that builds the
refusal path which returns it. The implementer never invents a code. For a name that stands in this
specification, the task that builds the path writes the category, the text and the evidence schema
by the rules above, and the review of that task judges them. That needs no ADR and no new freeze,
because the name and its meaning stand already (ADR-0049). The entries of M0:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `INVALID_SHAPE` | `SYSTEM` | "Intellect could not read a part of this request, so the request changed nothing. If you typed a value, correct it; if not, open the page again" | `{field: text, problem: text}` |
| `UNKNOWN_ID` | `SYSTEM` | "Intellect cannot use this {kind}: it is not there, or something newer has replaced it. The request changed nothing. Open the page again and repeat the step" | `{kind: text, id: text}`. `kind` is a plain noun ("draft"), never a type name |
| `OUT_OF_SCOPE` | `SYSTEM` | "Intellect does not work with the {kind} {value}. The list is fixed on purpose. Choose one from the list" | `{kind: text, value: text}`. `kind` is a plain noun ("instrument"), never a type name |
| `CONFIG_VALIDATION_FAILED` | `CONFIG` | "Nothing was changed: {count} value(s) cannot be used as they are. Each one is named with its reason. Correct them and save again" | `{target: text, problems: list of {field: text, problem: text}}`. `target` is the definition id, or the text `config` for a settings draft: such a draft can span sections (19 §4), so each problem names its field |
| `HALTED_RESUME_REQUIRED` | `MODE` | "Intellect has halted, because one of its own checks failed. It takes no new entry and no change until you press Resume at the top of the page. You can still close positions and cancel orders. The cause is shown there and has to be gone first. If you have just sent a change, check after the Resume whether it was stored" | `{halt_reason: text}`, an invariant name of 20 |

The entries added by ADR-0040, each built with its refusal path in the milestone that builds the
path:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `GREEKS_STALE` | `SIGNAL` | "The Greeks of this strike are too old to judge it by ({age}; the limit is {limit_ms} ms), so it is not traded. This is the rule working. Nothing to do: the next signal is checked again" | `{contract: ContractId, age: text, limit_ms: integer}`. `age` is the age in milliseconds with its unit, or "no time" when the Greeks have neither a source time nor a receive time (11 §3a) |
| `NO_SERIES_TODAY` | `SIGNAL` | "{instrument} has no {trading_class} options that expire on {session_date}, so nothing is traded on it in this session. This is the rule working. Nothing to do" | `{instrument: InstrumentId, trading_class: text, session_date: date}`, the date in the instrument calendar's zone |
| `VENUE_REJECTED` | `VENUE` | "{venue} did not accept the order (code {venue_code}). Read what the broker wrote beside this message, and ask the broker when it is not clear" | `{venue: VenueId, venue_code: text}`. `venue_code` is "none" when the venue sent no code. The venue's own text is a field of the order, not evidence (10 §3) |

The entries added by ADR-0042, each built with its refusal path in the milestone that builds the path:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `PLAN_CAPITAL_UNKNOWN` | `RISK` | "Intellect does not know how much money the wealth plan {plan} may use in {environment}, so it starts no automated trade on it. The Wealth page names the cause and what to do" | `{plan: text, environment: text, cause: text}`. `plan` is the plan's id. `cause` is exactly one of `NOT_CONNECTED`, `BOOK_NOT_OPENED`, `LADDER_MISSING`, `LADDER_CHECK_FAILED`, `WEALTH_DRIFT` (30 §3a) |
| `TRADES_NOT_FINAL` | `ACCOUNTING` | "{count} trade(s) on the wealth plan {plan} in {environment} are not finished, and its book can be opened or reset only when all are. This is the rule working. Try again when they are closed and their fees are final" | `{plan: text, environment: text, trades: list of TradeId}`. `plan` is the plan's id. `trades` holds every unfinished trade as 15 §6 defines it, DRY trades left out |
| `WEALTH_COMMAND_REFUSED` | `ACCOUNTING` | "This step does not fit the book of the wealth plan {plan} in {environment} as it stands, so nothing was posted. The Wealth page shows whether the book is open and whether there is a difference to repair" | `{plan: text, environment: text, kind: text, cause: text}`. `plan` is the plan's id and `kind` the posting kind (15 §2). `cause` is exactly one of `BOOK_NOT_OPENED`, `ALREADY_OPENED`, `NO_DRIFT` (15 §6) |

The entry added by ADR-0047, built with the import of a config bundle:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `BUNDLE_NOT_READABLE` | `CONFIG` | "This file is not a complete settings export of Intellect, or it was damaged. Nothing was changed. Choose another file, or export the settings again" | `{problem: text}` |

The entries added by ADR-0044, each built with its refusal path in the milestone that builds the path:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `STOP_NEEDS_CONFIRMATION` | `MODE` | "When Intellect closes, it no longer watches your positions, and only what rests at the broker stays. Check the list of what is open, then confirm, or let Intellect run on" | The list and its token, with the fields of 19 §4 (Stop, restart and kill switch) |
| `CONFIRMATION_REQUIRED` | `MODE` | "{action} lets new entries start again ({environment}, {auto_orders}, {active_strategies} active strategies). Confirm it, or leave it as it is" | `{action: text, environment: text, auto_orders: text, active_strategies: integer}`. `action` is "Releasing the kill switch" or "Turning live Dry Run off", and `auto_orders` the text of the Auto chip (16 §6) as it will be |
| `PLATFORM_STOPPING` | `MODE` | "Intellect is stopping, so this is not possible now. If its window asks whether to quit or to keep running, answer there; otherwise there is nothing to do" | `{began_ts_ns: integer}` |
| `DISK_SPACE_LOW` | `SYSTEM` | "{answer}. While {limit_mb} MB or less are free on the disk that holds Intellect's data, or this is not known, no new entry is taken, so that every order can still be recorded; exits go on. Free some disk space, or look at the disk; Doctor in Diagnostics measures it again" | `{free_mb: integer or none, limit_mb: integer, folder: text or none, answer: text}`. `answer` is what the row of Doctor found (25 §9), in words that name the folder: that only so many MB are free on its disk, that the free space cannot be measured, with what the system answered or that it does not answer, or that it has not been measured since Intellect started. `folder` is the data folder of Intellect, missing only while nothing has named it yet. `free_mb` is missing when the system did not answer with a number (25 §9, ADR-0058) |
| `VENUE_NOT_READY` | `VENUE` | "{venue} is not ready: {state}. No new order goes there, and none is sent anywhere else. Nothing to do while it connects; otherwise connect it in Config, Brokers & Routing" | `{venue: text, state: text}`. `venue` is the broker's name, or "The paper account" when a paper setting needs one (16 §4a). `state` says in plain words where the connection stands, "not linked" and "not enabled" among them |

The entries added by ADR-0045, each built with its refusal path in the milestone that builds the path.
No text and no evidence of them ever holds a password, a code or a secret:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `NOT_LOGGED_IN` | `SYSTEM` | "The app is locked. Sign in to go on" | `{operation: text}` |
| `REAUTH_REQUIRED` | `SYSTEM` | "This step asks for your password again, and for the code of your authenticator app if you use one. Enter them to go on" | `{operation: text}` |
| `SIGN_IN_REFUSED` | `SYSTEM` | "That entry is not right. Check it and try again. If the password or the authenticator is lost, use your recovery code" | `{wrong_in_a_row: integer}` |
| `SIGN_IN_WAIT` | `SYSTEM` | "Too many wrong entries. Try again in {seconds_left} seconds" | `{seconds_left: integer}` |
| `OWNER_EXISTS` | `SYSTEM` | "Intellect already has an owner on this computer. Sign in, or use the recovery code" | `{operation: text}` |
| `PASSWORD_NOT_ACCEPTED` | `SYSTEM` | "The new password was not accepted: {problem}. Enter it again" | `{problem: text}`, exactly one of "it has fewer than 12 characters", "it has more than 128 characters", "the two entries differ" |
| `SECRET_STORE_UNAVAILABLE` | `SYSTEM` | "Intellect cannot use the password store of this computer: {problem}. {next_step}, then try again" | `{problem: text, next_step: text}`, exactly one of these pairs: "it is locked", "Unlock it"; "there is none", "Install or switch on the password store of your system"; "it refused", "Allow Intellect to use it"; for a write that ended without an answer (21 §5) "it did not answer, so nobody knows yet whether the change was stored", "Keep the old and the new sign-in at hand"; for a read without an answer, for `owner.create` and for a change that waits for an earlier one "it does not answer", "Answer the question of your computer if there is one, or wait a moment" |
| `OWNER_SECRET_MISSING` | `SYSTEM` | "The sign-in of this install is no longer stored on this computer, so neither the password nor the recovery code can work. If you have open positions, first cancel their resting orders and close them in your broker's own app. Then end Intellect, move its data folder away, keep it, and start again with a new one" | `{data_folder: text}` |
| `NOT_SIMULATOR_MODE` | `MODE` | "No sample day or recorded session is open. Choose one first" | `{action: text}` |
| `SESSION_LOADED` | `MODE` | "This cannot be changed while a session is played. Leave the session first, or quit the app and open it again" | `{operation: text, session: text}` |
| `REPLAY_NOT_FLAT` | `MODE` | "A session can be played only while every linked broker is connected and has nothing open, because the app watches no broker during it. This is the rule working. Try again when that is so" | `{blocking: list of text}`, one line for each account with what keeps it from being flat (18 §Activation) |
| `ENGINE_STOPPED` | `SYSTEM` | "The engine has stopped. Stops are not running. Check your positions at your broker now. It is not known whether your request was carried out. Quit the app, open it again and check" | `{operation: text}` |
| `CONFIG_NOT_READABLE` | `CONFIG` | "The stored settings could not be read, and nothing was changed. Quit the app and open it again. If this comes back, keep the data folder as it is and save a support bundle" | `{version: integer, problem: text}`. `version` is 0 when no version could be found |
| `NO_EQUITY` | `RISK` | "No {environment} account of a broker is linked and no session is played, so there is no capital to judge this trade by. Connect one, or play a session with a capital that you type" | `{instrument: InstrumentId, environment: text}` |

The entries added by ADR-0046, each built with its refusal path in the milestone that builds the path:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `SESSION_CLOSED` | `SYSTEM` | "{instrument} has no open session now. The next one opens at {next_open}. {next_step}" | `{instrument: InstrumentId, session_date: date, next_open: text, next_step: text}`. `session_date` is the session that has ended. `next_open` is date, time and zone name, or "a time that is not known yet" when the calendar has no valid record. `next_step` is exactly one of: "Nothing to do: a signal ends with its session" (a Decision, 12 §5, and an automated entry refused before dispatch, 08 T-FSM-233), "Place the order again when it opens, if you still want it" (a manual entry refused there), "Ask for the exit again when it opens" (an exit of the owner's own, 13 §5c), "Nothing to do: the protective sell is placed when it opens." (08 T-FSM-267) |
| `NO_SESSION_TO_REPLAY` | `CONFIG` | "No stored session holds everything this draft reads, so it could not be tried out. Missing: {missing}. Preview it again when such a session is stored; until then it cannot be applied" | `{missing: list of InstrumentId}`: every instrument the draft reads that no stored session holds; when each is held somewhere but never all in one session, all of them |
| `RISK_COMMITTED_OVER_CAPITAL` | `RISK` | "The open trades on {account} can lose more than its risk capital allows now ({committed} of {capital}), so no new trade is taken on any account. Stops and exits go on. Nothing to do: entries start again when enough of these trades have closed" | `{account: text, committed: money, capital: money}` |

The entries whose names were reserved, each written by the task that built its refusal path:

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `CALENDAR_UNKNOWN` | `SYSTEM` | "Intellect has no trading hours of {instrument} for this date, so nothing is traded on it. Its calendar goes from {from} to {to}. If the date is not between them, install the newest version of Intellect. Otherwise there is nothing to do" | `{instrument: InstrumentId, from: date, to: date}`, the first and the last date of the instrument's calendar |
| `SERIES_CHANGE_WITH_EXPOSURE` | `SYSTEM` | "A change of the {class} options that expire on {expiry} was refused, because you have an open position in them and it would settle, count or deliver in another way. The position keeps the terms it was opened with. This is the rule working. Nothing to do: the change can be used when the position is closed" | `{class: OptionClass, expiry: date, held: integer, newest: integer}`. `held` is the `series_version` of the position, `newest` that of the refused record (§1) |
| `INTENT_EXPIRED` | `RISK` | "This order was not sent, because its approval had already ended ({late_ms} ms before). An approval is good for a short time only, so that no order goes out on old prices. This is the rule working. Nothing to do" | `{late_ms: integer}`, the time between the end of the approval and the moment of sending |
| `INTENT_VOID` | `RISK` | "This order was not sent, because its price had moved after the approval. No part of it can fill. This is the rule working. Nothing to do" | `{cause: text}`. `cause` is always `PRICE_MOVED` (more than one tick after sizing, 30 §3). An order that nothing asks for any more ends with `CANCELLED_BEFORE_SEND` (ADR-0053) |
| `INTENT_TERMS_CHANGED` | `RISK` | "This asks for other terms than were approved, so nothing was sent, and an order that works stays as it is. The number of contracts and the limit of an approved order can only go down. This is the rule working. Nothing to do" | `{allowed_qty: integer, asked_qty: integer, allowed_limit: price or none, asked_limit: price or none}`. What is allowed is the most that is allowed now: of an order that works, its terms in force. A limit is missing when the order asks for the market price |
| `CHANGE_UNANSWERED` | `VENUE` | "{venue} has not said whether it took the change of this order, and the order still works as it was before. The change can still take effect, so Intellect counts the larger of both quantities until it knows. Nothing to do" | `{venue: VenueId}` |
| `ACCOUNT_SUBMIT_HOLD` | `VENUE` | "This order was not sent, and no part of it can fill. {venue} has not said what became of an earlier order on this account, and that one can still fill. Until Intellect has looked for it at the broker, no other order goes there, because the two could be taken for each other. Cancels still go out. This is the rule working. Nothing to do" | `{venue: VenueId}` |
| `RULE_UNSUPPORTED` | `CONFIG` | "This version of Intellect does not have one of the conditions, so nothing was changed. Take that condition out, or choose another one from the list, and check again" | `{path: text, rule_type: text}`. `path` is the place in the definition, such as `condition.members[1]` |
| `RULE_PARAMETER_INVALID` | `CONFIG` | "A value in one of the conditions cannot be used, so nothing was changed. The value and what is allowed in its place stand beside this. Correct it and check again" | `{path: text, allowed: text, got: text}`. `path` ends with the name of the parameter. `got` is "nothing" for one that is missing, and its name for one that the condition does not have |
| `TRADE_WINDOW_CLOSED` | `SIGNAL` | "No entry is made now, because {cause}. This is the rule working. Nothing to do" | `{cause: text}`. `cause` has one of two forms: "{time} is outside the trade windows of this strategy: {windows}", with the zone after each time of day (a Decision, 12 §5), and "positions in this contract are closed now, before it expires" (an entry that the open liquidation window would sell at once, 13 §5d) |
| `SIGNAL_COOLING` | `SIGNAL` | "This signal was not traded, because this strategy has traded the same signal, or was about to, less than {cooldown_minutes} minutes before. This is the rule working. Nothing to do: after that time the next signal counts again" | `{strategy: StrategyId, scanner: ScannerId, instrument: InstrumentId, direction: text, last_trade: time, cooldown_minutes: integer}`. `last_trade` is the close of the bar whose signal gave that trade or that proposal |
| `STRATEGY_RULE_FAILED` | `SIGNAL` | "This signal was not traded, because the check "Only if" of this strategy did not pass. What each of its {count} condition(s) gave is listed beside this. This is the rule working. Nothing to do" | `{strategy: StrategyId, conditions: list of {path: text, rule_type: text, result: text}}`. `path` is the place in the definition of the strategy, such as `only_if.call.condition.members[1]`. `result` is `PASS`, `FAIL`, `NOT_EVALUATED`, or `SKIP` with its reason, such as `SKIP STALE` |
| `NO_STRIKE_IN_TOLERANCE` | `SIGNAL` | "No {direction} option of {instrument} has a delta near enough to the one that this strategy asks for, so nothing is traded. This is the rule working. Nothing to do: the next signal is checked again" | `{instrument: InstrumentId, direction: text, target_delta: reading, tolerance: reading, nearest: ContractId or none, delta: reading or none}`. `delta` is that of the nearest strike. Both are none when no strike of that side has a delta |
| `QUOTE_NOT_QUALIFIED` | `SIGNAL` | "The quote of this contract cannot be used for an order now, because {cause}, so no order is sent on it. This is the rule working. Nothing to do: the next check looks at the quote again" | `{contract: ContractId, state: text, cause: text}`. `state` is the reason of 08 §Quote qualification, or `PRICE_BELOW_STEP` when the price for the order lies below the smallest price step of the contract. `cause` says the same in plain words, such as "its bid is too old" |
| `FEED_STALE` | `SIGNAL` | "The market data of {instrument} is not live: it is {feed}. So no new trade is made on it. Stops and exits go on. This is the rule working. Nothing to do: entries go on when the data is live again. If it lasts, look at the connection in Config, Brokers & Routing" | `{instrument: InstrumentId, feed: text}`. `feed` is the state of 08 §Feed quality |
| `HISTORY_NOT_READY` | `SIGNAL` | "The price history of the options of {instrument} is not complete enough for a new trade. Stops and exits go on. This is the rule working. Nothing to do" | `{instrument: InstrumentId, ready_pct: percent or none, gate_pct: percent}`. `ready_pct` is the readiness of REQ-MD-022, and none while no option of the instrument is known. `gate_pct` is `md.history.entry_gate_coverage_pct` |
| `VOG_INSUFFICIENT_DATA` | `SIGNAL` | "This strike has {cause}, so it is not traded. {next_step}" | `{bars: integer, required: integer, contract: ContractId, cause: text, next_step: text}`. `bars` are the stored ones of 2 minutes, and `required` is `vog.min_bars` of the strategy. `cause` has one of seven forms. Five are missing market data, and `next_step` is then "This is the rule working. Nothing to do: the next signal is checked again": "only {bars} of the {required} price bars that the last check before an entry needs"; "no price bar of today yet"; "no price bar that is at most {n} min old"; "only {n} of the {m} price bars of this session that the last check before an entry needs"; "no usable value for a condition of the last check before an entry". A condition that this build cannot use, because it has no such type or does not allow its values: "no result from the last check before an entry, because this version of Intellect cannot use one of its conditions", with "Open the strategy in Studio, and correct that condition or choose another one". A `gate_error`: "no result from the last check before an entry, because Intellect could not work out one of its conditions", with "This is a fault of Intellect, not of your strategy. The next signal is checked again" |
| `VOG_NO_GO` | `SIGNAL` | "This strike is not traded, because {cause}. This is the rule working. Nothing to do: the next signal is checked again" | `{strategy: StrategyId, contract: ContractId, cause: text, conditions: list of {path: text, rule_type: text, result: text}}`. `cause` has one of two forms: "it did not pass the last check before an entry"; and, with an empty list, for a signal inside `vog.no_go_cooldown_s`: "it did not pass the last check before an entry, and {n} seconds have not gone by since". `path` is the place in the definition of the strategy, such as `confirm.condition.members[1]`, and `result` is as for `STRATEGY_RULE_FAILED`. What each condition looked at and compared stands in the gate of the Decision |
| `DUPLICATE_SIGNAL` | `SIGNAL` | "This signal was not judged, because this strategy has had the same signal before, and one signal makes one trade at most. This is the rule working. Nothing to do: the first one has a record of its own" | `{strategy: StrategyId, scanner: ScannerId, instrument: InstrumentId, direction: text, contract: ContractId or none, bar_close: time}`. `contract` is none when the signal names no strike |
| `ADJUSTED_TO_TICK` | `CONFIG` | "This price was put onto a price step that the contract can be ordered at. The price of an entry goes down to the step, and that of a target goes up. The price before and the price after stand beside this. This is the rule working. Nothing to do" | `{field: text, configured: price, applied: price}`. An adjustment of the ConfigReceipt has the same three values beside its code (REQ-CFG-010) |
| `QTY_ROUNDED_DOWN` | `CONFIG` | "What this trade may lose is enough for {configured} contracts, and only whole contracts can be ordered. So its size was rounded down to {applied}. This is the rule working. Nothing to do" | `{field: text, configured: text, applied: integer}`. `configured` is the risk budget divided by the loss of one contract, with six decimals and not rounded up |
| `ORDER_UNKNOWN` | `VENUE` | "No new entry goes out on this contract. It is not certain what became of an earlier order on it at {venue}, and that one can still fill. This is the rule working. Intellect goes on by itself once it is certain. If that takes more than a few minutes, look for that order in the app of your broker and tell Intellect what you found. New entries on this contract can still wait until it expires. If that order was a sell, look there too whether the position has a stop" | `{venue: VenueId, contract: ContractId}` |
| `CHANGE_REFUSED` | `VENUE` | "{venue} did not take the change of this order (code {venue_code}). The order still works as it was before the change. Read what the broker wrote beside this message. If you want other terms, cancel the order and place a new one" | `{venue: VenueId, venue_code: text}`. `venue_code` is as in `VENUE_REJECTED` |
| `CANCELLED_BEFORE_SEND` | `RISK` | "This order was cancelled before it was sent. Nothing went to the broker, and no part of it can fill. This is the rule working. Nothing to do" | `{cause: text}`. `cause` is the name of who or what wanted it dead ("A wanted cancel", 08 §Order), as in `OWNER` or `KILL_SWITCH` |
| `PROTECTION_STATE_UNKNOWN` | `PROTECTION` | "Intellect does not know enough about the target sell of {contract} to place one now, so nothing was placed. It goes on as soon as it knows. Nothing to do at first. If it takes long, look at the position and its orders in the app of your broker" | `{contract: ContractId, missing: text}`. `missing` is exactly one of `no_target`, `no_contract_mapping`, `venue_not_syncing`, `order_unknown`, `late_fill_watch` (13 §3) |
| `SELL_WOULD_EXCEED_LONG` | `PROTECTION` | "A sell of {asked_qty} on {contract} was not sent, because together with the sells that can still fill it could sell more than you hold. There is room for {room_qty} now. This is the rule working. What Intellect sells by itself is tried again when there is room; after a refusal that can take a short pause. If one of the other sells is your own at the broker, cancel it there to make room" | `{contract: ContractId, asked_qty: integer, room_qty: integer, sells: list of {order: text, qty: integer}}`. `sells` holds every sell that takes room and can still fill (13 §1), with what it can still fill. `order` is its OrderId, or the broker's own id when Intellect did not send it |
| `SELL_OVERLAP` | `PROTECTION` | "Nothing new goes out on {contract}. The sells that can still fill there are for more than you hold, or an order there has the mark of Intellect and Intellect has no record of it. Intellect cancels those of its own sells that are too many, and goes on when they are gone. Look at the orders on this contract in the app of your broker. If one of them is your own and you do not want it, cancel it there" | `{contract: ContractId, long_qty: integer, sells: list of {order: text, qty: integer}}`. `long_qty` is what is held by the executions, less the sales that are of no trade yet (13 §1). `sells` is as for `SELL_WOULD_EXCEED_LONG` |
| `EXPOSURE_RECONCILING` | `ACCOUNTING` | "What your broker shows on {contract} and what Intellect has written do not agree: {cause}. Until they do, nothing new is bought there, and no more is sold than both leave. Other contracts are not touched. This ends by itself when the two agree again. If it stays, compare the contract with the app of your broker" | `{contract: ContractId, cause: text}`. `cause` says in plain words what differs, with both numbers and "—" for one that the broker has not given, or that an execution has a price that cannot be booked (09 §3) |
| `BUYBACK_SHORT_NOT_CONFIRMED` | `PROTECTION` | "Nothing was bought on {contract}. Intellect counts {short_qty} sold too many there, and your broker has not confirmed that. A buy could open a new position. Intellect asks the broker by itself. Order it again when the broker shows the short, or close it in the app of your broker" | `{contract: ContractId, short_qty: integer, broker_qty: integer or none}`. `broker_qty` is below zero for a short, and missing while the broker has not said it since the last execution (14 §7) |
| `BUYBACK_COMPETING_ORDER` | `PROTECTION` | "Nothing was bought on {contract}, because the buy {order} can still fill there. Two buys together could buy more than what was sold too many. Cancel that one first, and order again when it is gone" | `{contract: ContractId, order: text}`. `order` is its OrderId, or the broker's own id when Intellect did not send it |
| `TARGET_PROVENANCE_BROKEN` | `PROTECTION` | "This trade does not say at which profit it is sold, so Intellect has placed no target sell of {contract}. It takes none from the settings of today. You can sell the position on the Positions page" | `{contract: ContractId}` |
| `KILL_SWITCH` | `MODE` | "The kill switch is on, so no new entry is taken. Positions stay open, and their stops and exits go on. Release it at the top of the page when new entries may start again" | `{platform_mode: text}`, as in 08 §Platform mode |
| `PLATFORM_NOT_READY` | `MODE` | "Intellect is still getting ready, so this is not possible yet. Nothing to do: it goes on by itself as soon as its start has finished" | `{platform_mode: text}`, as in 08 §Platform mode |
| `DEFINITION_ARCHIVED` | `CONFIG` | "Nothing was changed, because this step needs something that is archived. What it is stands beside this. An archived scanner or strategy never runs, and it can still be read. If you want to use it again, restore it: it comes back as a draft. If it is a scanner that your strategy names, you can also take it out of the list of that strategy" | `{archived: list of {id: text, name: text}}` |
| `DEFINITION_REFERENCED` | `CONFIG` | "This scanner was not archived, because {count} of your strategies listen(s) to it. They are named beside this. Take the scanner out of each of them and apply the change, or archive them first. Then archive the scanner" | `{scanner: ScannerId, strategies: list of {id: StrategyId, name: text, state: text, version: integer}}`. `strategies` are those in the state ACTIVE or PAUSED whose applied version, `version`, names the scanner |
| `NO_DRAFT` | `CONFIG` | "Nothing was discarded, because no draft waits here. What you applied last is unchanged. Nothing to do" | `{id: text}` |
| `NEVER_APPLIED` | `CONFIG` | "This draft was not discarded, because it has never been applied, so there is nothing that would take its place. If you do not need it, archive it" | `{id: text}` |
| `STRATEGY_NOT_ACTIVE` | `SIGNAL` | "This signal is not traded, because the strategy was paused, archived or edited after the signal came. This is the rule working. Nothing to do" | `{strategy: StrategyId, strategy_version: integer, scanner: ScannerId, scanner_version: integer}`. The versions are those that made the signal |
| `SCANNER_NOT_ACTIVE` | `SIGNAL` | "This signal is not traded, because the scanner that gave it was paused, archived or edited after the signal came. This is the rule working. Nothing to do" | `{strategy: StrategyId, strategy_version: integer, scanner: ScannerId, scanner_version: integer}`, as in `STRATEGY_NOT_ACTIVE` |
| `SLOT_CAPACITY_EXCEEDED` | `CONFIG` | "Your data provider cannot deliver all the prices that would be needed. It delivers up to {capacity} at the same time, {in_use} are in use, and this would add {added}. Pause or archive a scanner or a strategy that you do not need, and try again" | `{capacity: integer, in_use: integer, added: integer}`. Each counts market-data subscriptions |
| `PREVIEW_REQUIRED` | `CONFIG` | "This draft was not applied, because it was never previewed, or it has changed since its last preview. Preview it, and look at what it would have done. Then apply it" | `{id: text}` |
| `LADDER_SKIPPED` | `PROTECTION` | "The stop of {contract} sells at the market price at once and sets no limit, because {cause}. This is the rule working. Nothing to do" | `{contract: ContractId, missing: text, cause: text}`. `missing` and `cause` are exactly one of these pairs: `NO_FRESH_BID`, "it has no bid that is new enough"; `NO_VALID_RUNG_PRICE`, "a limit below its bid would not be above zero" (13 §5) |
| `MARKET_SELL_REFUSED_LIVE_SELL` | `PROTECTION` | "The exit of {contract} waits. It is not certain what became of an earlier sell of it, {order_id}, and that one can still fill. A second sell beside it could sell more than you hold. This is the rule working. The exit goes on by itself once that is certain. If it takes more than a few minutes, look for that sell in the app of your broker and tell Intellect what you found" | `{contract: ContractId, order_id: OrderId, state: text}`. `state` is `UNKNOWN`, or `LATE_FILL_WATCH` for an order that was resolved or has ended and can still fill (08 §Order). It names each order of the exit, a limit as well as one at the market (13 §5, "Clear first") |
| `NO_DURABLE_RECORD` | `PROTECTION` | "The exit of {contract} waits, because Intellect cannot store what it is about to do, and it sends nothing that it has not stored. It goes on by itself once it can. Look whether the disk of this computer is full. If the position has to be closed now, close it in the app of your broker" | `{contract: ContractId}` |
| `ORDER_OF_RUNNING_EXIT` | `PROTECTION` | "The price of this order was not changed. Intellect is selling {contract} with it now, and sets that price itself, step by step. To sell at a price of your own, order a limit exit on the Positions page. To stop this exit, cancel the order: then you manage the position" | `{contract: ContractId}` |
| `SHIELD_HARD_STOP_LEVEL_INVALID` | `PROTECTION` | "The stored loss at which this trade is sold is not a share between 0 and 1, so Intellect cannot use it. The stop of this trade goes by another one: the last usable value that was stored before it, or the one that Intellect ships. Both values stand beside this. Look at that setting on the Config page before the next trade" | `{field: text, configured: percent, applied: percent}`. An adjustment of the record of the shield has the same three values beside its code. `field` says which of the two was taken (13 §4) |
| `PROFIT_LOCKED` | `PROTECTION` | "The sell price of this trade was not lowered, although its loss is now as large as the one at which that is done. The trade had no loss at its time stop, and from then on this rule does not lower the price. The price that it asked for and the price that stays stand beside this. This is the rule working. Nothing to do" | `{field: text, configured: price, applied: price}`. An adjustment of the record of the shield has the same three values beside its code, once per trade (13 §4) |
| `SIZE_BELOW_ONE_CONTRACT` | `RISK` | "No trade was made, because one contract can lose {loss_per_unit}, and one trade may lose {budget} at most. This is the rule working. Nothing to do" | `{budget: money, loss_per_unit: money, qty_risk: integer, qty_plan: text, decided_by: text, smallest_capital: money or none}`. `qty_plan` is "not judged" when the size by risk alone is below one. `smallest_capital` is the smallest risk capital that would have given one contract, and stands only in a played session, a backtest and a preview (30 §3) |
| `RISK_BUDGET_EXCEEDED` | `RISK` | "This entry can lose more than there is room for {scope}, or one of the two amounts is not known. What is known of both stands beside this. This is the rule working. If the order is your own, ask for fewer contracts. Otherwise there is nothing to do" | `{scope: text, needed: money or none, room: money or none}`. `scope` is "in one trade", or "on this account beside what is open and ordered" |
| `POSITION_COST_EXCEEDED` | `RISK` | "This entry costs more than one trade may cost, or it has no limit that says what it costs at most, or one of the two amounts is not known. What is known of both amounts stands beside this. This is the rule working. If the order is your own, ask for fewer contracts or give it a limit. Otherwise there is nothing to do" | `{cost: money or none, allowed: money or none}` |
| `INSUFFICIENT_BUYING_POWER` | `RISK` | "The buying power that the broker reported, less what was lost since, does not cover this entry together with the orders that can still fill and what was bought since that report, or one of the two amounts is not known. In Dry Run all that the simulator holds counts too. What is known of both stands beside this. This is the rule working. If the order is your own, ask for fewer contracts. Otherwise there is nothing to do" | `{needed: money or none, buying_power: money or none}` |
| `BROKER_SUMMARY_STALE` | `RISK` | "{account} has not reported its money {since}, so no new trade is made on it. Stops and exits go on. This is the rule working. Nothing to do: entries go on with the next report. If it lasts, look at the connection in Config, Brokers & Routing" | `{account: AccountRef, since: text, age_s: integer, limit_s: integer or none}`. `since` is "for more than {limit_s} seconds" or "since one of its trades was corrected". A simulated account has no limit |
| `RISK_DAILY_LOSS` | `RISK` | "The loss counted today {scope} is at or above the limit of {limit}, or it cannot be worked out, so no new trade is taken now. What is known of it stands beside this. Open trades count with what they have lost so far. Stops and exits go on. This is the rule working. Nothing to do" | `{scope: text, counted: money or none, limit: money}`. `scope` is "over all your accounts" or "on this account", and each of them with "in Dry Run" behind it for that book |
| `RISK_MAX_POSITIONS` | `RISK` | "As many trades in single options as you allow are open or wait for their entry to fill: {open}, and {limit} is the most. No new one is taken until one of them has ended. Stops and exits go on. This is the rule working. Nothing to do" | `{open: integer, limit: integer}` |
| `STRATEGY_TRADES_FULL` | `RISK` | "As many trades of this strategy as you allow at once are open or wait for their entry to fill: {open}, and {limit} is the most. It opens no new one until one of them has ended. Stops and exits go on. This is the rule working. Nothing to do" | `{strategy: StrategyId, open: integer, limit: integer}` |
| `RISK_MAX_QTY` | `RISK` | "This entry is for {asked} of {contract}, and you hold or have ordered {held} of it already. Together that is more than the {limit} that you allow for one contract. This is the rule working. If the order is your own, ask for fewer contracts. Otherwise there is nothing to do" | `{contract: ContractId, held: integer, asked: integer, limit: integer}` |
| `RISK_ORDER_RATE` | `RISK` | "Within the last second {orders} orders have been made already, and {limit} is the most that you allow, so this entry is not taken. Stops and exits do not wait for this. This is the rule working. If the order is your own, try again in a moment. Otherwise there is nothing to do" | `{orders: integer, limit: integer}` |
| `RISK_FAT_FINGER` | `RISK` | "The limit of this entry in {contract} is further from the middle between the bid and the ask than you allow, or it has no limit, or the market shows no bid and ask. What is known of the prices stands beside this. This is the rule working. If the order is your own, look at its limit. Otherwise there is nothing to do" | `{contract: ContractId, limit_price: price or none, reference: price or none, allowed_pct: percent}` |
| `PREFLIGHT_TOKEN_INVALID` | `RISK` | "This order was not sent, because {cause}. The checks that you saw do not hold for it. This is the rule working. Check the order again, look at the new result and confirm it" | `{field: text, cause: text}`. `field` is what the token does not match: `token`, `expires_ts_ns`, a field of the ticket, `quote`, `config` or `mode` |
| `HALT_CONDITION_UNHEALTHY` | `MODE` | "Intellect stays halted, because what halted it is still wrong. The cause stands beside this. Put it right and press Resume again. If it stays, quit Intellect and open it again. Until then watch your open positions in the app of your broker" | `{conditions: list of text}`, the invariant name of 20 of each cause that is still wrong |
| `JOURNAL_BUSY` | `SYSTEM` | "This was not saved, because too much waits to be written at this moment. Nothing was changed. Try it again in a moment" | `{operation: text}` |
| `SESSION_NOT_LOADED` | `MODE` | "The session was not loaded, because {problem}. The attempt changed none of your trades, and Intellect is in its normal start. Load the session again. If the same reason comes back, it has to be put right first" | `{session: text, problem: text}` |
| `INSTANCE_LOCK_LOST` | `SYSTEM` | "The lock file in {folder} was deleted or replaced, so a second Intellect could be running on the same data. No new entry is taken until Intellect is started again; stops and exits go on. Look whether another Intellect window is open on this data and close it, then quit Intellect and open it again when it suits" | `{folder: text}`, the data folder of Intellect |

Every other code named in this specification is a reserved name: it keeps the meaning of the
section that uses it and gets its entry here in the milestone that builds its refusal path. A
code has one name in every spec file. The list below is not complete: it holds the reserved
names used by more than one section, and 19 §3 lists the ones a UI operation can show.

`TRADE_WINDOW_CLOSED`, `SIGNAL_COOLING`, `STRATEGY_RULE_FAILED`,
`NO_STRIKE_IN_TOLERANCE`, `VOG_NO_GO`, `VOG_INSUFFICIENT_DATA`, `SIZE_BELOW_ONE_CONTRACT`,
`RISK_BUDGET_EXCEEDED`, `POSITION_COST_EXCEEDED`, `INSUFFICIENT_BUYING_POWER`, `INTENT_TERMS_CHANGED`,
`INTENT_VOID`, `INTENT_EXPIRED`,
`RISK_DAILY_LOSS`, `RISK_MAX_POSITIONS`, `RISK_ORDER_RATE`, `RISK_FAT_FINGER`,
`ENTRIES_DISABLED`, `VENUE_ADAPTER_UNAVAILABLE`, `EXPOSURE_RECONCILING`,
`ORDER_UNKNOWN`, `PROTECTION_STATE_UNKNOWN`, `TARGET_PROVENANCE_BROKEN`, `COMBO_UNSUPPORTED`,
`INVALID_SPREAD_CLOSE_PRICE`, `FEED_STALE`, `PREFLIGHT_TOKEN_INVALID`,
`DUPLICATE_COMMAND`, `CRASH_BEFORE_SEND`,
`STRATEGY_NOT_LIVE_APPROVED`, `RISK_MAX_QTY`, `QUOTE_NOT_QUALIFIED`,
`HISTORY_NOT_READY`, `SELL_OVERLAP`, `LEG_EXPOSURE`, `BROKER_SUMMARY_STALE`,
`MANUAL_ROUTE_UNCONFIRMED`, `WEALTH_EXCLUDED_BOOK`,
`LIVE_EVIDENCE_INSUFFICIENT`,
`MARKET_SELL_REFUSED_LIVE_SELL`, `NO_DURABLE_RECORD`, `ACCOUNT_SUBMIT_HOLD`,
`ORDER_OF_RUNNING_EXIT`, `CHANGE_REFUSED`, `CANCELLED_BEFORE_SEND`,
`SETTING_TAKES_EFFECT`, `SESSION_NOT_LOADED`, `PROPOSAL_TOO_OLD`, `DRAFT_WAITS`,
`ALERT_CHANGED`, `UNATTENDED_REQUIREMENTS_UNMET`.
The reasons of an adjustment (REQ-CFG-010): `ADJUSTED_TO_TICK`, a price was put onto a price step that the contract or
the venue takes; `QTY_ROUNDED_DOWN`, a quantity was rounded down to whole contracts.
Studio codes (the STU requirements of 01): `STRATEGY_NOT_ACTIVE`, `SCANNER_NOT_ACTIVE`,
`DEFINITION_ARCHIVED`, `DEFINITION_REFERENCED`, `SLOT_CAPACITY_EXCEEDED`, `RULE_UNSUPPORTED`,
`RULE_PARAMETER_INVALID`, `PREVIEW_REQUIRED`.
