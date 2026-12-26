# 04 — Architecture

## 1. Process model

One process. The Tauri 2 desktop app hosts the engine: the `desktop` shell links the `runtime`
crate as a library and starts it (ADR-0025). There is no service, no HTTP port and no WebSocket.
The UI talks to the engine through typed commands, queries and events defined once in the `api`
crate (19). Closing the window hides it; the engine keeps running (REQ-REL-004).

The same `runtime` also builds a headless binary that serves the same contract for replay,
backtest, projection rebuild, Doctor and CI smoke tests (REQ-API-010). It is not a trading
service.

```mermaid
flowchart TB
  subgraph APP["Intellect V2 desktop app (one process)"]
    UI["React UI in the Tauri webview"]
    SHELL["desktop shell — maps the contract to Tauri commands and events"]
    subgraph ENG["engine (runtime crate, linked as a library)"]
      direction TB
      EDGE["Edge I/O — Tokio<br/>venue sockets · market feeds · alerts"]
      MKT["Market thread — MarketHub"]
      SIG["Signal thread — pure evaluation"]
      CORE["Trading-core thread<br/>RiskAuthority · AccountAuthority × N · ModeController · active plan"]
      JW["Journal writer"]
      DB[("intellect.db — journal + projections")]
      MDB[("market.db · recordings/")]
    end
  end
  UI <-->|"commands · queries · events"| SHELL <--> ENG
  EDGE --> MKT --> SIG -->|"TradeProposal"| CORE
  EDGE <-->|"venue events · durable commands"| CORE
  CORE -->|"records"| JW --> DB
  MKT --> MDB
  EDGE <-->|"TWS socket / HTTPS"| BRK["IB Gateway · tastytrade"]
  EDGE <-->|"DXLink stream"| DX["tastytrade market data"]
  EDGE -->|"HTTPS"| MSG["Telegram · SMTP"]
```

## 2. Components and their single authority

| Component | Owns (only writer of) | Reads | Never does |
|---|---|---|---|
| MarketHub | Quotes, chains, Greeks, bars, feed quality, option-history completeness (REQ-A-003, REQ-MD-018) | Feed messages, vendor history | Trading decisions |
| Recorder | The files under `recordings/` (REQ-RSH-002) | What the feed sends the MarketHub, and the bars the hub holds | Anything on the trading path |
| SignalEngine | Nothing; returns Decisions and `TradeProposal`s (REQ-A-006) | MarketHub snapshots, the active plan | I/O, state mutation, sizing, risk |
| RiskAuthority | Sizing, rails, risk reservations, approval; issues `ApprovedIntent` (REQ-A-010, 30) | Proposals, account state, broker summaries, risk config, the stage capital of the trade's wealth plan (30 §3a) | Changing a proposal's terms; gating exits |
| AccountAuthority (one per venue + account + environment) | Orders, executions, positions, lots, protection, shield state, trade lifecycle, closure, receipts, ledger postings (REQ-A-001) | Approved intents, owner commands, venue events, quotes of held contracts | Touching another account's state; changing an intent's terms |
| Venue adapters | Broker sessions and native API calls (REQ-A-002) | Durable commands from the dispatcher | Business decisions |
| ConfigAuthority | Effective config versions (REQ-A-004); the lifecycle, versions and compiled plan of every scanner and strategy (REQ-STU-001); strategy live approvals (REQ-RSH-006) | Drafts from the UI, the rule catalogue | Trading, evaluating a rule |
| ModeController | Environment, Dry Run, kill switch, safety state, global entry gates (REQ-A-005, REQ-SAF-001) | Commands, the invariant engine | Placing orders |
| Journal writer | The journal and every projection table, in one transaction (REQ-A-007, REQ-A-008) | Records from the trading core and the authorities | Interpreting events |
| WealthTracker | Nothing; a read model over ledger postings. It offers one value, the stage capital, to the RiskAuthority (REQ-WM-015, ADR-0042) | The ledger, the plan's ladder | Sizing, approving, blocking |
| Notify | Alert outbox and delivery audit (REQ-ALR-001) | Committed events | Blocking anything |
| Doctor | Health report | Clock, disk, venues, tokens | Changing state |

## 3. Crates

Eight engine crates, plus the `desktop` shell and `xtask` (REQ-A-014, ADR-0014, ADR-0034).
Dependencies point downward only, enforced by a CI test that parses `cargo metadata` (T-A-014).
A ninth engine crate or a new dependency needs an ADR.

| Crate | Responsibility (modules) | May depend on |
|---|---|---|
| `core` | Ids, fixed-point types, time, ContractId and option-series registry types, calendars, reason registry, errors, rule-language types, config schema types, event types. No I/O | — |
| `market` | MarketHub: quote book, chains, bars with price basis, the one indicator library, option intelligence, VIX regime, history planning | core |
| `trading` | `signal` (the evaluator, scanners, strategy gates, VOG, strike selection, proposals; pure) · `risk` (the RiskAuthority: sizing, rails, reservations, approval) · `account` (AccountAuthority: orders, protection, shields, ladder, ledger, closure, receipts, reconciliation, Spread Desk) · `wealth` (tracker, projection and the stage capital; reads the ledger) · `alert_policy` (pure) | core, market (snapshot types only) |
| `adapters` | `ExecutionVenue` and `MarketFeed` traits; `ibkr`, `tastytrade` (includes the DXLink stream), `sim` (SimBroker and the one fill model), `replay` (recorded data as a feed), `messaging` (Telegram, SMTP) | core |
| `storage` | Journal and projections in `intellect.db`, bar cache in `market.db`, recorder files, emergency log, migrations, backups | core |
| `research` | Statistics, reports and the study workflow over the journals and recordings a run produced (32). Holds no wiring and starts no engine | core, market, storage |
| `api` | The UI contract: command, query and event types, generated to TypeScript; read models over the projections. No transport | core, storage (read side) |
| `runtime` | Wiring: supervisor, ModeController, ConfigAuthority, recovery, scheduler, Doctor, updater, alert workers. The backtest runner: the same wiring with the replay feed, the SimBroker and a virtual clock (33 §4). Library for `desktop`, and the headless binary | all |
| `desktop` (shell, not an engine crate) | Tauri 2 app: window, tray, the bridge that maps `api` operations to Tauri commands and events. No business logic | runtime, api |
| `xtask` | The one developer entry point: check, test, bench, spec-check, release, rebuild-projections | — |

`trading` does not depend on `adapters`: the account module emits typed `VenueCommand` values and
consumes typed `VenueEvent` values. Only `runtime` wires the two together, so business logic
cannot call a broker SDK. Purity of `trading::signal` and `trading::alert_policy` is enforced by
a CI test on their `use` paths. An `ApprovedIntent` can be constructed only inside
`trading::risk`, and the account's entry function accepts nothing else (ADR-0029).

Each adapter declares its capabilities through `ExecutionVenue::capabilities()`; the engine checks
the declaration before routing and never emulates an unsupported action (REQ-A-031). The
certified status of each capability is in 31.

## 4. Thread model

Plain OS threads and bounded channels. No core pinning, no lock-free structures, no `unsafe`
(ADR-0031). A structure is made faster only after a stored measurement shows a miss
(REQ-PERF-009).

| Thread | Count | Loop |
|---|---|---|
| Market | 1 | Receive feed messages → update the quote book, bars and indicators → publish immutable snapshots; send ticks of held contracts to the trading core; feed the recorder |
| Signal | 1 | On bar close and on live triggers: evaluate the active plan on snapshots; emit `TradeProposal`s to the trading core. Pure: no I/O. It remembers seven things and no more: the last bar each scanner judged, the last signal of each contract (12 §2), the last trade of each strategy per scanner, instrument and direction, and the proposals still being decided (12 §4), the last NO_GO of each strategy per strike and direction (12 §6), the signals each strategy has had (12 §2, REQ-SIG-010), and the moment of the start. After a restart no proposal is open, and the other six are made again from the Decisions and the start, so none of them is stored (ADR-0053) |
| Trading core | 1 | Drain one ordered queue in strict order: (1) venue events, (2) the writers' answers: what is durable, what failed, what hangs, (3) owner commands, (4) proposals, (5) quotes for held contracts, (6) timers (100 ms). Runs the RiskAuthority, every AccountAuthority, the ModeController and the plan swap. Every state change of every account happens here, and here alone a command is released or withdrawn (§5). It never waits for a disk |
| Journal writer | 1 | Commit pending records and their projection updates in one transaction; publish `durable_seq` (ADR-0011, ADR-0031) |
| Emergency writer | 1 | Append records to `emergency.log`, sync, and answer the trading core (10 §2, ADR-0041). Idle while the journal commits |
| Watchdog | 1 | Every second: the age of the oldest record that waits for its commit, and the age of the heartbeats of the trading core and of the market thread (§7a). It decides nothing about an order |
| Market-store writer | 1 | Write bars to `market.db` and recorder files |
| Reader | 1 | Answer the queries of the pages from the projection tables, one after the other, over a connection of its own that cannot write (ADR-0057). It decides nothing. So a query that takes long holds up other queries, and never a command such as the kill switch |
| Edge runtime | Tokio pool | Venue sockets, market feeds, alert delivery, Doctor |

Venue events come first in the drain order, so a fill is always applied before a command that
depends on it is judged.

**A Decision that ends before a proposal (ADR-0057)** goes to the journal through the queue of the trading core too, in the place of
the proposals (4). So the order of all Decisions is the order of one queue.

**What the trading core shows (ADR-0057).** Some of what a page shows stands in no table: the step of an exit, the stops, what a shield
does next, the loss counted today, the balance of the broker. After each pass that changed one of them the core hands out one
finished view that nobody can change, with the `seq` of the last record it rests on. A page gets the view only when the tables have
reached that `seq`, so the two never contradict each other. Nobody asks the core a question for a page.

**After a fault of the market thread (ADR-0057)** the trading core gets a snapshot without instruments. So nothing in it looks
like a price of now. While the provider's list of contracts is not known, the chain holds no contracts and the feed is DOWN.

**The market and the core read one clock (ADR-0057).** In a played session, a replay and a test both run on the time of the recording.

**Determinism (REQ-A-012).** An AccountAuthority is a pure function of its ordered input:
`(state, input) → (state', [journal records], [venue commands])`. Time comes from the input
(timer events carry a timestamp), never from reading the clock inside the logic. New identifiers
come the same way, from an id source that the wiring injects (05 §1): random in production,
seeded in replay, backtest and tests. No logic creates an identifier itself, and an identifier
that was drawn is journaled, so it belongs to the record and is never drawn again. The same input
log reproduces the same state, which is what replay and crash recovery rely on. The same input
with the same seed also reproduces the same journal bytes, which is what a backtest relies on
(33 §1).

**Why one trading-core thread.** One owner and one execution broker at a time (ADR-0021) do not
need a thread per account. One thread gives the single-writer guarantee, one ordering of plan
swaps and proposals (REQ-STU-007) and one risk budget (REQ-RSK-005) with no cross-thread
protocol. Each account is still a private module that no other code can mutate.

## 5. Durable intent before every broker side effect (REQ-A-013, ADR-0011)

1. The AccountAuthority emits the mutation record (`OrderCreated`, `OrderCancelRequested` or
   `OrderReplaceRequested`) and queues the matching `VenueCommand` with the record's `seq`. The record of a
   wish alone (08 §Order, "A wanted cancel") queues nothing.
2. The journal writer commits with full synchronous durability and publishes `durable_seq`.
   Records waiting when a commit starts join it.
3. **The trading core releases a command, once** (ADR-0041). It does so after it has seen in its own
   queue that the record is durable (`seq ≤ durable_seq`, or synced in `emergency.log`) and after
   the re-check before dispatch (REQ-API-009, 08 §Order). Release and withdrawal are one decision of
   one thread: a released command can no longer be withdrawn, and a withdrawn one is never released,
   also not when its record becomes durable later. The dispatcher holds no command back and judges
   none; it writes to the venue what the core has released. The command
   carries the order's NativeOrderIdentity (05 §1a), allocated by the adapter and written into
   the same durable record; the Intellect id is never truncated into a native id.
4. After a crash nothing is re-sent. Every non-terminal order is resolved by the UNKNOWN
   protocol (08 §Order); entries on its ExposureKey stay blocked until it is resolved.

| Crash point | Journal after restart | Venue | Recovery |
|---|---|---|---|
| Before commit | No record | Nothing (send is gated on `durable_seq`) | Nothing to do. A fill whose record was lost so is recovered from the broker's execution history (10 §2) |
| Committed, bytes not written | Record | Nothing | UNKNOWN(`POSSIBLY_SENT`) → UNKNOWN protocol, never re-sent |
| Withdrawn by the core, and the commit completes after that (ADR-0041) | Record, and in `emergency.log` or the journal the refusal record that names it | Nothing | A create: NOT_SENT when the refusal record is durable; without it UNKNOWN(`POSSIBLY_SENT`) → UNKNOWN protocol. A cancel or a change has no refusal record: its order is UNKNOWN(`RESTARTED`) until the order sync answers, like every order that worked (08 T-FSM-251, 10 §2) |
| Bytes written, no ack | Record (with native identity) | Order may exist | UNKNOWN protocol: strongest certified lookup, execution history, position |
| Acked | Record | Order | Lookup by native identity → adopt the true state |

A venue order carrying an Intellect reference or a journaled native id but no journal record
(`ORPHAN_INTELLECT_ORDER`) cannot occur by construction; finding one is a CRITICAL defect
(ADR-0011 §6).

## 6. Startup sequence

`BOOTING → REPLAYING → RECONCILING → READY` (platform mode machine in 08):

1. Open the data, in exactly this order (ADR-0044, ADR-0045). Failure → HALTED, except where
   08 §Update by hand or 25 §7 says that no engine starts.
   1. Take the single-instance lock (REQ-REL-016); what follows when that fails is in 21 §3 and
      25 §7. The window and the watch for a second start begin here. Until step 1 is done the window
      says "Checking your data", or "Updating your data. Do not close Intellect." while the
      database of an earlier build is copied, migrated and checked.
   2. Look at the log of the database before SQLite opens it, and put it aside when it holds more than SQLite
      will read (10 §4, ADR-0056). Then verify database integrity (`PRAGMA integrity_check`).
   3. Copy, migrate and check a database of an earlier build (08 §Update by hand).
   4. Replay `emergency.log` into the journal (10 §2).
   5. Journal `ModeChanged(UNPLANNED_STOP_FOUND)` when the run before did not end by a planned
      stop (10 §2), and `ModeChanged(LOG_SET_ASIDE)` when a log could not be read whole (10 §4, ADR-0056).
   6. Journal this build's version at its first start on this database (10 §10).
   7. Journal the configuration version with the cause `UPDATE` when the stored one does not fit this
      build (18, "A new build and the stored values", ADR-0047).
   8. Journal `ConfigFieldsActivated` for every waiting value of the class `RESTART`, so those
      values are in force before any component reads the configuration (18 §Activation,
      ADR-0038). If that record cannot be committed, the values in force stay.
2. Load state from the journal and its projections; a HALTED latch that was set before the
   restart is still set (REQ-SAF-002). `ModeChanged(LOG_SET_ASIDE)` sets the same latch, and the start goes on with it as with
   one from an earlier run (10 §4, ADR-0056).
3. Restore shield state for open trades before the first evaluation (REQ-PRT-010).
4. Connect venues. Each goes `CONNECTING → AUTHENTICATED → SYNCING`; protection starts during
   SYNCING (REQ-PRT-014), new protective sells only once the first list and the position are here, exits once the position is here and after a short wait for the list (08 §Venue connection, ADR-0056).
5. Reconcile orders, executions and positions per ExposureKey; import unknown positions as
   EXTERNAL/UNRESOLVED (REQ-A-023).
6. Run a protection sweep; then the venue becomes READY.
7. Entries open only when the boot readiness gate passes (REQ-MD-011) and the live start-safe
   rule allows them (REQ-DRY-001).

**The start has finished** when steps 1 to 3 are done and, for every linked and enabled venue, either steps 4
to 6 are done or the venue could not be reached. With no such venue it has finished after step 3. It waits
for no quote and no open market: step 7 decides about entries only. A venue that is reached later goes
through steps 4 to 6 by itself.

**Halted before step 3 is done (ADR-0041).** The state and the shields are then not loaded and no venue is
connected. Intellect knows no position, judges no stop and sends nothing. CRITICAL `safety.halted` says
exactly this, names the fault, and says that what rests at the broker works on and that the owner must
watch and close positions there; it is repeated every 60 s. Every page shows "—" for positions, never
zero. The owner's Resume, once the storage is healthy, leads back to BOOTING, and every step above runs
from the first (08 T-FSM-309). The same holds for a halt later in the start, up to its end. The platform never reaches READY without steps 2 and 3.
A latch that step 2 finds or that a damaged log sets is not meant here: the start goes on, and stops and exits run (ADR-0056).

## 7. Failure behaviour

What each action may do in each safety state is one table, 16 §7 (REQ-SAF-001). This table says
which state a failure leads to.

| Failure | Safety state | Response |
|---|---|---|
| Journal commit fails, or hangs beyond `journal.hang_limit_ms` (10 §2, ADR-0041) | HALTED (latched) | Every command that waits is withdrawn. No new entries. Risk-reducing commands are decided again and go through `emergency.log` first (ADR-0031 §6); if that fails or hangs too, nothing is sent and resting broker orders stay in place; CRITICAL alert by the ways that need no disk |
| The trading core stalls (§7a) | HALTED (latched) by the watchdog | Nothing can be released, because only the core releases. Resting broker orders stay in place; CRITICAL alert that says stops do not run. When the core moves again it finds the latch |
| The market thread ends or stalls (§7a, ADR-0053) | DEGRADED (every instrument) | Every feed is DOWN (08 T-FSM-363), so no new entry. Exits and protection go on, and a stop that reads a price takes the next source of 13 §4 rule 1. With a position open, CRITICAL `protection.gap` says that the engine gets no market prices. A thread that ended is not started again before the app is |
| Database integrity fails | HALTED (latched) | At boot or at the hourly check |
| Ledger entry does not balance | HALTED (latched) | The entry is rejected (REQ-ACC-002) |
| One venue disconnects | DEGRADED (venue) | Its ExposureKeys keep their protection resting at the broker; entries on that venue blocked |
| One order UNKNOWN | DEGRADED (ExposureKey) | Only that key is quarantined |
| Reconciliation mismatch | DEGRADED (ExposureKey) | Entries on the key blocked until evidence resolves it (REQ-ACC-007) |
| Feed stale | DEGRADED (instrument) | Entries blocked; exits and protection continue on the last fresh bid and then the mark, named |
| Alert provider down | NORMAL | Alerts retry with backoff; nothing else waits |
| Disk nearly full | DEGRADED (platform) at the critical limit of `disk_free_mb` (20) | Doctor FAIL, entries refused with `DISK_SPACE_LOW`. When the disk is full, risk-reducing commands go through the preallocated `emergency.log` (10 §2) |
| Window closed | NORMAL | No effect on the engine |

**No fallback authority.** When the canonical path is unavailable the system fails closed for
entries; it never routes through another venue, another component or a legacy path.

## 7a. The watchdog (ADR-0041)

A check that runs on the thread it watches cannot see that thread stand still. One watchdog thread
therefore watches three others:

| It watches | It sees a fault when | What it does |
|---|---|---|
| The journal writer | The oldest record that was handed over has waited longer than `journal.hang_limit_ms` | It puts the event "commit hangs" into the trading core's queue. The core withdraws, latches and decides again (10 §2) |
| The trading core | Its heartbeat is older than the critical limit of `engine_heartbeat_age` (20) | It hands the HALTED latch to the emergency writer, sets the latch that the core reads before anything else, and raises CRITICAL `safety.halted` itself |
| The market thread (ADR-0053) | It has ended, or its heartbeat is older than `market.feed_down_s` (18) | It puts the event "no market data" into the trading core's queue. That event is T-FSM-363 of 08 for every instrument, and it halts nothing |

The first two are causes of invariants that 20 already lists as HALT: a hang counts as
`journal_append_failures`, a stalled core is `engine_heartbeat_age`. There are still four HALT
invariants. The watchdog touches no order, no position and no journal table. A stalled core sends
nothing while it stalls. When it moves again it reads the latch first, then its queue in the usual
order. An alert the watchdog raises goes to the channels from memory (17 §1).

**The core watches the watchdog.** Each round of the watchdog leaves a time. The trading core reads it on
its 100 ms timer. When it is older than the critical limit of `engine_heartbeat_age`, the core raises the
same HALT itself: without the watchdog a hang of the journal would stay unseen. So one of the two
threads can stand still and the other says so. When both stand still at once, nothing in the process
can say so.

## 8. One risk budget (REQ-RSK-005)

The RiskAuthority on the trading-core thread alone holds the risk budget, one for each account and book
(30 §5). There are no leases and no
separate guard (ADR-0029, ADR-0031). Every working entry reserves its worst-case loss in its
`OrderCreated` record; the reservation is released only when the order is terminal with
evidence. Committed risk is rebuilt from the journal at start. What a wealth plan has in use is the
part of this committed risk that belongs to its trades, not a second budget (30 §3a, ADR-0042). The
rules and the conservation invariant are in 30 §5.

## 9. Repository layout (ADR-0034)

```
Intellect-V2/
├── CLAUDE.md                  the one file every agent loads: rules, change checklist, ownership
├── README.md                  what it is, how to run it, the top-level map
├── Cargo.toml  Cargo.lock  rust-toolchain.toml  deny.toml
├── crates/
│   ├── core/                  types only, no I/O
│   ├── market/                quote book, chain, bars, indicators, option intelligence, VIX regime
│   ├── trading/
│   │   ├── signal/            pure: the evaluator, scanners, gates, strike selection, proposals
│   │   ├── risk/              the one risk authority
│   │   ├── account/           per account: orders, protection, shields, ledger, receipts, reconcile, spreads
│   │   └── wealth/            tracker, projection and stage capital; reads the ledger, never sizes
│   ├── adapters/
│   │   ├── ibkr/  tastytrade/ the only code that speaks a broker's API
│   │   ├── sim/               SimBroker and the one fill model
│   │   ├── replay/            recorded market data as a feed
│   │   └── messaging/         Telegram, email
│   ├── storage/               journal, projections, recorder, backups
│   │   └── migrations/        main/NNNN_name.sql  market/…  recording/…   (forward only)
│   ├── research/              statistics, reports, the study workflow
│   ├── api/                   the UI contract types and read models; no transport
│   └── runtime/               wiring, recovery, scheduler, the backtest runner; library and headless binary
├── desktop/                   Tauri 2 shell. No business logic
├── xtask/                     the one developer entry point
├── ui/                        React and TypeScript
│   └── src/  app/  features/<page>/  shared/  data/  contract/ (generated)  theme/
├── content/                   versioned data the engine loads; never code, never user data
│   ├── instruments/           spx.toml  spy.toml  qqq.toml  vix.toml
│   ├── calendars/             session hours, holidays, early closes, per year
│   ├── fees/                  per broker
│   ├── rules/                 the condition catalogue
│   ├── templates/             starter scanners and strategies
│   ├── sessions/              one synthetic sample day, as plain text (33 §3)
│   ├── config/                the words of the settings (18)
│   └── wealth/                one file per plan: ladder, rules, worked examples
├── testdata/                  shared fixtures only; test code lives in each crate
│   ├── golden/                indicator and evaluator vectors, each with its provenance
│   ├── sessions/              small recorded or synthetic sessions for replay
│   ├── incidents/             one fixture per V1 lesson
│   ├── ledger/                worked examples
│   ├── conformance/           evidence notes for the cells of 31, one file per venue or provider (26 §2), and licences.md for its §6
│   └── perf/                  measurement results that a decision rests on (03 §1a)
├── research/                  reproducible evidence only
│   ├── registry.md            every hypothesis, including the failed ones
│   ├── datasets.toml          name, vendor, licence, range, schema, checksum; the data is outside the repository
│   └── studies/H-001-…/       pre-registered plan and report
├── docs/                      spec, adr, proposals, ui (docs/README.md has the map)
├── scripts/                   shrinks to nothing as xtask takes each job over
└── .github/workflows/         ci.yml · release.yml
```

Rules that keep it clean:
- One concept, one place: an indicator in `market`, the evaluator in `trading/signal`, sizing in
  `trading/risk`, a schema in `crates/storage/migrations/` (REQ-A-011).
- `desktop` and `xtask` hold no business logic; an architecture test checks it.
- Nothing generated is hand-edited: `ui/src/contract/` comes from `api`, config forms from the
  manifest (18).
- Experiments, scratch scripts, raw datasets, databases and recordings stay outside the
  repository. Only fixtures, permanent tests, evidence notes and registered studies are
  committed.

## 10. Data directory on the owner's machine (never in the repository)

```
<app data>/IntellectV2/
├── intellect.db     the journal (the only truth) and its projections; one writer
├── market.db        bar cache; refilled from the provider at any time
├── emergency.log    preallocated; risk-reducing commands when the journal cannot commit
├── instance.lock    locked by the running engine: one instance per data directory (21 §3)
├── raise.request    left by a second start; the running app raises its window and removes it
├── recordings/      sessions of the scanned chains, by date and instrument: the research dataset
├── backups/         encrypted, daily, 14 kept
└── logs/
```

Secrets stay in the OS keychain (REQ-SEC-003). No database ever ships in a release
(REQ-SEC-004). Table definitions are in 10.
