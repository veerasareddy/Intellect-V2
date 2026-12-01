---
inclusion: always
---
# Architecture principle — Intellect owns the intelligence; brokers are adapters

IntellectFinLab V2 is a proprietary, broker-independent trading platform. Brokers and data
providers are replaceable adapters. This is one of the most important decisions in the project
and must be preserved in every slice. Existing spec anchors: law L2 in
`docs/spec/06-single-authority-laws.md`, ADR-0006 (venue traits), ADR-0014 (crates),
`docs/spec/04-architecture.md`.

```
React + TypeScript workstation   (Manual · Positions · Portfolio · Analytics · Configuration)
        │  typed commands / events (versioned contract)
INTELLECT PROPRIETARY RUST ENGINE — broker-independent core
  Strategy & OSS · Order management · Risk & Shields · Trade state machine
  Accounting & Wealth · Config & Alerts · Market-data engine · Recovery & journal
        │
  Canonical interfaces: universal Intellect order, contract, execution, account models
        │
  IBKR adapter · Tastytrade adapter · Tradier adapter · Schwab adapter · (later FIX / native)
  dxFeed adapter · IBKR data adapter                       (market-data adapters)
```
Each adapter translates Intellect commands into its broker's API and normalizes the replies back
into Intellect events.

## Who owns what
| Capability | Owner |
|---|---|
| Strategy signals, OSS, scanners | Intellect |
| Order intent, state machine, routing decisions | Intellect |
| Risk policies, Shields, exit rules | Intellect |
| Partial-fill management, protective-order planning | Intellect |
| Trade-cycle accounting, Wealth Models | Intellect |
| User configuration and alerts | Intellect |
| Contract and order-format translation | Broker adapter |
| Order acceptance, actual execution, fills | Broker / exchange |
| Actual positions, buying power, margin | Broker, reconciled into Intellect |
| Exchange market data | Data providers, through market-data adapters |

**Intellect is authoritative for its internal trading state. The broker is authoritative for actual
executions, externally held positions and account balances. The engine reconciles those facts
continuously and never invents them.**

## Rules that follow
1. The core engine (`core`, `market`, `trading`, `storage`, `api`, `runtime` logic) **never imports
   or depends on IBKR, Tastytrade, Tradier or Schwab SDK types.** Only adapter implementations in
   the `adapters` crate contain broker-specific code. CI checks the dependency graph.
2. All communication between the core and adapters goes through **versioned, Intellect-defined
   interfaces and normalized events** (`ExecutionVenue`, `MarketFeed`, `VenueCommand`).
3. Switching execution broker must not require rewriting the OMS, Shields, accounting or strategy
   logic. The same canonical order intent (for example BUY 10 SPXW CALL at LIMIT 2.50) is
   translated by whichever adapter is configured.
4. **Brokers differ and the differences are explicit, not assumed away**: supported order types,
   permissions, spread handling, margin, cancellation semantics, native order identity. Each
   adapter declares its capabilities; the engine checks them before routing; the conformance
   matrix (venue × instrument, S9) records what was actually certified.
5. Market data follows the same pattern: dxFeed and IBKR are interchangeable data-source
   adapters wherever coverage and entitlements allow. Canonical contracts, quote-freshness and
   bar-history rules are enforced by Intellect, not by the provider.
6. Direct market access (FIX, native exchange) arrives later as another adapter class with no
   change to business logic (ADR-0006).

## What this means for the UI
- Pages show **canonical Intellect models only**. A broker is a label and a set of capabilities,
  never a source of broker-specific fields in page logic.
- Broker selection and capabilities live in Configuration. What a page offers (for example the
  spread ticket, an order type) follows the selected venue's declared capabilities; unsupported
  actions are disabled with the reason shown, never hidden or faked.
- The mock engine plays the role of one more adapter behind the same typed interface, so the
  screens never depend on which broker or feed is behind them.

## Future global markets: design for it now, build none of it (ADR-0019, D-32)
V2.0 ships the US markets only. India, Europe and Asia-Pacific are a later phase, and **nothing
for them is implemented, licensed or certified now**. What we do now is keep these concepts
separate and data-driven, so a new market never means rewriting the OMS, shields, ledger or
strategy code. Authoritative text: `docs/spec/01` REQ-GLB-001 … 010, `04` §3a, `05` §1b, `09` §2a,
`11` §1, tests `26` §3d (T-GLB).
- **Separate concepts:** broker/venue, market (MIC), exchange, instrument, account, principal.
- **Instrument identity** carries market, currency, lot size, tick schedule, multiplier, exercise
  and settlement style, and versioned broker-symbol mappings. A broker symbol is a mapping.
- **Money carries a currency.** Balances are per currency; conversion is an explicit journaled entry.
- **Calendars, hours, expiry cut-offs and history windows come from the instrument's market
  calendar**, as offsets. Never hard-code a US time zone or "ET" in engine logic.
- **Adapters declare capabilities** (orders, spreads, permissions, authentication, pacing, cancel
  semantics). **Regional rules are `MarketPolicy` implementations that fail closed.**
- **Data providers are selected per market.** DXFeed is the V2.0 default for the US, not a rule.
- **One owner in V2.0, but carry `PrincipalId`.** MockEngineProvider (UI test data) and SimBroker
  (simulated venue) are different components.
- Do not add crates, a plugin marketplace, or region-specific logic to the core.

