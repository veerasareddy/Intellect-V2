# 05 — Canonical Identities and Types

Every concept has one identity format, defined in the `core` crate (REQ-A-011) and
generated into the UI contract (REQ-API-008).

## 1. Identifiers

| Concept | Canonical form | Example | Rules |
|---|---|---|---|
| InstrumentId | Registry symbol | `SPX`, `SPY`, `ES`, `NQ`, `QQQ`, `IWM`, `VIX` | Must exist in the instrument registry. A UI and lane grouping, not a tradable identity |
| UnderlyingId | Index or ETF: InstrumentId. Future: `ROOT.YYYYMM` | `SPX`, `SPY`, `ES.202612` | Names the exact underlying contract. A futures option always names its future month |
| OptionClass | Listed option class / product code from the option-series registry | `SPXW`, `SPX`, `SPY`, `EW`, `E1A`, `QN1` | Separates PM and AM, weekly and monthly, standard and adjusted series |
| ContractId | `CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT` | `SPXW:SPX:20261112:5900:C` | **The only identity of an option** (REQ-A-015). Strike written without trailing zeros (`5902.5`). Right is `C` or `P`. Series attributes come from the option-series registry, never from the string |
| VenueContractRef | `{venue, native_id, mapping_version}` | `{ibkr, 735184421, 1}`, `{tastytrade, ".SPXW261112C5900", 1}` | A versioned mapping to a ContractId, never an identity (REQ-GLB-002) |
| VenueId | `ibkr` · `tastytrade` · `schwab` · `tradier` · `sim` | `ibkr` | A broker or data-provider session. Closed set in V2.0; a new venue is an adapter plus a registry entry (REQ-GLB-001) |
| MarketId | ISO 10383 MIC | `XCBO`, `XCME`, `ARCX` | The market an instrument trades on. Not a venue and not a broker: one market is reachable through many venues (REQ-GLB-001) |
| CurrencyCode | ISO 4217 | `USD` | Carried by every `Money` amount (REQ-GLB-003) |
| PrincipalId | UUIDv7 | | Who owns an account, a config version and a command. V2.0 has exactly one principal (REQ-G-002, REQ-GLB-008) |
| AccountRef | `venue:environment:account_number` | `ibkr:paper:DU1234567` | Environment is part of the identity (R02): the same account text in paper and live is two accounts. Masked to last 4 digits in alerts and logs |
| ExposureKey | `venue:environment:account:ContractId` | `ibkr:paper:DU1234567:SPXW:SPX:20261112:5900:C` | Scope of the broker position, quarantine and reconciliation. Trades hold **allocations** on it (10 §3) |
| AllocationId | `ExposureKey` + `trade_id` (+ `leg_id` for a spread leg) | `…:5900:C#T-7F3K2Q` | Scope of protection, lots and P&L for one trade |
| TradeId | UUIDv7; display `T-` + 6 base32 chars | `T-7F3K2Q` | Created only when an order is about to be sent (REQ-A-021) |
| OrderId | UUIDv7 | `01J…` | Intellect's identity of an order. **Never sent as a native broker ID** and never truncated into one (R03); the venue sees a NativeOrderIdentity (§1a) |
| NativeOrderIdentity | Per venue: native order ID, stable host ID, client reference, connection | `{ibkr, paper, DU…, order_id 30412, perm_id 1840023391, order_ref "I2K7Q3M9X1P", client_id 701}` | Allocated and journaled **before** the order's durable flush (§1a) |
| ExecKey | `(venue, environment, account, native_exec_id, correction_seq)` | `(ibkr, paper, DU1234567, 0000e0d5.6730f1a2.01, 1)` | Dedupe key (REQ-ACC-001). Native execution IDs are unique only inside one broker account, so they are never deduplicated across venue, environment or account (R02). A correction keeps the base ID, increments `correction_seq` and links `corrects` to the key it replaces |
| CommandId | UUIDv7 | | One per API command |
| IdempotencyKey | SHA-256 of the logical operation (`trade_id`, action, params) | | Same key twice → original outcome, no second effect (REQ-A-017) |
| EventId | UUIDv7 per journal record | | Distinct from idempotency key and payload hash |
| PayloadHash | SHA-256 of canonical payload bytes | | Conflict detection only |
| DecisionId | UUIDv7 per signal evaluation | | Suppressed signals create no trade |
| ReceiptId + revision | UUIDv7 + integer from 1 | `R-…` v2 | Revisions never edit earlier ones (REQ-ACC-005) |
| ConfigVersion | Monotonic integer + SHA-256 | `v42 · 9f1c…` | Stored on each trade (REQ-CFG-005) |
| ScannerId | `[a-z][a-z0-9_]{2,39}`; user-created: `sc_` + 8 base32 | `sc_7f3k2q4m`, template `es_5pt_move_call` | **Immutable**, assigned at creation, unique for the life of the install, **never reused** after deletion (12 §9.1). The display name is separate and may change |
| StrategyId (= LaneId) | Same format; user-created: `st_` + 8 base32 | `st_m2x9d1ab`, template `spx_oss_2m` | Same rules as ScannerId. `LaneId` in this spec means the StrategyId of a strategy lane |
| DefinitionVersion | Integer from 1, per ScannerId or StrategyId | `v3` | Every applied change is a new version; a version is never edited. A trade stores the strategy id and version it entered under |
| PlanEpoch | Monotonic integer | `epoch 118` | Names one immutable evaluation plan. Every signal and EntryIntent carries `(strategy_id, strategy_version, scanner_id, scanner_version, plan_epoch, decision_id)` (REQ-STU-007). The check compares versions with the plan's; the epoch is for audit and ordering |
| DependencyToken | SHA-256 of the dependency inspection result | | Binds a delete command to what the owner was shown (REQ-STU-012) |

### 1a. Native order identity and execution scope (REQ-A-028, REQ-A-029)

Added 2026-11-14 (second review R02, R03). Brokers do not accept an arbitrary UUID as their
order identity: the IBKR TWS API `placeOrder(id, contract, order)` takes an **integer** order
ID from the session's `nextValidId` sequence, with `orderRef` as an optional free-text
reference and `permId` as the host's stable ID. Other venues have their own rules, recorded as
certified capabilities (26 §2), never assumed.

| Field | Meaning | Rule |
|---|---|---|
| `order_id` | Intellect UUIDv7 | Canonical; every journal record and API object uses it |
| `native_order_id` | The ID the venue requires on submit (IBKR: int from `nextValidId`; a REST venue may assign its own on ack) | When the venue needs it before submit, the adapter allocates it from a journaled pool and it is written in `OrderCreated`, so a crash can never reuse it. IBKR: after every reconnect the pool restarts at `max(nextValidId, highest journaled id + 1)` |
| `native_host_id` | Venue's stable ID once known (IBKR `permId`, a REST order ID) | Recorded on ack; the primary lookup key after it is known |
| `client_ref` | Short correlation token in the venue's free-text field when it has one (IBKR `orderRef`) | `I2` + 10 base32 characters derived from `order_id`; uniqueness is checked against the journal at allocation, and a collision draws the next token. It is a correlation hint, not an identity |
| `connection` | Venue session identity (IBKR `clientId`, REST API key fingerprint) | IBKR orders are owned by the `clientId` that placed them; the adapter records it so recovery queries the right session (`reqAllOpenOrders`, `reqCompletedOrders`, `reqExecutions`) |
| `lookup` | Certified capability: `BY_HOST_ID`, `BY_CLIENT_REF`, `BY_NATIVE_ID`, `HISTORY_ONLY`, `NONE` | The UNKNOWN protocol uses the strongest certified lookup; with `NONE` an order can leave UNKNOWN only through venue status, execution evidence or the owner path in 08 §Order |

Attribute matching (same contract, side, quantity and limit near the same time) is shown to the
owner as a candidate, never used as evidence by the engine.

**Execution scope.** `ExecKey` (table above) scopes every native execution ID to its venue,
environment and account. Raw native IDs, the correction lineage (`corrects`) and the venue's
own timestamps are kept on every execution row.

### ContractId parse and format rules

Changed 2026-11-13 (review B05). The earlier `SYMBOL:YYYYMMDD:STRIKE:RIGHT` could not tell an
AM-settled SPX monthly from a PM-settled SPXW option with the same date, strike and right
(both list on the third Friday), and could not name the future month under an ES or NQ option.

- `CLASS` is an OptionClass from the option-series registry; `UNDERLYING` is an UnderlyingId;
  `YYYYMMDD` is the expiry date in the exchange time zone; `STRIKE` is the decimal strike with
  no thousands separator and no trailing zeros after the decimal point (`5900`, `5902.5`,
  `21.5`); `RIGHT` is `C` or `P`.
- `parse(format(c)) == c` for every valid contract (T-A-015).
- **Option-series registry** (config section `instruments`, shipped in the content pack), keyed
  by `(CLASS, expiry)`: settlement (`AM`, `PM`), exercise style (`EUROPEAN`, `AMERICAN`),
  last trade time, multiplier, deliverable, the underlying it settles against, and per-venue
  symbology templates. A ContractId whose `(CLASS, expiry)` has no registry entry is refused
  with `UNKNOWN_OPTION_SERIES`.
- **Immutability (second review R13, REQ-A-030).** A series record is append-only and versioned
  (`series_version`). Every order, execution and trade stores the series version it was
  created under, and its historical meaning never changes. A content pack can add a new version
  (with a reason) but cannot edit or delete one. A deliverable adjustment after a corporate
  action is a **new class** (as OCC lists it, e.g. `SPY1`), so old orders, receipts and the
  5-session bar history of the old class stay exactly as they were. A change that would alter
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
| SPX AM monthly, same strike and date class | `SPX:SPX:20261218:5900:C` | Distinct from `SPXW:SPX:20261218:5900:C` |
| SPY standard | `SPY:SPY:20261112:590:C` | |
| SPY adjusted (after a corporate action) | `SPY1:SPY:20261218:590:C` | Different deliverable, different class |
| ES weekly on the December future | `EW:ES.202612:20261113:5900:C` | Class codes come from the CME product list in the registry |
| NQ daily on the December future | `QN1:NQ.202612:20261110:20800:C` | |
| Fractional strike | `SPY:SPY:20261112:590.5:P` | |

Required tests (T-A-015, T-A-038 … T-A-041): round trip on random valid contracts; same
underlying, strike, right and expiry under two classes; weekly vs monthly; two ES future months;
fractional strikes; each venue's symbology parsed and formatted back; mapping conflicts refused.

### 1b. Market, currency and principal seams (REQ-GLB-001 … 003, 008; ADR-0019)
Five concepts stay separate: a **venue** is a broker or data-provider session; a **market** is
where an instrument trades (MIC); an **exchange** is the operator of that market; an
**instrument** is the registry definition (11 §1); an **account** is `venue:environment:number`
and belongs to one **principal**. Nothing is derived from another by string matching.
- **A contract's identity never depends on what else exists.** The canonical identity is the
  typed key `ContractKey = (market, class, underlying, expiry, strike, right)`. Every journal
  record, position and order stores `market` as its own field next to the text form, so no
  record is ever interpreted by looking at the registry as it is today.
- **Text form (`ContractId`).** An identity without a prefix is, permanently, a contract in the
  V2.0 US namespace, and a US class code is never reassigned to another meaning. Every contract of
  any other market is **always** written with its `MIC/` prefix, from the day it is added, never
  only after a collision (illustration only, not a supported market:
  `XEUR/ODAX:DAX:20261218:19500:C`). Adding a market therefore cannot change, shorten or
  re-interpret an existing identifier, and a legacy US id replays identically.
- **Listing market versus routing venue.** `market` is the market where the series is listed and
  cleared (its MIC in the series registry). The exchanges or market centers an order may be routed
  to, and the broker that routes it, are venue properties; they are never part of the identity,
  and changing a routing venue never changes a ContractId.
- A series record carries market, currency, multiplier, lot size, tick schedule, exercise and
  settlement style, and the expiry cut-off (11 §1). The engine reads these, not constants.
- Broker symbols live only in versioned `VenueContractRef` mappings. A mapping change creates a
  new version; it never rewrites history.
- `Money` always travels with its `CurrencyCode`. A conversion between currencies is one
  `FX_CONVERT` transaction: two entries, each balanced in its own currency through per-currency
  `FX:CLEARING` accounts, linked by one `fx_id` (09 §2a). Never an implicit rate.

## 2. Numbers

| Type | Representation | Wire format | Example |
|---|---|---|---|
| `Px` | i64 micro-units (1e-6) of the instrument's currency (V2.0: micro-dollars) | Decimal string | `"4.25"` |
| `Qty` | i64 contracts (signed: + long, − short) | Integer | `200` |
| `Money` | i128 micro-units plus a `CurrencyCode` (V2.0: `USD`) | Decimal string and currency | `"-1240.00"` `USD` |
| `Pct` | i64 basis points × 100 (1e-6 of 1.0) | Decimal string | `"0.03"` for 3% |
| `Multiplier` | i64 | Integer | `100` |

Rules:
- Floating point is never used for any of these (REQ-A-016).
- Rounding to a tick is integer division on micro-dollars against the tier's tick, so an
  on-tick price is unchanged (REQ-MD-008).
- Greeks and IV are display/analysis values and may be f64; they never enter money math.

## 3. Time

| Field | Meaning |
|---|---|
| `ts_ns` | UTC wall clock, i64 nanoseconds since epoch |
| `mono_ns` | Monotonic clock, for latency only |
| `venue_ts_ns` | Venue-reported time when available |
| `session_date` | Trading date in the instrument's exchange time zone |
| Market time | Elapsed time counted only while the instrument's session is open (REQ-PRT-012) |
### 3a. Three time zones, never inferred from each other (REQ-GLB-004, ADR-0019)
A wall-clock time means nothing without its zone: `09:35` in `America/New_York` is `08:35` in
`America/Chicago`, and an entry rule that lands an hour late changes what is traded. Every
time-of-day value therefore names its zone, and the engine never borrows one from another place.
| Role | Zone comes from | Used for | Example |
|---|---|---|---|
| Market zone | The instrument's market calendar (`exchange_tz`, 11 §1) | Session open and close, early closes, expiry cut-offs, history windows, `close − N` offsets | SPX `America/Chicago` |
| Schedule zone | The setting's own IANA `time_zone` (default `America/New_York`) | Owner-configured trading windows, for example `lane.{lane}.trade_windows` | `09:35–15:30` in `America/New_York` |
| Owner zone | `owner.timezone` | Display, alert quiet hours and digests, backup time | `America/New_York` |
Rules:
- A window may instead be written as offsets from the instrument's calendar, `open+5m–close−30m`.
  Offsets follow the market zone and the calendar's early closes automatically.
- A clock-time schedule without a zone is rejected when the configuration is saved; it is never
  guessed (validation step of REQ-CFG-003). The V1 value "ET" means exactly `America/New_York`; the V1 import and the
  starter content pack write that zone in, once, and record the conversion.
- A window in a market-local zone (for example `America/Chicago`) is a deliberate choice made by
  naming that zone. It is never the result of the instrument's own zone being applied silently.
- Daylight-saving changes and early closes are evaluated with the named zone's rules on the
  date concerned. The two US zones change on the same day; a future market may not.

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
| OrderRole | `ENTRY` · `PROTECT` · `EXIT` · `LEG` |
| Structure | `SINGLE` · `CREDIT_SPREAD` · `DEBIT_SPREAD` · `IRON_CONDOR` · `STRADDLE` · `STRANGLE` |
| FeedQuality | `WARMING` · `LIVE` · `STALE` · `DOWN` · `RECOVERING` |
| BarOrigin (rank) | `live` (3) · `vendor_hist` (2) · `snapshot` (1) |
| VogOutcome | `GO` · `NO_GO` · `INSUFFICIENT_DATA` · `BYPASSED` |
| InvariantTier | `HALT` · `SCOPE` · `REPORT` · `HEAL` |

Default policy per origin: `STRATEGY → SYSTEM_MANAGED`, `MANUAL → USER_MANAGED`,
`EXTERNAL → UNRESOLVED`. Policy is persisted on the trade and never inferred from IDs,
names or broker order references.

## 5. Reason registry

One registry (`core::reason`) holds every reason code (REQ-A-018). Each entry has:

| Field | Example |
|---|---|
| `code` | `VOG_INSUFFICIENT_DATA` |
| `category` | `SIGNAL` · `RISK` · `PROTECTION` · `VENUE` · `CONFIG` · `MODE` · `ACCOUNTING` · `SYSTEM` |
| `text` | "VOG has 142 of 200 required bars for this strike" (template) |
| `evidence_schema` | `{bars: Qty, required: Qty, contract: ContractId}` |

A CI test asserts every refusal path returns a registered code with evidence matching its
schema (T-A-018). Representative codes:

`SESSION_CLOSED`, `TRADE_WINDOW_CLOSED`, `SIGNAL_COOLING`, `STRATEGY_RULE_FAILED`,
`NO_STRIKE_IN_TOLERANCE`, `VOG_NO_GO`, `VOG_INSUFFICIENT_DATA`, `UNAFFORDABLE_PREMIUM`,
`RISK_DAILY_LOSS`, `RISK_MAX_POSITIONS`, `RISK_ORDER_RATE`, `RISK_FAT_FINGER`, `KILL_SWITCH`,
`ENTRIES_DISABLED`, `VENUE_NOT_READY`, `VENUE_ADAPTER_UNAVAILABLE`, `EXPOSURE_RECONCILING`,
`ORDER_UNKNOWN`, `PROTECTION_STATE_UNKNOWN`, `TARGET_PROVENANCE_BROKEN`, `COMBO_UNSUPPORTED`,
`INVALID_SPREAD_CLOSE_PRICE`, `FEED_STALE`, `PREFLIGHT_TOKEN_INVALID`, `RTH_RESTART_BLOCKED`,
`CONFIG_VALIDATION_FAILED`, `DUPLICATE_COMMAND`, `CRASH_BEFORE_SEND`.
Studio codes (REQ-STU-001 … 022): `STRATEGY_NOT_ACTIVE`, `SCANNER_NOT_ACTIVE`, `PLAN_EPOCH_STALE`,
`DEFINITION_ARCHIVED`, `DEFINITION_RETIRING`, `DEFINITION_REFERENCED`, `DEPENDENCIES_CHANGED`,
`QUOTA_EXCEEDED`, `SLOT_CAPACITY_EXCEEDED`, `RULE_UNSUPPORTED`, `RULE_PARAMETER_INVALID`,
`NO_SCANNER`, `PREVIEW_REQUIRED`, `PREVIEW_NOT_EVALUATED`, `SCANNER_RETIRED` (the cause of a successor version).
