# 14 — Spreads

## 1. Structures (REQ-SPR-001)

| Structure | Legs | Default enabled | Net |
|---|---|---|---|
| Credit spread (vertical) | Sell 1 near, buy 1 far, same right | yes | Credit |
| Debit spread (vertical) | Buy 1 near, sell 1 far, same right | yes | Debit |
| Iron condor | Put credit spread + call credit spread | yes | Credit |
| Straddle | Buy 1 call + 1 put, same strike | no | Debit |
| Strangle | Buy 1 OTM call + 1 OTM put | no | Debit |

## 2. Plan model (REQ-SPR-002)

| Field | Meaning |
|---|---|
| `legs[]` | `{contract, side, ratio}` signed quantities, e.g. `SELL 1 SPX:20261112:5850:P`, `BUY 1 SPX:20261112:5845:P` |
| `qty` | Number of spread units |
| `net_px` | Net credit (negative cost) or debit, on the combo tick grid |
| `width` | Strike distance of the widest vertical |
| `max_loss` | `(width − credit) × qty × mult` for credit structures; `debit × qty × mult` for debit structures |
| `exits` | take-profit %, stop-loss %, EOD close time, gamma shield minutes, breach shield settings |

## 3. Order handling (REQ-SPR-003)

| Venue | Native combo | Notes |
|---|---|---|
| IBKR | BAG order | Certified per structure in conformance tests |
| Tastytrade | Multi-leg order | Up to 4 legs |
| Schwab | Multi-leg order (`orderStrategyType` with `complexOrderStrategyType`) | |
| Tradier | `class=multileg` | |

When the venue, account or instrument does not support the structure as one native order,
the plan is refused with `COMBO_UNSUPPORTED`. Intellect never legs into a spread one order at
a time. Pricing modes: natural, mid, aggressive (mid ± 1 tick). An unfilled combo is repriced
up to 3 times by 0.05 every `fill_timeout_s` (default 120 s), then cancelled.

## 4. Exits (REQ-SPR-004)

| Exit | Default | Behaviour |
|---|---|---|
| Take-profit | 50% of max profit | Close combo when net close price ≤ credit × (1 − 50%) |
| Stop-loss | 100% of credit | Close combo when net close price ≥ credit × 2 |
| EOD close | 15:50 ET | Close every open spread on 0DTE |
| Gamma shield | 30 min before close | Close when short strike is within the configured distance during the last 30 min |
| Breach shield | warn at 3 strikes, auto-close on breach | Underlying crosses the short strike |

All exits close the spread as a native combo. Spread exits are separate from single-leg
shields; spread legs never appear in the single-leg protection sweep.

## 5. Close-price validation (REQ-SPR-005)

`0 ≤ net_close_price ≤ width + tolerance` (tolerance = 2 ticks). A price outside the range
(V1 once recorded 436.00 on a 10-point spread) raises `INVALID_SPREAD_CLOSE_PRICE`, the plan
stays open, and P&L is not finalized.

## 6. Accounting (REQ-SPR-006)

Each leg execution posts its own ledger entry (short legs credit `POS` and debit `CASH`).
Spread P&L is the sum of per-leg realized P&L minus fees. A parent "spread price" is never
used to compute P&L.

## 7. Leg exposure (REQ-SPR-007)

When leg filled quantities stop matching the ratio (venue reports a partial combo fill by
leg, or a leg is assigned), the plan enters LEG_EXPOSURE_ALERT. A CRITICAL alert shows each
leg's quantity. The owner chooses: close the combo at market, close the exposed leg, or hold.
The system does not act alone.

## 8. Automated spread lane (decision D-05)

The scanner or time-based spread entry lane (VIX pause above 35, entry window 09:45–15:30,
max concurrent 5, daily loss limit $2,000, default delta 0.30, width 5, wealth plan WM235K or
fixed capital) is specified here and in 18-config-manifest. Whether it ships in V2.0 or
V2.1 is decision D-05; manual spreads ship in V2.0 either way.

## 9. Spread Desk separation (REQ-SPR-008, REQ-SPR-011, REQ-UI-009)

Spreads are a separate desk inside the same engine. They share the journal, the ledger, the
order path and the venue adapters. Everything else is separate.

| Concern | Single-leg | Spread Desk |
|---|---|---|
| Lifecycle owner | Trade FSM (08 §2) | Spread plan FSM (08 §7) |
| Exits | Protective target + Rapid/Day shield | Take-profit, stop-loss, EOD, gamma, breach — always as one combo |
| Protection sweep | Every open single-leg ExposureKey | Never sees a spread leg |
| Live topics | `orders`, `positions`, `trades`, `receipts` | `spreads`, `spread_receipts` |
| Statistics | `GET /v1/stats/single` | `GET /v1/stats/spreads` |
| UI owner | Manual, Positions, Trade Logs, Tracking | Spread Manager only |

A spread leg that shares a contract with an open single-leg position is still attributed to
its spread plan by `(venue, account, trade_id, ContractId)`, so neither desk counts the other's
quantity (single-authority laws, cumulative exposure).

## 10. Sizing and wealth (REQ-SPR-009, REQ-SPR-010, REQ-WM-008)

| Origin | Quantity | Wealth plan that receives P&L |
|---|---|---|
| Automated spread lane | `floor(plan sizing capital × wealth.allocation_pct ÷ max_loss_per_unit)`, rounded by `wealth.rounding_mode`, capped by `wealth.max_contracts_cap` when non-zero | The plan named in `spread.auto_lane.wealth_plan` |
| Manual spread | Owner-entered | Plan chosen in the ticket, default the active plan |

`max_loss_per_unit` is `(width − credit) × multiplier` for credit structures and
`debit × multiplier` for debit structures, computed on the live combo price at sizing time.
When the combo price moves by more than one tick before the order is sent, the lane asks the
wealth model again (single-authority laws §11). Quantity 0 suppresses the entry with
`UNAFFORDABLE_PREMIUM`.

Worked example (WM235K, sizing capital $5,000, allocation 100%): SPX 5-wide put credit spread
at 1.20 credit → max loss per unit (5.00 − 1.20) × 100 = $380 → qty floor(5,000 ÷ 380) = 13.
Closed at 0.60 → net P&L (1.20 − 0.60) × 13 × 100 = $780 minus fees, posted once to WM235K as
TRADE_PNL with structure SPREAD.
