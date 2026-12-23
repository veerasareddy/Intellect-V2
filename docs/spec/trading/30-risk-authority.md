# 30 — Risk authority

One component decides how much may be risked on a new position: the RiskAuthority, in
`trading::risk`, on the trading-core thread (ADR-0029, ADR-0024, REQ-A-010). Nothing else sizes,
applies a rail, reserves risk or approves an entry. It never gates an exit (REQ-SAF-004).

## 1. The three records (REQ-RSK-001)

| Record | Made by | Holds | Cannot hold |
|---|---|---|---|
| `TradeProposal` | Signal pipeline (pure, 12 §5) | `decision_id`, strategy id and version, scanner id and version, config version, ContractId, direction, entry terms (limit basis and price, timeout), exit terms (shield, target with its source), market snapshot | Any quantity or risk claim |
| `ApprovedIntent` | RiskAuthority | The proposal, unchanged; quantity; `risk_capital`, risk fraction and `loss_per_unit` used; every rail with the value it compared; the reservation; `expires_at` | A term that differs from the proposal |
| Order | AccountAuthority | The intent, unchanged; OrderId and NativeOrderIdentity | A changed contract, side, quantity, price or exit term |

All three are immutable and journaled. An `ApprovedIntent` can be constructed only in
`trading::risk`; the account's entry function accepts nothing else (06 L12). An intent whose terms
differ from its proposal is refused with `INTENT_TERMS_CHANGED`.

A manual order makes the same three records: the UI command is the proposal, with the owner's
quantity in it (§6).

## 2. Order of judgement (REQ-SIG-006)

```
signal pipeline : session and window → cooling → strategy conditions → strike selection → VOG
                  → TradeProposal                                   (12 §5)
trading core    : plan version ACTIVE? (REQ-STU-007) → live approval? (16 §8, else Dry Run)
RiskAuthority   : size (§3) → bounds (§4) → rails (§4) → reserve (§5)
                  → ApprovedIntent
AccountAuthority: mode and route → quote qualified → price band → venue ready and capable
                  → intent unexpired, reservation held                (REQ-API-009)
                  → order → durable record → venue
```

Each gate records PASS, FAIL or SKIP with its values and the component that judged it, in one
Decision record. A FAIL at any gate ends the Decision with a named reason; nothing is retried
with looser values (REQ-SIG-018).

## 3. Sizing (REQ-RSK-002, REQ-RSK-003)

```
risk_capital  = min(account equity, risk.capital_cap)        capital_cap unset → account equity
risk_fraction = min(risk.per_trade_risk_pct, the strategy's own fraction if it sets a lower one)
risk_budget   = floor_cents(risk_capital × risk_fraction)
loss_per_unit = entry_limit × multiplier × stop_fraction     long option
              = max_loss_per_unit                            spread (14 §10)
qty           = floor(risk_budget ÷ loss_per_unit)
```

| Term | Definition |
|---|---|
| Account equity | The execution account's net liquidation value from the broker's last account summary, less every loss realized on that account since that summary (below). Accepted only while the summary is no older than `venue.{venue}.account_summary_max_age_s` and the account is not RECONCILING. In the paper environment it is the paper account's value; for the SimBroker DRY book it is the equity of the account the trade would have used |
| `stop_fraction` | The shield's hard-stop fraction resolved for the trade (13 §4), or 1.0 when `risk.size_on_full_premium` is on. A long option can gap through its stop; sizing on the full premium is the conservative choice and the shipped default |
| `max_loss_per_unit` | Credit spread: (width − credit) × multiplier. Debit spread: debit × multiplier (REQ-SPR-002, 14 §10) |
| Rounding | Down, always. There is no rounding mode |
| Below one contract | The Decision ends NO_TRADE with `SIZE_BELOW_ONE_CONTRACT` and its evidence (budget, loss per unit). This is a correct outcome |
| Price moved | If the order price moves more than one tick after sizing, the intent is void and the proposal is sized again |

All arithmetic is integer micro-dollars (REQ-A-016).

**Between two summaries (REQ-RSK-005).** A broker refreshes its account summary at its own pace.
IBKR is documented to refresh about every three minutes; this is to be verified in M1b
(T-CONF-031). The age limit is therefore set per venue, and equity between two summaries is
defined, not guessed:

| Case | Rule |
|---|---|
| A loss is realized after the last summary | The RiskAuthority subtracts it from the summary's value at once, fees included. "After" is judged by the summary's own time when the venue reports one, otherwise by the time it was received |
| A gain is realized after the last summary | Nothing is added. Equity rises only when a newer summary says so |
| Open positions and working entries | Not subtracted here: they are already counted by the committed-risk check (§5) |
| The summary is older than its venue's limit | New entries on that account are blocked with `BROKER_SUMMARY_STALE` (16 §7). Exits and protection are never blocked |

Between two summaries the equity used for sizing can only be at or below the broker's figure.

**Worked example.** Account equity $5,000, `risk.per_trade_risk_pct` 1.0, full-premium sizing on.
Budget $50. SPX option at 4.00: loss per unit $400 → quantity 0 → NO_TRADE,
`SIZE_BELOW_ONE_CONTRACT`. SPY option at 0.45: loss per unit $45 → quantity 1, cost $45. With
full-premium sizing off and a Rapid Shield hard stop of 0.20, the SPY option at 1.20 has a loss
per unit of $24 → quantity 2, cost $240, inside the 20% cost bound ($1,000).

The three defaults (`risk.per_trade_risk_pct`, `risk.max_position_cost_pct`,
`risk.size_on_full_premium`) are the owner's to set (D-41). No value is ever chosen to reach a
wealth-plan target.

## 4. Bounds and rails (REQ-RSK-004, REQ-SIG-012)

An approved quantity satisfies all of these, or the entry is refused with the named reason. A
rail refuses; it never reduces a quantity silently.

| Check | Rule | Refusal |
|---|---|---|
| Risk budget | `qty × loss_per_unit ≤ risk_budget` | `RISK_BUDGET_EXCEEDED` |
| Position cost | `qty × entry_limit × multiplier ≤ risk.max_position_cost_pct × risk_capital` | `POSITION_COST_EXCEEDED` |
| Buying power | Cost plus committed reservations ≤ the broker's buying power | `INSUFFICIENT_BUYING_POWER` |
| Committed risk | `risk_capital − Σ committed risk − this reservation ≥ 0` (§5) | `RISK_BUDGET_EXCEEDED` |
| Max daily loss | Realized plus open loss today against the limit | `RISK_DAILY_LOSS` |
| Max open positions | Single-leg positions only; spreads have their own count (REQ-SPR-008) | `RISK_MAX_POSITIONS` |
| Max per-contract quantity | Against the configured cap | `RISK_MAX_QTY` |
| Max orders per second | Against the configured rate | `RISK_ORDER_RATE` |
| Fat-finger band | Limit price against the NBBO | `RISK_FAT_FINGER` |
| Kill switch, safety state | 16 §7 | The block's reason |

For an automated entry the sizing of §3 already satisfies the first row; the rest can still
refuse it.

## 5. Reservation and conservation (REQ-RSK-005)

| Step | Record | Rule |
|---|---|---|
| Reserve | Inside `OrderCreated`: `reservation{amount}` | Amount = worst-case loss of the order: premium × qty × multiplier for a long option (the full premium, whatever the stop), `max_loss` for a spread |
| Release | `RiskReservationReleased` | Only when the order is terminal with evidence. Never on a timeout; an UNKNOWN order keeps its reservation (L17) |
| Refused before send | `RiskReservationReleased` | An order that was created and then refused locally before anything was written to the venue (a rail, a safety state, a void or expired intent) ends NOT_SENT (08 §Order, T-FSM-233). The refusal record is the evidence, and the reservation is released in full |
| Fill | — | The filled part of a reservation becomes the committed risk of the open allocation |
| Boot | — | Committed risk is rebuilt from allocations, reservations and watches in the journal. No approval until every venue is past SYNCING and its summary is fresh |

```
committed_risk = Σ worst-case loss of open allocations
                 (long option: cost of open lots; spread: max_loss of open units)
               + Σ held reservations of working entry orders
               + Σ worst-case risk of UNKNOWN and UNKNOWN_OWNER_ACKNOWLEDGED orders
               + Σ risk held by late-fill watches
invariant      : risk_capital − committed_risk ≥ 0 at every approval
```

Committed risk falls only when its cause ends with evidence. The invariant
`risk_committed_over_capital` (20) reports any breach; a breach blocks all entries.

## 6. Manual orders (REQ-RSK-007)

The owner chooses the quantity. The RiskAuthority checks it against every row of §4 except the
first (the per-trade risk budget is a sizing rule for automated entries and is shown in the
ticket as information). A broken rail refuses the order with its reason; the quantity is never
changed. Preflight (19) runs the same checks and shows each one before the owner confirms.

## 7. No escalation (REQ-RSK-008, REQ-WM-015)

- No risk setting rises by itself. Size does not grow after a loss, after a win, to recover a
  drawdown or to reach a plan week.
- Raising `risk.per_trade_risk_pct`, `risk.max_position_cost_pct`, `risk.capital_cap` or a rail
  is an owner command with re-authentication, recorded with the old and new value.
- No trade is forced or hurried. A session with no qualifying setup ends with no trade.
- The wealth tracker (15) is not an input here. `trading::risk` does not import `trading::wealth`
  (06 L19).

## 8. Tests

| Test | Proves |
|---|---|
| T-RSK-001 | An intent whose terms differ from its proposal is refused; the account cannot be called without an `ApprovedIntent` (compile-fail test) |
| T-RSK-002 | Property: for every capital, fraction, price, multiplier and stop, `qty × loss_per_unit ≤ risk_budget` |
| T-RSK-003 | Property: rounding is down; a result below one contract is NO_TRADE; a one-tick move voids the intent |
| T-RSK-004 | Property: cost never exceeds the cost bound or buying power; each refusal carries its evidence |
| T-RSK-005 | Replay of a losing streak: committed risk never exceeds risk capital; reservations survive a restart; nothing is released on a timeout |
| T-RSK-006 | An expired intent is refused; the account cannot alter a term |
| T-RSK-007 | A manual quantity that breaks a rail is refused, never resized |
| T-RSK-008 | After any sequence of wins and losses the risk settings are unchanged; a limit rises only by the re-authenticated command |
