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
| Recorder | The files under `recordings/` (REQ-RSH-002) | MarketHub quotes of the scan window | Anything on the trading path |
| SignalEngine | Nothing; returns Decisions and `TradeProposal`s (REQ-A-006) | MarketHub snapshots, the active plan | I/O, state mutation, sizing, risk |
| RiskAuthority | Sizing, rails, risk reservations, approval; issues `ApprovedIntent` (REQ-A-010, 30) | Proposals, account state, broker summaries, risk config | Changing a proposal's terms; gating exits |
| AccountAuthority (one per venue + account + environment) | Orders, executions, positions, lots, protection, shield state, trade lifecycle, closure, receipts, ledger postings (REQ-A-001) | Approved intents, owner commands, venue events, quotes of held contracts | Touching another account's state; changing an intent's terms |
| Venue adapters | Broker sessions and native API calls (REQ-A-002) | Durable commands from the dispatcher | Business decisions |
| ConfigAuthority | Effective config versions (REQ-A-004); the lifecycle, versions and compiled plan of every scanner and strategy (REQ-STU-001); strategy live approvals (REQ-RSH-006) | Drafts from the UI, the rule catalogue | Trading, evaluating a rule |
| ModeController | Environment, Dry Run, kill switch, safety state, global entry gates (REQ-A-005, REQ-SAF-001) | Commands, the invariant engine | Placing orders |
| Journal writer | The journal and every projection table, in one transaction (REQ-A-007, REQ-A-008) | Records from the trading core and the authorities | Interpreting events |
| WealthTracker | Nothing; a read model over ledger postings (REQ-WM-015) | The ledger | Sizing, approving, blocking |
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
| `trading` | `signal` (the evaluator, scanners, strategy gates, VOG, strike selection, proposals; pure) · `risk` (the RiskAuthority: sizing, rails, reservations, approval) · `account` (AccountAuthority: orders, protection, shields, ladder, ledger, closure, receipts, reconciliation, Spread Desk) · `wealth` (tracker and projection; reads the ledger) · `alert_policy` (pure) | core, market (snapshot types only) |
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
| Signal | 1 | On bar close and on live triggers: evaluate the active plan on snapshots; emit `TradeProposal`s to the trading core. Pure: no I/O, no state outside its own cooldown memory, which is derived from Decisions |
| Trading core | 1 | Drain one ordered queue in strict order: (1) venue events, (2) owner commands, (3) proposals, (4) quotes for held contracts, (5) timers (100 ms). Runs the RiskAuthority, every AccountAuthority, the ModeController and the plan swap. Every state change of every account happens here |
| Journal writer | 1 | Commit pending records and their projection updates in one transaction; publish `durable_seq` (ADR-0011, ADR-0031) |
| Market-store writer | 1 | Write bars to `market.db` and recorder files |
| Edge runtime | Tokio pool | Venue sockets, market feeds, alert delivery, Doctor |

Venue events come first in the drain order, so a fill is always applied before a command that
depends on it is judged.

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
   `OrderReplaceRequested`) and queues the matching `VenueCommand` with the record's `seq`.
2. The journal writer commits with full synchronous durability and publishes `durable_seq`.
   Records waiting when a commit starts join it.
3. The dispatcher writes a command to the venue only when `seq ≤ durable_seq`. The command
   carries the order's NativeOrderIdentity (05 §1a), allocated by the adapter and written into
   the same durable record; the Intellect id is never truncated into a native id.
4. After a crash nothing is re-sent. Every non-terminal order is resolved by the UNKNOWN
   protocol (08 §Order); entries on its ExposureKey stay blocked until it is resolved.

| Crash point | Journal after restart | Venue | Recovery |
|---|---|---|---|
| Before commit | No record | Nothing (send is gated on `durable_seq`) | Nothing to do |
| Committed, bytes not written | Record | Nothing | UNKNOWN(`POSSIBLY_SENT`) → UNKNOWN protocol, never re-sent |
| Bytes written, no ack | Record (with native identity) | Order may exist | UNKNOWN protocol: strongest certified lookup, execution history, position |
| Acked | Record | Order | Lookup by native identity → adopt the true state |

A venue order carrying an Intellect reference or a journaled native id but no journal record
(`ORPHAN_INTELLECT_ORDER`) cannot occur by construction; finding one is a CRITICAL defect
(ADR-0011 §6).

## 6. Startup sequence

`BOOTING → REPLAYING → RECONCILING → READY` (platform mode machine in 08):

1. Take the single-instance lock (REQ-REL-016). Verify database integrity
   (`PRAGMA integrity_check`) and replay `emergency.log` into the journal. Failure → HALTED.
   Then, before step 2, the engine journals `ConfigFieldsActivated` for every waiting value of
   the class `RESTART`, so those values are in force before any component reads the
   configuration (18 §Activation, ADR-0038). The records of `emergency.log` come first
   (10 §2). If that record cannot be committed, the engine is HALTED and the values in force
   stay.
2. Load state from the journal and its projections; a HALTED latch that was set before the
   restart is still set (REQ-SAF-002).
3. Restore shield state for open trades before the first evaluation (REQ-PRT-010).
4. Connect venues. Each goes `CONNECTING → AUTHENTICATED → SYNCING`; protection starts during
   SYNCING (REQ-PRT-014).
5. Reconcile orders, executions and positions per ExposureKey; import unknown positions as
   EXTERNAL/UNRESOLVED (REQ-A-023).
6. Run a protection sweep; then the venue becomes READY.
7. Entries open only when the boot readiness gate passes (REQ-MD-011) and the live start-safe
   rule allows them (REQ-DRY-001).

## 7. Failure behaviour

What each action may do in each safety state is one table, 16 §7 (REQ-SAF-001). This table says
which state a failure leads to.

| Failure | Safety state | Response |
|---|---|---|
| Journal commit fails | HALTED (latched) | No new entries. Risk-reducing commands go through `emergency.log` first (ADR-0031 §6); if that fails too, nothing is sent and resting broker orders stay in place; CRITICAL alert |
| Database integrity fails | HALTED (latched) | At boot or at the hourly check |
| Ledger entry does not balance | HALTED (latched) | The entry is rejected (REQ-ACC-002) |
| One venue disconnects | DEGRADED (venue) | Its ExposureKeys keep their protection resting at the broker; entries on that venue blocked |
| One order UNKNOWN | DEGRADED (ExposureKey) | Only that key is quarantined |
| Reconciliation mismatch | DEGRADED (ExposureKey) | Entries on the key blocked until evidence resolves it (REQ-ACC-007) |
| Feed stale | DEGRADED (instrument) | Entries blocked; exits and protection continue on the last fresh bid and then the mark, named |
| Alert provider down | NORMAL | Alerts retry with backoff; nothing else waits |
| Disk nearly full | DEGRADED (platform) below the critical threshold | Doctor FAIL, entries blocked; the journal keeps headroom for protection records |
| Window closed | NORMAL | No effect on the engine |

**No fallback authority.** When the canonical path is unavailable the system fails closed for
entries; it never routes through another venue, another component or a legacy path.

## 8. One risk budget (REQ-RSK-005)

The RiskAuthority on the trading-core thread holds the only budget. There are no leases and no
separate guard (ADR-0029, ADR-0031). Every working entry reserves its worst-case loss in its
`OrderCreated` record; the reservation is released only when the order is terminal with
evidence. Committed risk is rebuilt from the journal at start. The rules and the conservation
invariant are in 30 §5.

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
│   │   └── wealth/            tracker and projection; reads the ledger, never sizes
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
├── recordings/      quotes of the scanned chains, by date and instrument: the research dataset
├── backups/         encrypted, daily, 14 kept
└── logs/
```

Secrets stay in the OS keychain (REQ-SEC-003). No database ever ships in a release
(REQ-SEC-004). Table definitions are in 10.
