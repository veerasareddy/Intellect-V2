# ADR-0019 — Global-market seams (design boundaries only)

> **Superseded by ADR-0032 and ADR-0023 on 2026-12-23** (owner decision D-40): no global-market seams. Kept as history; do not build from it.

**Status:** Accepted — owner instruction 2026-11-15, recorded as D-32. Extends ADR-0006 (venue
classes) and ADR-0014 (eight crates); amends REQ-MD-023 and ADR-0017 only where they named DXFeed
as the one history provider.

## Context
The architecture already keeps brokers behind adapters (ADR-0006, law L2) and already stores
`currency`, `exchange_tz`, `calendar` and `settlement` per instrument (11 §1). What it does not yet
separate is the *market* from the broker, `Money` from its currency, a regulatory rule from
engine code, or the history provider from DXFeed. India, Europe and Asia-Pacific markets may be
added in a later phase. If those concepts stay implicit in V2.0, adding a market later means
rewriting the OMS, shields or ledger. This ADR fixes the concepts now, at design level, so it does
not.

## Decision
1. Ten requirements, REQ-GLB-001 … 010 (01 §3). Broker/venue, market (MIC), exchange, instrument,
   account and principal are separate types (05 §1, §1b).
2. Instrument identity gains market, lot size, exercise style, fee schedule, history provider and
   versioned broker-symbol mappings (11 §1). The canonical identity is the typed `ContractKey`
   including the listing market; the unprefixed text form is permanently the V2.0 US namespace and
   every other market is always prefixed, so adding a market never changes an existing identifier
   (05 §1b, corrected after the independent review).
3. `Money` carries a currency. The ledger balances inside each currency; a conversion is two
   separately balanced legs through per-currency clearing accounts under one `fx_id` (09 §2a, 05 §2).
4. Calendars, hours, cut-offs and history windows come from the instrument's market calendar.
   Every time-of-day value names its zone: market zone for session rules, the setting's own zone
   for owner trading windows (legacy "ET" means `America/New_York`), `owner.timezone` for owner
   display and alerts. A zone is never inferred from an instrument (05 §3a, REQ-GLB-004).
5. Adapters declare `VenueCapabilities`; regional rules are `MarketPolicy` implementations that
   fail closed; both use types in `core` and are evaluated before an order exists (04 §3a).
6. The history supervisor uses the certified provider chosen per contract by precedence (series
   override, instrument, market default) and checked against entitlements; DXFeed is the V2.0
   default for the US; only the affected contracts become unavailable (REQ-MD-023, REQ-GLB-007).
7. V2.0 keeps one owner. `PrincipalId` is carried everywhere so more principals can come later
   (REQ-G-002, REQ-GLB-008).
8. MockEngineProvider (UI test provider) and SimBroker (simulated venue) stay separate (REQ-GLB-009).
9. Design tests T-GLB-001 … 010 (26 §3d) prove a synthetic second market and currency fit without
   touching OMS, shield, ledger or strategy code.

## Not decided here
No Indian, European or Asian broker, market or provider is implemented, licensed or certified. No
specific regional regulation is encoded: when a market is added, its rules are researched and
written as a `MarketPolicy` and certified then. No plugin marketplace, no new crate, no new
service, and no change to the V2.0 slice plan: the T-GLB tests run inside S0, S1 and S2.

## Compatibility review
Adding a future market, such as an Indian broker, a European exchange or an Asian exchange.
| Change needed | Where it goes | Trading core touched? |
|---|---|---|
| A new broker's API and order format | New adapter in `adapters` implementing `ExecutionVenue` | No |
| That broker's symbols, order types, rate limits, authentication, cancel rules | `VenueCapabilities` declaration, certified per cell (26 §2) | No |
| The market's instruments (underlying, multiplier, lot size, tick schedule, expiry and settlement rules) | Instrument and series definitions in the content pack (11 §1) | No |
| Trading hours, holidays, early closes, daylight-saving rules | Exchange calendar in the content pack (11) | No |
| Currency | `CurrencyCode` on `Money`; per-currency ledger balances; `FX_CONVERT` entries (09 §2a) | No |
| Exchange and broker fees | Fee schedule in the content pack (09 §2a) | No |
| Regional authorization and compliance rules | `MarketPolicy` implementation, failing closed (04 §3a) | No |
| Market-data feed and history | `MarketFeed` provider adapter, certified; selected per market (REQ-GLB-007) | No |
| A second user | `PrincipalId` already carried; add principals and authentication | Account authority unchanged |
Items outside this table (for example a market whose order model cannot be expressed by the
canonical order states in 08) are a design change and need their own ADR and freeze.

## Consequences
- The registry, ledger and calendar gain a few fields; V2.0 values are all US and USD.
- A small amount of indirection (a `CurrencyCode`, a capability check, a policy check) exists in
  V2.0 even though only one market uses it. That cost is accepted.
- T-GLB-010 makes a US assumption in core code a failing test.
