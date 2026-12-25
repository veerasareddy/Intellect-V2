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
| `legs[]` | `{contract, side, ratio}` signed quantities, e.g. `SELL 1 SPXW:SPX:20261112:5850:P`, `BUY 1 SPXW:SPX:20261112:5845:P` |
| `qty` | Number of spread units |
| `net_px` | Net credit (negative cost) or debit, on the combo tick grid |
| `width` | Strike distance of the widest vertical |
| `max_loss` | `(width − credit) × qty × mult` for credit structures; `debit × qty × mult` for debit structures |
| `exits` | take-profit %, stop-loss %, EOD close time, gamma shield minutes, breach shield settings |

## 3. Order handling (REQ-SPR-003)

| Venue | Native combo | Notes |
|---|---|---|
| IBKR | BAG order | Certified per structure in conformance tests (31) |
| tastytrade | Multi-leg order | Up to 4 legs; certified per structure (31) |

When the venue, account or instrument does not support the structure as one native order,
the plan is refused with `COMBO_UNSUPPORTED`. Intellect never legs into a spread one order at
a time. Pricing modes: natural, mid, aggressive (mid ± 1 tick). An unfilled combo is repriced
up to 3 times by 0.05 every `fill_timeout_s` (default 120 s), then cancelled. Each step that raises the
debit or lowers the credit is first judged by the RiskAuthority (30 §5, ADR-0042).

## 4. Exits (REQ-SPR-004)

| Exit | Default | Behaviour |
|---|---|---|
| Take-profit | 50% of max profit | Close combo when net close price ≤ credit × (1 − 50%) |
| Stop-loss | 100% of credit | Close combo when net close price ≥ credit × 2 |
| EOD close | Calendar close − 10 min (`spread.eod_close_offset_min`) | Close every open spread on its expiry day; an early close moves it (11 §1) |
| Gamma shield | 30 min before the contract's calendar close | Close when short strike is within the configured distance during the last 30 min |
| Breach shield | warn at 3 strikes, auto-close on breach | Underlying crosses the short strike |

For a debit structure the take-profit closes when the net rises by the share and the stop-loss when it falls by the share (a 100% stop triggers only at zero). A combo limit order at the natural price (every leg crossed) fills at once; one at or better than the mid MAY rest briefly as a working order; one worse than the mid waits until the market comes to it. A manual spread MAY be sized in the ticket from the dollars the owner is willing to lose: the engine shows the quantity that amount covers (the amount divided by the maximum loss per spread, rounded down, and never above `risk.max_qty_per_contract`, said so). The quantity the owner then sends is checked by the RiskAuthority against every rail and refused with a reason when it breaks one; it is never resized (REQ-RSK-007). The owner MAY change an open spread's take-profit and stop-loss percentages; the engine works out the trigger prices and the result at each, refuses a share that makes no sense (`INVALID_TAKE_PROFIT`, `INVALID_STOP_LOSS`), warns about a level above the width that could never trigger, and journals the change (`SpreadExitsChanged`) so the trade's ConfigReceipt shows it as an adjustment (ADR-0016). The owner MAY close a spread at a limit net price: the close combo waits as a working order until the market reaches it, its price can be changed (`SpreadPriceChanged`, refused with `INVALID_SPREAD_PRICE` outside 0…width) or cancelled, and a cancelled close returns the spread to OPEN with its exit rules running. A second close while one is working is refused (`SPREAD_ALREADY_CLOSING`).
All exits close the spread as a native combo. Spread exits are separate from single-leg
shields; spread legs never appear in the single-leg protection sweep.

## 5. Close-price validation (REQ-SPR-005)

`0 ≤ net_close_price ≤ width + tolerance` (tolerance = 2 ticks). A price outside the range
(V1 once recorded 436.00 on a 10-point spread) raises `INVALID_SPREAD_CLOSE_PRICE`, the plan
stays open, and P&L is not finalized.

## 6. Accounting (REQ-SPR-006)

Each leg execution posts its own ledger entry (short legs credit `POS` and debit `CASH`).
Spread P&L is the sum of per-leg realized P&L minus fees. A parent "spread price" is never
used to compute P&L. Credit structures report `return_on_risk_pct` (net ÷ defined risk at
entry) and `credit_captured_pct`; debit structures report `return_on_premium_pct` (09 §3).
Worked example (a manual spread of 13 units): credit 1.20, width 5, closed at 0.60, fees $33.80 →
net $746.20; defined risk (5.00 − 1.20) × 13 × 100 = $4,940 → return on risk 15.11%;
credit captured (1.20 − 0.60) ÷ 1.20 = 50%.

## 7. Leg exposure (REQ-SPR-007)

When leg filled quantities stop matching the ratio (venue reports a partial combo fill by
leg, or a leg is assigned), the plan enters LEG_EXPOSURE_ALERT. Changed 2026-11-13 (review H05,
decision D-16): exposure is never left unbounded while the owner is away.

| Time | Action | Who |
|---|---|---|
| At once | Cancel the combo remainder; block spread entries on the account; CRITICAL `spread.leg_exposure` on every channel showing each leg's quantity, repeated every 60 s until acknowledged | System |
| Within `spread.leg_exposure_owner_window_s` (60 s) | Owner chooses close combo, close the exposed leg, or hold (audited) | Owner |
| After the window, if a short leg is uncovered and auto-buyback is **authorized** for this venue and account (below) | Buy back each uncovered short leg through the stop ladder (LEG_MITIGATING), after the pre-order checks below. Risk-reducing only: it never opens a position, never sells a long leg, never legs into a new spread | System |
| After mitigation | Remaining long legs are held (loss limited to premium paid) as RESIDUAL_LONG until the owner decides | Owner |

This is the only automatic single-leg action on a spread leg, and it can only reduce risk.

**When a buyback step cannot go out (ADR-0041).** A step whose pre-order check fails is the state HELD of the
stop ladder with the check's reason, for example `QUOTE_NOT_QUALIFIED`; a wait for a quote is nothing
else. The step is tried again when the cause is gone, or after `ladder.round_pause_ms`, and every check
is made anew. When the buyback ladder ends with the leg still short, the plan returns to
LEG_EXPOSURE_ALERT and the alert repeats (T-FSM-310); the engine starts no second buyback by itself.

**Authorization (third review item 8, D-20).** Auto-buyback is a certified safety feature, off
by default. It can run on a venue and account only when all three hold:
1. The venue's conformance cells for single-leg buy-to-close, fresh position query and
   `replace_mode` are CERTIFIED with paper or sandbox evidence (the auto-buyback prerequisite
   cells of 31).
2. The owner has enabled it for that venue and account with a re-authenticated, audited
   command (`spread.leg_exposure_auto_buyback.{venue}.{account}`); enabling is refused with
   `CAPABILITY_NOT_CERTIFIED` while any prerequisite cell is not CERTIFIED.
3. The pre-order checks below pass for every rung.

Until then a LEG_EXPOSURE_ALERT cancels the combo remainder, blocks spread entries and keeps
alerting; it never sends a buy.

**Pre-order checks before every buyback rung (second review R10, REQ-SPR-013).** A buyback BUY
is sent only when all hold; otherwise nothing is sent and the reason is named:

| Check | Evidence | Refusal |
|---|---|---|
| The broker still shows the leg short | A position query observed **after** the last execution on the ExposureKey shows a negative quantity | `BUYBACK_SHORT_NOT_CONFIRMED` |
| Quantity cannot flip the position | Buy qty = min(broker short qty, the leg allocation's short qty) − Σ working buys on the key | `BUYBACK_WOULD_OPEN_LONG` |
| No other buy can fill on the key | No working or UNKNOWN buy on the ExposureKey beyond the one being repriced | `BUYBACK_COMPETING_ORDER` |
| Exact series | The order's ContractId equals the leg's (05 §1) | `CONTRACT_MAPPING_CONFLICT` |
| Executable price | Execution-qualified quote (REQ-MD-015); a rung without one waits for the next check rather than going to MKT | `QUOTE_NOT_QUALIFIED` |
| Account and capability | Venue READY and certified for the order type | `VENUE_NOT_READY` |

**The ladder for a buyback (ADR-0041).** The buyback uses the ladder of 13 §5 and §5b with the sides
turned: prices come from the ask, "sell" reads "buy", and the bound is the short quantity. Clearing,
holding and rounds are the same, so a further round starts only on terminal evidence for every
earlier buy on the key. One rule differs: a step without an execution-qualified quote waits, as the
table says, and never goes to the market order. The liquidation window (13 §5d) and the owner's
takeover (13 §5c) do not apply to a spread leg. When the owner cancels an order of the buyback, the
buyback ends. The order is followed until it is dead, and the plan returns to LEG_EXPOSURE_ALERT with
CRITICAL `spread.leg_exposure` (T-FSM-310).

When no safe order can be sent, the plan stays in LEG_EXPOSURE_ALERT, the CRITICAL alert repeats
every 60 s and names the failing check, and entries stay blocked. A short already closed outside
Intellect resolves the alert with no order (`R2-AUTO-SPREAD-OWNER-AWAY`).

**Broker netting.** A spread leg that would take the opposite side of a contract another trade
holds is refused with `OPPOSING_ALLOCATION_ON_CONTRACT` (REQ-A-025): the broker nets positions
per contract, so a spread's SELL leg on a contract held long would close the long instead of
opening a short.

## 8. Automated spread lane: not in V2.0 (D-05)

V2.0 has no scanner-driven and no time-driven spread entry. Every spread is entered by the owner,
from Quick spread or the MULTI ticket, and checked by the RiskAuthority (§10). An automated spread
lane needs an ADR, its own requirements and, like any strategy, the live approval of 16 §8.

## 9. Spread Desk separation (REQ-SPR-008, REQ-SPR-011, REQ-UI-009)

Spreads are a separate desk inside the same engine. They share the journal, the ledger, the
order path and the venue adapters. Everything else is separate.

| Concern | Single-leg | Spread Desk |
|---|---|---|
| Lifecycle owner | Trade cycle machine (08 §Trade cycle) | Spread plan machine (08 §Spread plan) |
| Exits | Protective target + Rapid/Day shield | Take-profit, stop-loss, EOD, gamma, breach — always as one combo |
| Protection sweep | Every open single-leg ExposureKey | Never sees a spread leg |
| Event topics (19) | `orders`, `positions`, `trades`, `receipts` | `spreads`, `spread_receipts` |
| Statistics query (19) | Single-leg statistics | Spread statistics |
| UI owner | Manual (ticket), Positions, Analytics, Trade Story | Spreads page (Manual offers V1's spread ticket) |

A spread leg that shares a contract (same side) with an open single-leg position is
attributed to its spread plan through its own allocation (`exposure_key`, `trade_id`,
`leg_id`), so neither desk counts the other's quantity (10 §7). Opposite sides on one contract
are refused (§7).

## 10. Quantity and wealth (REQ-SPR-010, REQ-WM-008)

| Origin | Quantity | Wealth plan that receives the P&L |
|---|---|---|
| Manual spread | Owner-entered; checked against the rails, never resized (REQ-RSK-007) and never changed by a plan | Plan chosen in the ticket, default the active plan; "none" is allowed, and then nothing is posted to wealth. Nothing is posted either while that plan's book is not opened in the environment, and the ticket says so (15 §2) |

`max_loss_per_unit` is `(width − credit) × multiplier` for credit structures and
`debit × multiplier` for debit structures, computed on the live combo price at preflight
(REQ-SPR-002). The RiskAuthority checks the entered quantity against the rails with it (30 §4,
§6), and the ticket shows it beside the per-trade risk budget,
`risk_capital × risk.per_trade_risk_pct`, as information. A rail that fails refuses the order;
the quantity is never changed. The preflight token is bound to the combo's quote, so a quote that
moved makes the owner confirm again (REQ-API-006). The wealth plan is never an input to any check of
a spread (REQ-WM-015): the ticket shows the plan's free capital as information (30 §6). The spread's
maximum loss counts as in use for the chosen plan, so it leaves less for that plan's automated entries
(30 §5).

Worked example (risk capital $40,000, risk fraction 1%, so a risk budget of $400): the owner
enters 1 SPX 5-wide put credit spread at 1.20 credit → max loss per unit
(5.00 − 1.20) × 100 = $380, shown against the $400 budget. Closed at 0.60 → net P&L
(1.20 − 0.60) × 1 × 100 = $60 minus fees, posted once to the chosen plan as TRADE_PNL with
structure SPREAD.
