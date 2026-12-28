# 07 — Trade Lifecycle

This document shows how a trade moves through the system end to end. The state machines
themselves (with transition tables and test IDs) are in 08.

## 1. Automated single-leg trade (SPX example)

An automated entry passes through three immutable records (REQ-RSK-001, ADR-0029): a
`TradeProposal` from the signal pipeline, an `ApprovedIntent` from the RiskAuthority and an order
from the AccountAuthority. The RiskAuthority and every AccountAuthority run on the one
trading-core thread (ADR-0031).

```mermaid
sequenceDiagram
  autonumber
  participant MH as MarketHub
  participant SG as Signal pipeline (pure)
  participant RA as RiskAuthority
  participant AA as AccountAuthority (ibkr:paper:DU…)
  participant J as Journal
  participant V as IBKR adapter
  participant N as Notify / UI
  MH->>SG: bar close SPXW:SPX:20261112:5900:C (2m)
  SG->>SG: scanner trigger → lane spx_oss_call_2m conditions → strike Δ0.30 → VOG GO
  SG->>RA: TradeProposal(decision_id, contract, limit 4.00, shield DAY, target 3%, versions; no quantity)
  RA->>RA: size = floor(risk budget 4,000 ÷ loss per unit 400) = 10; every rail PASS; plan step floor(free plan capital 5,000 ÷ 400) = 12, so 10 stays; risk reserved
  RA->>AA: ApprovedIntent(proposal terms unchanged, qty 10, reservation)
  AA->>AA: operational gates: mode, qualified quote, venue READY, intent unexpired
  AA->>J: TradePlanned + OrderCreated(ENTRY, order_id, native identity: IBKR order_id from nextValidId, orderRef)
  J-->>AA: durable_seq covers OrderCreated (ADR-0011)
  AA->>V: PlaceOrder BUY 10 @ 4.00
  V-->>AA: Ack (changes no position, REQ-SAF-005)
  V-->>AA: Fill exec_id=E1 qty 4 @ 4.00
  AA->>J: ExecutionConfirmed + LedgerEntry(BUY) + ProtectionObligated(4) + OrderCreated(PROTECT)
  J-->>AA: durable_seq (one commit covers the fill and the protective order)
  AA->>V: PlaceOrder SELL 4 @ 4.20 (PROTECT; 4.00 × 1.03 = 4.12 snaps up to the 0.10 tick)
  AA->>N: positions / protection deltas, alert order.entry.partial
  V-->>AA: Fill exec_id=E2 qty 6 @ 4.00
  AA->>J: ExecutionConfirmed + LedgerEntry(BUY) + ProtectionResized(10) + OrderReplaceRequested
  J-->>AA: durable_seq
  AA->>V: Resize PROTECT → SELL 10 @ 4.20 by replace_mode (amend if certified, else cancel → confirm → place 10)
  Note over AA: shields evaluate on every quote of the held contract + 100 ms timer
  V-->>AA: Fill exec_id=E3 SELL 10 @ 4.20
  AA->>J: ExecutionConfirmed + LedgerEntry(SELL, FIFO)
  AA->>V: QueryPosition(ExposureKey)
  V-->>AA: position 0 (broker-zero evidence)
  AA->>J: TradeFlat + Receipt revision 0 PROVISIONAL
  V-->>AA: CommissionReport E1,E2,E3
  AA->>J: LedgerEntry(FEES) + Receipt revision 1 FINAL + TradeClosedFinal + WealthPosting(TRADE_PNL)
  AA->>N: receipt.final, trade.final alert
```

The loss per unit in the example is the full premium, 4.00 × 100 = 400, because
`risk.size_on_full_premium` is on. With it off, the shield's hard-stop fraction applies: a Day
Shield at 0.60 gives 4.00 × 100 × 0.60 = 240 (REQ-RSK-002, 30 §3).

Key rules shown:
- The quantity comes from the RiskAuthority only. The account may refuse the intent for an
  operational reason; it never changes the contract, side, quantity, price or exit terms
  (REQ-RSK-006, REQ-API-009).
- An acknowledgement is not a fill: positions, lots and protection change only on execution
  reports (REQ-SAF-005).
- Protection starts at the **first** fill, not when the entry completes (REQ-PRT-001).
- No venue byte leaves before its journal record is durable (REQ-A-013).
- Protection grows with fills through the venue's certified `replace_mode`; two sells able to
  fill the same quantity never exist at once (REQ-PRT-004, REQ-PRT-015).
- Closure needs broker-zero evidence, every order terminal and final fees (REQ-ACC-006).
- The wealth posting is written in the same journal transaction as `TradeClosedFinal`
  (REQ-WM-002). It goes to the book of the trade's plan in that environment. The stage that book
  has reached is an upper bound of the next automated entry's size; it never raises one and never
  forces a trade (REQ-WM-015, 30 §3a).

## 2. Decision pipeline (before any trade exists)

```mermaid
flowchart LR
  S[Signal] --> G1[Session & window] --> G2[Signal cooling] --> G3[Strategy conditions]
  G3 --> G4[Strike selection] --> G5[VOG] -->|TradeProposal| G6[Sizing] --> G7[Risk rails]
  G7 --> G7A[Plan step] -->|ApprovedIntent| G8[Mode] --> G9[Quote qualification] --> G10[Venue readiness]
  G10 -->|all PASS| OR[Order created → trade PLANNED]
  G1 & G2 & G3 & G4 & G5 & G6 & G7 & G7A & G8 & G9 & G10 -->|any FAIL| SU[SUPPRESSED or NO_TRADE, reason + evidence]
```

| Gates | Judged by | Ends in |
|---|---|---|
| Session and trade window, signal cooling, strategy conditions, strike selection, VOG | Signal pipeline (pure) | `TradeProposal`: contract, direction, entry and exit terms, versions, market snapshot. No risk claim, no quantity |
| Sizing, risk rails, the plan step | RiskAuthority (30) | `ApprovedIntent`: the proposal's terms unchanged, quantity, the risk reserved, every rail with its value, the trade's wealth plan with the values of the plan step |
| Mode, quote qualification, venue readiness | AccountAuthority | The order |

Every gate records PASS, FAIL or SKIP with its values and the component that judged it in the
Decision record (REQ-SIG-006). Before sizing, the trading core refuses a proposal whose strategy
or scanner version is not ACTIVE in the plan it holds (REQ-STU-007), and a strategy version
without the owner's live approval trades in Dry Run only (REQ-RSH-006, 16 §8). A SUPPRESSED decision never creates a trade (REQ-A-021). A
session date on which no series of the instrument expires ends the decision as NO_TRADE with
`NO_SERIES_TODAY` (12 §4). A size
below one contract, by the risk settings or by the plan's free capital, ends the decision as NO_TRADE
with `SIZE_BELOW_ONE_CONTRACT`; an unknown stage capital ends it as NO_TRADE with
`PLAN_CAPITAL_UNKNOWN` (30 §3a); when the order
price moves more than one tick after sizing, the intent is void and the proposal is sized again
(REQ-RSK-003). No gate is ever relaxed to produce a trade (REQ-SIG-018).

## 3. Manual trade

1. Owner selects contract and parameters on the Manual page, and the wealth plan the trade counts
   toward: by default the active plan, or none. The plan changes no quantity (30 §6).
2. The UI asks for a preflight (19); the engine returns the checks, including the RiskAuthority's
   rails for the owner's quantity, and a single-use token (REQ-API-006).
3. Owner confirms (or Quick mode skips the dialog) and the UI sends the order command with the
   token (19).
4. The RiskAuthority checks the owner's quantity against every rail except the per-trade risk
   budget (30 §6) and refuses with a reason when it breaks one. It never resizes a manual order (REQ-RSK-007).
5. AccountAuthority creates the trade with origin `MANUAL`, policy `USER_MANAGED`.
6. Fills follow the same path as an automated trade, except: no shield rules and no
   automatic exits. When the owner turned **TRG** on, a target sell is attached at
   `entry × (1 + target%)`, snapped up to the tick grid (REQ-PRT-013).
7. The owner can switch the position to `PROTECTION_ONLY` with the position-policy command (19);
   shields then apply from that moment.
8. Manual orders follow the manual route, not Auto Dry Run (REQ-DRY-005, REQ-DRY-009).

## 4. Spread trade

```mermaid
sequenceDiagram
  participant UI
  participant RA as RiskAuthority
  participant AA as AccountAuthority
  participant V as Venue adapter
  UI->>RA: place spread (iron condor, 4 legs, net credit 1.20, owner quantity)
  RA->>AA: approved: manual quantity checked against the rails, never resized
  AA->>AA: venue capability: native combo?
  alt combo supported
    AA->>V: PlaceComboOrder (one order, 4 legs)
    V-->>AA: leg fills (per leg exec ids)
    AA->>AA: plan OPEN when all legs filled in ratio
  else not supported
    AA-->>UI: REJECTED COMBO_UNSUPPORTED (no legging)
  end
  Note over AA: take-profit 50%, stop-loss 100%, EOD (calendar close − 10 min), gamma and breach shields
  AA->>V: PlaceComboOrder (close)
  V-->>AA: leg fills, close price validated 0 ≤ p ≤ width + tolerance
  AA->>AA: FLAT_PENDING_FINAL → CLOSED_FINAL, P&L from per-leg executions
```

If leg quantities diverge at any point, the plan enters `LEG_EXPOSURE_ALERT`
(REQ-SPR-007); the owner decides the repair.

## 5. Dry Run trade

1. Same decision pipeline as §2, sizing, rails and the plan step included. The plan step reads the
   book of the plan in this environment, which a DRY trade never moves (REQ-WM-005). The Mode gate
   notes `book = DRY`.
2. AccountAuthority routes the ApprovedIntent to the **SimBroker** account for the DRY book.
3. SimBroker fills it by the one fill model on live quotes: buy at the ask, sell at the bid, the
   venue's fees, slippage in ticks, a limit fills only when the quote reaches it, and no fill on
   a quote that is not execution-qualified (REQ-RSH-001).
4. The simulated trade is then protected, shielded and closed by the same rules as a real trade,
   so its result is measured (REQ-DRY-003).
5. Records are journaled in the DRY book; Analytics, Spreads and Trade Story show them with 🧪; Portfolio, wealth and
   reconciliation never see them (REQ-DRY-004).
6. Operational alerts carry the 🧪 DRY RUN badge (REQ-DRY-006).

A strategy version that holds no live approval runs here only: its live entries are refused with
`STRATEGY_NOT_LIVE_APPROVED` (REQ-RSH-006).

## 6. Restart in the middle of a trade

| State at crash | After restart |
|---|---|
| Entry working, partial fill | Journal replay restores the trade as OPEN with filled qty; venue lookup by native identity returns the entry's true state; protection is checked against required qty and repaired if short |
| Protection placed but not acknowledged | Lookup by native identity: found → adopt. Not found → the sell stays UNKNOWN and counts as executable (no second sell, REQ-PRT-015); it is placed again only after PROVEN_NOT_ACCEPTED or venue terminal evidence. The gap is alerted CRITICAL (`order.unknown`) |
| Shield time stop already fired (profit lock) | Shield state restored from the journal before the first evaluation, so the time stop does not fire again (REQ-PRT-010) |
| Exit ladder mid-rung | Ladder state is intentionally not persisted; on restart the stop rules and the liquidation window are judged first, before a protective sell is placed. If one still stands, the ladder clears every sell that can still fill, the one of the ladder before the crash included, and starts at RUNG0 from the qualified bid (08 T-FSM-298, ADR-0060) |
| An exit order of the owner's own rests | It is looked up like every order. While it can still fill, the ladder is in OWNER_ORDER and no protective sell is placed. The stop rules, the liquidation window and an unfinished flatten are judged beside it: one that is newer than this order replaces it, an older one does not (13 §5c) |
| A limit exit of the owner's own still waited for its creation | It is not taken up again, because no order of it exists. CRITICAL `position.exit_not_closed` says so (13 §5c) |
| A flatten was accepted and is not finished | Its journaled command is read. In the same session of the contract the flatten stands again, under every policy: every order of the position is looked up first, then the ladder clears and decides anew. Nothing is sent again. A limit exit found working has replaced the flatten only when it was ordered after it; one ordered before it is cancelled. In a later session the flatten is dropped, with CRITICAL `position.exit_not_closed` (13 §5c) |
| A create was withdrawn and the engine stopped before the refusal record was durable | The order is UNKNOWN(`POSSIBLY_SENT`) and counts as executable, although nothing was sent. It follows the UNKNOWN protocol (04 §5) |
| Position flat but fees pending | Trade stays FLAT_PENDING_FINAL; fee timeout continues from the journaled flat time |
| HALTED when the app stopped | The platform comes back HALTED; protection and exits run, new exposure waits for the owner's Resume (REQ-SAF-002, 16 §7) |

## 7. What the owner sees at each stage

| Stage | UI | Alert |
|---|---|---|
| Decision suppressed | Trade Story → decision log and blocked-signal statistic, with the gate and the component that judged it | `strategy.suppressed` (info lane, throttled) |
| Entry submitted | Manual working orders row, shown as SENT until the venue acknowledges (REQ-UI-048) | `order.entry.submitted` |
| Partial fill | Qty shows `x6 (4/10)` | `order.entry.partial` |
| Protection working | 🛡 covered badge | `protection.working` |
| Shield action | Shield badge shows next rule and ETA | `shield.action` |
| Flat | Receipt PROVISIONAL in Portfolio | `trade.provisional` |
| Closed final | Receipt FINAL, wealth tracker updated | `trade.final` |
| Late correction | Receipt REVISED, revision 2, with diff | `trade.revised` |
