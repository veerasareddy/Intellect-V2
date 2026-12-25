# 06 — Single-authority laws

V1 enforced its authority rules mostly by documentation and code scans, and new code kept
reintroducing second writers. V2 enforces them by **construction**: the component that owns a
piece of state is the only one that can reach it.

| Law | Statement | Enforcement | Requirement | Test |
|---|---|---|---|---|
| L1 | One AccountAuthority per (venue, account, environment) is the only writer of orders, executions, positions, lots, protection, shield state, lifecycle, closure, receipts and ledger postings. | State is private to the account module, which runs only on the trading-core thread; other code receives immutable snapshots. A second writer does not compile. | REQ-A-001 | T-A-001 |
| L2 | Only venue adapters call native broker APIs; only the AccountAuthority dispatcher calls adapters. | Broker SDK crates are dependencies of `adapters` only; adapter constructors are visible to `runtime` wiring only. CI checks the dependency graph. | REQ-A-002 | T-A-002 |
| L3 | Only the MarketHub writes quotes, chains, bars and feed quality. | The quote book is owned by the market thread; readers get immutable snapshots. | REQ-A-003 | T-A-003 |
| L4 | Only the ConfigAuthority writes effective config. | Config values are `Arc<EffectiveConfig>` snapshots; the only constructor is in ConfigAuthority. | REQ-A-004 | T-A-004 |
| L5 | Only the ModeController sets environment, Dry Run, kill switch, safety state and entry gates. | Single owner of `ModeState`; others read snapshots. | REQ-A-005 | T-A-005 |
| L6 | Scanners, strategy gates, VOG, strike selection and shield rules are pure functions, and there is one evaluator. | `trading::signal` imports only `core` and `market` snapshot types (CI test on `use` paths), never `trading::account`, `trading::risk`, `storage`, `adapters`, `api` or Tokio; shield rules are `fn(&ShieldInput) -> Vec<ProtectionChange>`. | REQ-A-006 | T-A-006 |
| L7 | Realized P&L exists only as ledger postings made by the AccountAuthority. | Lint forbids `realized` arithmetic outside `account::ledger`; read models only sum postings. | REQ-ACC-002 | T-ACC-002 |
| L8 | CLOSED_FINAL requires broker-zero evidence and final fees. | Guard on the trade-cycle transition (T-FSM-009). | REQ-ACC-006 | T-ACC-006 |
| L9 | The journal is the only truth; every other table is a rebuildable projection. | `xtask rebuild-projections` plus a byte-equality test. | REQ-A-007 | T-A-007 |
| L10 | Each database file has exactly one writer thread. | The store API hands out a writer handle once per file. | REQ-A-008 | T-A-008 |
| L11 | Every automated exit goes through protection desired-state. | Shields and the stop ladder return `ProtectionChange`; only the protection module emits `VenueCommand`. | REQ-A-009 | T-A-009 |
| L12 | Only the RiskAuthority sizes, applies rails, takes the smaller of the risk quantity and the plan quantity, reserves risk and approves an entry; nobody changes an approved term. | `ApprovedIntent` has a private constructor in `trading::risk` and no mutable field; the account's entry function takes only that type; an intent whose terms differ from its proposal is refused. | REQ-A-010, REQ-RSK-001 | T-A-010 |
| L13 | Alerts read committed events only and never block. The one exception: a CRITICAL alert while the journal cannot commit (REQ-ALR-001, 17 §1). | Notify subscribes to the committed stream through a bounded queue; overflow is recorded as SUPPRESSED. | REQ-ALR-003 | T-ALR-003 |
| L14 | One concept, one implementation. | Duplicate-symbol lint for indicator, tick, reason and terminal-state modules; review checklist question 11. | REQ-A-011 | T-A-011 |
| L15 | No venue byte before its journal record is durable. | The trading core alone releases a command, once, after it has seen the record durable; release and withdrawal are one decision (04 §5, ADR-0041). The adapter API takes a `DurableCommand` type that only this release can construct. | REQ-A-013 | T-A-013 |
| L16 | Never two executable sells for the same quantity. | `executable_sell_qty` sums every distinct native sell and is checked inside the protection module before any sell command is built; an existing excess, over a long of zero too, starts the excess rule in every state (13 §1, ADR-0041); replace modes come from certified venue capability only. | REQ-PRT-015 | T-PRT-015 |
| L17 | Nothing is released on a timeout. | Order terminal states and reservation release require an evidence value; there is no timer-driven transition to a terminal state. | REQ-A-026 | T-A-026 |
| L18 | Only the ConfigAuthority changes the lifecycle of a scanner or strategy, and only the compiled plan decides what is evaluated. A proposal is judged against the plan in force when it reaches the trading core. | The lifecycle record is written only through ConfigAuthority's handle; the plan is an immutable value; the plan swap and every proposal arrive on the trading core's one ordered queue, and a proposal whose strategy or scanner version is not ACTIVE in the plan is refused. | REQ-STU-007, REQ-STU-010 | T-STU-013, T-STU-014 |
| L19 | A wealth plan can lower the size of an automated entry and never raise it, approve, force or hurry one. The RiskAuthority reads one value of it, the stage capital (30 §3a, ADR-0042). | `trading::wealth` has no function that returns a quantity, an approval or a block. `trading::risk` imports from it only the type of the stage capital, with the week and milestone it came from; `trading::signal` and `trading::account` do not import it (CI test on `use` paths). | REQ-WM-015 | T-WM-015 |
| L20 | No live automated entry without the owner's approval of that strategy version. | The trading core checks the journaled approval before the RiskAuthority sizes; a version without one is routed to the SimBroker. | REQ-RSH-006 | T-RSH-006 |
| L21 | HALTED ends only by the owner's Resume command. | `ModeState` has no transition out of HALTED except the handler of the re-authenticated command, which checks every HALT condition. | REQ-SAF-002 | T-SAF-002 |

## What each law prevents (from V1)

| Law | V1 incident it prevents |
|---|---|
| L1, L11 | 27 stacked sells (six independent SELL paths raced); SPG oversell S42246 |
| L7, L8 | Duplicate wealth application from several close paths |
| L4 | Target 6% → 2% drift when post-fill code re-read raw config |
| L6 | The scanner and the engine evaluating the same rule with different defaults; a condition read the wrong way round in one of them (17b L-27) |
| L12, L19 | Size decided in more than one place; a plan target driving exposure (ADR-0024, ADR-0042) |
| L13 | Telegram latency inside the fill path |
| L14 | Divergent copies of the sell-cancel guard, ledger read and order-liveness list |
| L15, L17 | An order the engine cannot prove it sent; an order abandoned after quiet queries |
| L16 | 27 stacked sells; the place-new → cancel-old overlap |

See 17b for the full incident list with tests.

## Allowed paths (the only ones)

```
Automated entry : SignalEngine → TradeProposal → RiskAuthority → ApprovedIntent
                  → AccountAuthority → VenueCommand → venue adapter
Plan bound      : wealth tracker → stage capital (one value) → RiskAuthority, automated entries only
Manual order    : UI command → RiskAuthority (rails, no resize) → AccountAuthority → VenueCommand → venue adapter
Automated exit  : Shield / ladder → ProtectionChange → AccountAuthority protection → VenueCommand
Closure         : AccountAuthority (broker-zero + fees) → TradeClosedFinal + ledger postings
                  → wealth tracker reads the postings
Config change   : UI command → ConfigAuthority → new EffectiveConfig version / new plan
Mode change     : UI command → ModeController → new ModeState
Live approval   : UI command (re-authenticated) → ConfigAuthority → StrategyLiveApproved record
```

Any other path to a broker, a ledger table or the config is a defect.
