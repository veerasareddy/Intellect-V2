# 06 — Single-Authority Laws V2

V1 enforced its authority rules mostly by documentation and AST scans, and new code kept
reintroducing second writers. V2 enforces them by **construction**: the component that owns
a piece of state is the only one holding a mutable reference to it.

| Law | Statement | Enforcement | Requirement | Test |
|---|---|---|---|---|
| L1 | One AccountAuthority per (venue, account, environment) is the only writer of orders, executions, positions, lots, protection, shield state, lifecycle, closure, receipts and ledger postings. | State is private to the authority struct, which lives on its own thread; other code receives only immutable snapshots. A second writer does not compile. | REQ-A-001 | T-A-001 |
| L2 | Only venue adapters call native broker or exchange APIs; only the AccountAuthority dispatcher calls adapters. | Broker SDK crates are dependencies of `adapters` only; adapter constructors are visible to `runtime` wiring only. CI greps the dependency graph. | REQ-A-002 | T-A-002 |
| L3 | Only the MarketHub writes quotes, chains, bars and feed quality. | Seqlock writer handle owned by feed threads; readers get read handles. | REQ-A-003 | T-A-003 |
| L4 | Only the ConfigAuthority writes effective config. | Config values are `Arc<EffectiveConfig>` snapshots; the only constructor is in ConfigAuthority. | REQ-A-004 | T-A-004 |
| L5 | Only the ModeController sets environment, Dry Run, kill switch and entry gates. | Single owner of `ModeState`; others read snapshots. | REQ-A-005 | T-A-005 |
| L6 | Scanners, OSS, strategies, VOG, sizer and shield rules are pure functions. | `trading::signal` imports only `core` and `market` snapshot types (CI test on `use` paths, ADR-0014), never `trading::account`, `storage`, `adapters`, `api` or Tokio; shield rules are `fn(&ShieldInput) -> Vec<ProtectionChange>`. | REQ-A-006 | T-A-006 |
| L7 | Realized P&L exists only as ledger postings made by the AccountAuthority. | Lint forbids `realized` arithmetic outside `account::ledger`; read models only sum postings. | REQ-ACC-002 | T-ACC-002 |
| L8 | CLOSED_FINAL requires broker-zero evidence and final fees. | Guard on the trade-cycle transition (T-FSM-009). | REQ-ACC-006 | T-ACC-006 |
| L9 | The journal is the only truth; databases are rebuildable projections. | `xtask rebuild-projections` plus byte-equality test. | REQ-A-007 | T-A-007 |
| L10 | Each database file has exactly one writer thread. | The store API hands out a writer handle once per file. | REQ-A-008 | T-A-008 |
| L11 | Every automated exit goes through protection desired-state. | Shields and the stop ladder return `ProtectionChange`; only the protection module emits `VenueCommand`. | REQ-A-009 | T-A-009 |
| L12 | Only the PortfolioGuard grants cross-account risk budget. | Accounts hold a `BudgetSlice` lease; spending above it is refused locally. | REQ-A-010 | T-A-010 |
| L13 | Alerts read committed events only and never block. | Notify subscribes to the projector's committed stream through a bounded queue; overflow is recorded as SUPPRESSED. | REQ-ALR-003 | T-ALR-003 |
| L14 | One concept, one implementation. | Duplicate-symbol lint for indicator, tick, reason and terminal-state modules; review checklist question 11. | REQ-A-011 | T-A-011 |
| L15 | No venue byte before its journal record is durable. | The dispatcher holds `VenueCommand`s in a queue keyed by `seq` and releases only `seq ≤ durable_seq`; the adapter API takes a `DurableCommand` type that only the dispatcher can construct. | REQ-A-013 | T-A-013 |
| L16 | Never two executable sells for the same quantity. | `executable_sell_qty` sums every distinct native sell and is checked inside the protection module before any sell command is built; an existing excess triggers OVERLAP_DETECTED; replace modes come from certified venue capability only. | REQ-PRT-015 | T-PRT-015 |
| L17 | Nothing is released on a timeout. | Order terminal states and reservation release require an evidence value; there is no timer-driven transition to a terminal state. | REQ-A-026 | T-A-026 |
| L18 | Only ConfigAuthority changes the lifecycle of a scanner or strategy, and only the compiled EvaluationPlan decides what is evaluated. The order of messages in an account's own input ring is the order of truth: an EntryIntent before the plan barrier is judged under the old plan, one after under the new, and an unsent entry command of a deactivated or superseded definition is revoked by one compare-and-swap that races only the dispatcher's own claim. | The lifecycle record is written only through ConfigAuthority's handle; the plan is an immutable value; `PlanActivated` is journaled before any barrier is posted; the barrier is an input-ring message the AccountAuthority applies before the next intent; a command is `QUEUED`, then exactly one of `CLAIMED` (dispatcher) or `REVOKED` (barrier). | REQ-STU-007, REQ-STU-010, REQ-STU-020 | T-STU-039 |

## What each law prevents (from V1)

| Law | V1 incident it prevents |
|---|---|
| L1, L11 | 27 stacked sells (six independent SELL paths raced); SPG oversell S42246 |
| L7, L8 | Duplicate wealth application from several close paths |
| L4 | Target 6% → 2% drift when post-fill code re-read raw config |
| L6 | OSS and the engine evaluating the same Veera rule with different defaults |
| L13 | Telegram latency inside the fill path |
| L14 | Divergent copies of the sell-cancel guard, ledger read and order-liveness list |
| L15, L17 | (review B01, B04) an order the engine cannot prove it sent; an order abandoned after quiet queries |
| L16 | 27 stacked sells; the place-new → cancel-old overlap (review B02) |

See 17b-v1-lessons for the full incident list with tests.

## Allowed paths (the only ones)

```
Automated entry : SignalEngine → EntryIntent → AccountAuthority → VenueCommand → venue adapter
Manual order    : API → OwnerCommand → AccountAuthority → VenueCommand → venue adapter
Automated exit  : Shield / ladder → ProtectionChange → AccountAuthority protection → VenueCommand
Closure         : AccountAuthority (broker-zero + fees) → TradeClosedFinal + ledger + wealth postings
Config change   : API → ConfigAuthority → new EffectiveConfig version
Mode change     : API → ModeController → new ModeState
```

Any other path to a broker, a ledger table or the config is a defect.
