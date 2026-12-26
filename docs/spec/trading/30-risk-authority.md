# 30 — Risk authority

One component decides how much may be risked on a new position: the RiskAuthority, in
`trading::risk`, on the trading-core thread (ADR-0029, ADR-0024, ADR-0042, REQ-A-010). Nothing else
sizes, applies a rail, reserves risk or approves an entry. It never gates an exit (REQ-SAF-004).
The stage a wealth plan has reached is an upper bound of an automated entry's size: it can lower a
quantity and never raise one (§3a).

## 1. The three records (REQ-RSK-001)

| Record | Made by | Holds | Cannot hold |
|---|---|---|---|
| `TradeProposal` | Signal pipeline (pure, 12 §5) | `decision_id`, strategy id and version, scanner id and version, config version, ContractId, direction, entry terms (limit basis and price, timeout), exit terms (shield, target with its source), market snapshot | Any quantity or risk claim |
| `ApprovedIntent` | RiskAuthority | The proposal, unchanged; quantity; `risk_capital`, risk fraction and `loss_per_unit` used; every rail with the value it compared; the trade's wealth plan; for an automated entry the values of the plan step (§3a): environment, week in use, milestone, stage capital, what of it was in use, `qty_risk`, `qty_plan` and which one decided, or "plan not connected" or "no plan read"; the reservation; `expires_at` | A term that differs from the proposal |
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
RiskAuthority   : size (§3) → bounds (§4) → rails (§4)
                  → plan step (§3a, automated entries only) → reserve (§5)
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
qty_risk      = floor(risk_budget ÷ loss_per_unit)
```

`qty_risk` is the quantity the risk settings give. The approved quantity is never above it (§3a).

| Term | Definition |
|---|---|
| Account equity | The execution account's net liquidation value from the broker's last account summary, less every loss realized on that account since that summary (below). Accepted only while the summary is no older than `venue.{venue}.account_summary_max_age_s` and the account is not RECONCILING. In the paper environment it is the paper account's value; for the SimBroker DRY book it is the equity of the account the trade would have used. In a simulated run (33 §4, §5) it is the starting capital of the run plus the net results realized in it, which the SimBroker reports as the account summary after each of them; that summary does not age. An engine that has neither a linked account in the environment in force nor a run has no equity: every entry is refused with `NO_EQUITY`, a manual one too, because §4 judges it against the same capital; and no figure is assumed (ADR-0045) |
| `stop_fraction` | The shield's hard-stop fraction resolved for the trade (13 §4), or 1.0 when `risk.size_on_full_premium` is on. A long option can gap through its stop; sizing on the full premium is the conservative choice and the shipped default |
| `max_loss_per_unit` | Credit spread: (width − credit) × multiplier. Debit spread: debit × multiplier (REQ-SPR-002, 14 §10) |
| Rounding | Down, always. There is no rounding mode |
| Below one contract | The Decision ends NO_TRADE with `SIZE_BELOW_ONE_CONTRACT` and its evidence (budget, loss per unit). This is a correct outcome. In a played session (33 §5) the evidence also names the smallest risk capital with which this section and the cost bound of §4 would have given one contract at the settings in force. The RiskAuthority works it out; it is "—" when `risk.capital_cap` lies below it, and when no capital gives a contract that may also be paid for (ADR-0056). It informs after the fact and fills no field (ADR-0045) |
| Price moved | If the order price moves more than one tick after sizing, the intent is void and the proposal is sized again |

All arithmetic is integer micro-dollars (REQ-A-016). A loss per unit that does not come out even is rounded up (ADR-0056).

**The capital of a Dry Run trade (ADR-0056).** The simulator holds one account for each linked broker account of the
environment in force. A Dry Run entry goes to the one that stands for the account the trade would have used. So the
trade's own account says whose capital it is sized with, and no field is added. Its capital is the equity of that broker account,
under the same cap, and never the sum of several. In a simulated run the simulator has one account with the capital of the run.

**Between two summaries (REQ-RSK-005).** A broker refreshes its account summary at its own pace.
IBKR is documented to refresh about every three minutes; this is to be verified in M1b
(T-CONF-031). The age limit is therefore set per venue, and equity between two summaries is
defined, not guessed:

| Case | Rule |
|---|---|
| A loss is realized after the last summary | The RiskAuthority subtracts it from the summary's value at once, fees included. "After" is judged by the summary's own time when the venue reports one, otherwise by the time it was received. A loss of the same moment counts as after (ADR-0056) |
| A result after the last summary that nobody knows yet | There is no equity, and no entry is approved (ADR-0056) |
| A gain is realized after the last summary | Nothing is added. Equity rises only when a newer summary says so |
| Open positions and working entries | Not subtracted here: they are already counted by the committed-risk check (§5) |
| The summary is older than its venue's limit | New entries on that account are blocked with `BROKER_SUMMARY_STALE` (16 §7). Exits and protection are never blocked |
| The venue corrects an execution of the account, takes one back, or first reports one as a correction | The same block, on the account and on the simulated account that stands for it, until a summary comes that is later than the report of the correction. "Later" is judged as in the first row. An adapter asks for the summary anew after a correction, and only that answer counts (ADR-0057) |

Between two summaries the equity used for sizing can only be at or below the broker's figure. The lowest value since the last
summary counts, also when a loss is corrected afterwards; only a summary with a later time raises it, judged as in the first row, so an old one that arrives late raises nothing. The buying power (§4) follows the same
figure. This value is kept beside the summary and has no record. After a restart there is neither, so there is no equity and no new
entry until the broker reports again (ADR-0056). A summary from before the start does not count, and when the clock is set back a new
summary counts as older. **Known limit (ADR-0057):** a summary without a time of its own that was made before a correction and arrives after it ends the block.

**Worked example.** Account equity $5,000, `risk.per_trade_risk_pct` 1.0, full-premium sizing on.
Budget $50. SPX option at 4.00: loss per unit $400 → quantity 0 → NO_TRADE,
`SIZE_BELOW_ONE_CONTRACT`. SPY option at 0.45: loss per unit $45 → quantity 1, cost $45. With
full-premium sizing off and a Rapid Shield hard stop of 0.20, the SPY option at 1.20 has a loss
per unit of $24 → quantity 2, cost $240, inside the 20% cost bound ($1,000).

The three defaults (`risk.per_trade_risk_pct`, `risk.max_position_cost_pct`,
`risk.size_on_full_premium`) are the owner's to set (D-41). No value is ever chosen to reach a
wealth-plan target.

## 3a. The plan step: the stage bounds the size (REQ-RSK-002, REQ-WM-015, ADR-0042)

This is the last step before the reservation, for automated entries only. §3 sizes the entry, and
§4 judges every bound and rail on `qty_risk`. An entry that is refused there is refused, whatever
the plan says. Only then:

```
free_plan_capital = stage_capital − in use, never below zero
qty_plan          = floor(free_plan_capital ÷ (entry_limit × multiplier))
qty               = min(qty_risk, qty_plan)
```

| Term | Definition |
|---|---|
| The plan of the trade | The lane's `wealth_plan` in force at the entry decision (18). It is fixed there and stored in the order record and on the trade (REQ-SIG-004, 10 §3) |
| `stage_capital` | The capital of the stage the plan's book has reached in this environment, after the losses not posted yet (15 §2). It comes as one value with the week and the milestone behind it. The trading core computes it from its own state at that moment; it is never read from a projection table |
| `in use` | The committed risk of the plan's trades (§5) |
| Rounding | Down, always. There is no sizing credit and no floor credit |
| Below one contract | The Decision ends NO_TRADE with `SIZE_BELOW_ONE_CONTRACT`. Its evidence names `qty_risk`, `qty_plan` and which one decided. When §3 alone gives less than one contract, the plan is not asked: `qty_plan` is recorded as "not judged" and the risk settings decided |
| Reservation | For `qty` (§5) |
| Price moved | A void intent is sized again from §3 on, this step included |

**The stage is unknown.** The Decision ends NO_TRADE with `PLAN_CAPITAL_UNKNOWN` and its cause. No
size is guessed. The scope of the block is in 16 §7.

| Cause in the evidence | When |
|---|---|
| `BOOK_NOT_OPENED` | The plan has no opened book in this environment (15 §6) |
| `LADDER_MISSING`, `LADDER_CHECK_FAILED` | The plan's ladder is missing, or it failed its check (15 §1) |
| `WEALTH_DRIFT` | `wealth_drift` of this book is not zero (15 §7) |
| `NOT_CONNECTED` | A live automated entry in a build that has no plan step yet (below) |

A completed plan is not unknown: the row of its last week stays in use (15 §2).

**Before the plan is connected.** The plan step is built with the task list that first writes a
wealth posting, M6 at the latest (27). Until then an automated entry on the simulator or on a paper
account is sized by §3 and §4 alone, and its Decision says "plan not connected". A live automated
entry is refused with `PLAN_CAPITAL_UNKNOWN`. "Not connected" is a property of the build and no stored
state: a build without the plan step says so at every automated entry, and a build with it judges every
one. The state ends with the first build that has the step. A rollback to the build before it (25 §5)
brings it back, and a live entry is refused there as before. In a build that has the step an automated
entry ends NO_TRADE with the cause `BOOK_NOT_OPENED`, on paper too, until the owner has opened the book
(15 §6). Earlier paper results are not carried into it (15 §2).

**Dry Run and backtests.** A Dry Run entry uses the stage of its environment's book, which DRY trades
never move (REQ-WM-005). A backtest reads no plan and is sized by §3 and §4 alone (33 §4).
A backtest, a preview and the session player say "no plan read".

**What a stage is worth.** Plan WM235K, amounts in US dollars, computed from the ladder file:

| Case | Book capital | Week in use | Held | Traded part | Stage capital |
|---|---|---|---|---|---|
| Opened | 5,000 | 1 | 0 | 5,000 | 5,000 (TradeStart) |
| A gain of 1,200 | 6,200 | 1 | 0 | 6,200 | 6,150 (T1) |
| Then a loss of 700 | 5,500 | 1 | 0 | 5,500 | 5,000 (TradeStart) |
| Below the seed | 4,500 | 1 | 0 | 4,500 | 4,500 |
| Week 1 completes | 9,305 | 2 | 3,475 | 5,830 | 5,225 (T1) |
| The planned withdrawal of 1,582 | 7,723 | 2 | 3,475 | 4,248 | 4,248 (TradeStart) |
| Then a loss of 1 | 7,722 | 2 | 3,475 | 4,247 | 4,247 |

**What it does to a size.** Full-premium sizing on, nothing open, book just opened:

| Account equity | Option | `risk.per_trade_risk_pct` | Stage capital | `qty_risk` | `qty_plan` | Quantity | Capital used |
|---|---|---|---|---|---|---|---|
| $5,000 | SPY at 0.45 | 1.0, the proposed value | $5,000 | 1 | 111 | 1 | $45, 0.9% of the stage |
| $5,000 | SPY at 0.45 | 5.0, the highest value 18 allows | $5,000 | 5 | 111 | 5 | $225, 4.5% of the stage |
| $200,000 | SPX at 4.00 | 5.0 | $5,000 | 25 | 12 | 12 | $4,800, 96% of the stage |

- The plan decides only when the free plan capital is below the risk budget divided by
  `stop_fraction`: an account much larger than the plan, a low stage, or a stage that is mostly in
  use. In the first two rows it changes no size.
- Where the plan decides, a stage reached after a win raises the size of the next trade
  (5,000 → 6,150 is +23%), never above the risk settings.
- The values in these tables show the arithmetic. None of them is a recommendation, and no stage is
  expected to be reached.

## 4. Bounds and rails (REQ-RSK-004, REQ-SIG-012)

An approved quantity satisfies all of these, or the entry is refused with the named reason. A
rail refuses; it never reduces a quantity silently. For an automated entry `qty` in this table is
`qty_risk`, and "this reservation" is the one `qty_risk` would need: every row is judged before the
plan step, so a plan never lets an entry pass that the risk settings alone would refuse. The approved
quantity is `qty_risk` or less, so it satisfies every row too.

| Check | Rule | Refusal |
|---|---|---|
| Risk budget | `qty × loss_per_unit ≤ risk_budget` | `RISK_BUDGET_EXCEEDED` |
| Position cost | `qty × entry_limit × multiplier ≤ risk.max_position_cost_pct × risk_capital` | `POSITION_COST_EXCEEDED` |
| Buying power | Cost plus committed reservations, plus what was bought since the last summary (ADR-0056), ≤ the broker's buying power | `INSUFFICIENT_BUYING_POWER` |
| Committed risk | `risk_capital − Σ committed risk − this reservation ≥ 0`, for the account and book of the entry (§5) | `RISK_BUDGET_EXCEEDED` |
| Max daily loss | The loss counted today is below the limit (below this table) | `RISK_DAILY_LOSS` |
| Max open positions | Single-leg positions only; spreads have their own count (REQ-SPR-008) | `RISK_MAX_POSITIONS` |
| Open trades of the strategy | Automated entries only: the trades of this strategy that count, and this one, ≤ its `max_concurrent` (12 §4; below this table, ADR-0056) | `STRATEGY_TRADES_FULL` |
| Max per-contract quantity | Against the configured cap | `RISK_MAX_QTY` |
| Max orders per second | Against the configured rate | `RISK_ORDER_RATE` |
| Fat-finger band | Limit price against the NBBO | `RISK_FAT_FINGER` |
| Kill switch, safety state | 16 §7; the block of a wealth plan is judged in §3a | The block's reason |

For an automated entry the sizing of §3 already satisfies the first row; the rest can still
refuse it.

**How the limits are read (ADR-0056).**
- **Whose trades count.** For open positions, quantity per contract and orders per second: those of all accounts of one
  environment together. Live, paper and Dry Run are counted each by itself, as with the owner's daily loss.
- **What counts.** Open positions: each trade that holds something or has an entry that can still fill, and this entry.
  Quantity per contract: what is held, what can still fill, and this entry. Orders per second: every new order of the last
  second, an exit too, and this entry; but an exit never waits for this row (REQ-SIG-012).
- **Open trades of a strategy.** They count for one StrategyId over all its versions, in the scope of the first point: the
  same environment and the same book, so live, paper and Dry Run each by itself. A trade counts while it holds something or
  has an entry that can still fill. So an entry that is approved and not sent, one that works and one whose fate is unknown
  count too. A trade that is flat and waits only for its fees does not count. A trade and the continuation that a late fill
  opened (09 §3) count once. A trade that the owner has taken over goes on counting. A manual trade belongs to no strategy
  and does not count. The value in force at that moment is the limit; a lower one closes nothing and cancels nothing.
- **At the limit.** An entry that brings the figure exactly to the limit is allowed, as the "≤" and the "max" of the table say. The daily loss is the one
  exception: there the limit itself refuses (below).
- **The fat-finger band** is measured from the middle of bid and ask. When one of the two is missing, the entry is
  refused.
- **A setting that takes effect at that moment.** While a changed setting is being put into force, no entry is judged with
  the old value or the new one. It is refused with `SETTING_TAKES_EFFECT` and can be asked again at once.

**The loss counted today (ADR-0046).** The RiskAuthority computes it from the state of the trading core,
at every entry it judges. "Today" is the calendar date in `America/New_York`.

```
open_loss     = max(0, cost and entry fees of the quantity still open − its value now),
                for each open position by itself
counted_today = max(0, Σ open_loss − Σ realized result of today's closing fills)
```

- **Realized result.** Every closing fill of today counts at once, a gain and a loss alike, with its own
  fees and its share of the entry fees. It does not wait for a FINAL receipt. A fee that is not reported
  yet is taken from the fee schedule of the venue. An expiry, an exercise, an assignment and a cash
  settlement (09 §5a) count as closing fills.
- **The day of a result is the day of its event,** whenever the report comes: the date of the fill, or the
  expiry date for the four outcomes of 09 §5a. A correction belongs to the day of what it corrects. So a
  report that comes overnight or the next morning belongs to the day before and takes nothing from the new
  day.
- **Open positions.** Each one counts, whatever its origin. An open gain counts as zero, so it never makes
  room for an entry. A long option is valued by the price sources of the hard stop (13 §4). With no price
  at all its whole cost counts as lost; a spread counts its `max_loss` then. Delivered stock, long or short,
  is valued at the underlying's last price; without one, entries are refused. A position that waits for its
  settlement has no price: it counts so on its expiry date and no longer after it. Its committed risk stays
  until the settlement is recorded (§5).
- **Two limits,** each with the sums over its own scope. `risk.max_daily_loss_owner` holds over all accounts
  of one environment, and `risk.max_daily_loss_account` for one account, where 0 means off. The Dry Run
  book is counted apart, against the same limits; real and simulated results never offset each other.
- **At the limit** an entry is refused, not only above it. The rail is judged anew at each entry and
  latches nothing. It blocks entries and added exposure only: no exit, cancel or protection waits for it
  (REQ-SIG-012). The owner's limit has no "off": at 0 every entry is refused.
- **On the contract.** `EVENT topic.risk` (19 §5) publishes this figure with its limit beside it. No
  screen works it out.

## 5. Reservation and conservation (REQ-RSK-005)

| Step | Record | Rule |
|---|---|---|
| Reserve | Inside `OrderCreated`: `reservation{amount}`, beside the trade's wealth plan | For the approved quantity. Amount = worst-case loss of the order: premium × qty × multiplier for a long option (the full premium, whatever the stop), `max_loss` for a spread |
| Release | `RiskReservationReleased` | Only when the order is terminal with evidence. Never on a timeout; an UNKNOWN order keeps its reservation (L17) |
| Refused before send | `RiskReservationReleased` | An order that was created and then refused locally before anything was written to the venue (a rail, a safety state, a void or expired intent), or withdrawn by the trading core because its record did not become durable in time (10 §2), ends NOT_SENT (08 §Order, T-FSM-233). Only a create ends so: a withdrawn cancel or change releases nothing. The refusal record is the evidence, and the reservation is released in full |
| An order that comes back after its end (ADR-0041) | `OrderAcked` or `ExecutionConfirmed` | Its end was wrong (08 T-FSM-312, T-FSM-367). It holds its reservation again at once, for what can still fill, also when that takes committed risk above the capital: the invariant below then blocks entries. The engine cancels the order |
| The venue shows more contracts than the order counts, or a correction takes its end back (ADR-0051) | `OrderAcked` or `OrderUnknown` | The reservation rises for those contracts, at the approved amount for each, also when that takes committed risk above the capital: the invariant below then blocks entries (08 §Order, T-FSM-362) |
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

**One budget per account and per book (ADR-0046).** Both sides of the invariant belong to one account (venue,
environment and number) and, in it, to one book: the real one or the Dry Run book. The risk of one account
is never carried by the capital of another, and simulated risk never uses real capital or the reverse. So
`risk.capital_cap` limits each account by itself: two accounts can each use it in full. Only what a wealth
plan has in use (below) is summed over accounts.

Two entries never share the same free capital. The RiskAuthority judges them one after the other on the
trading-core thread and reserves with each approval, so the second one sees the reservation of the first,
in its account and in its plan, before either order is sent.

Committed risk falls only when its cause ends with evidence. The invariant
`risk_committed_over_capital` (20) reports any breach; a breach in one account blocks all entries with
`RISK_COMMITTED_OVER_CAPITAL` (16 §7).

**What a plan has in use (§3a, ADR-0042).** The same four terms, summed only over the trades whose
stored plan is this one, in the same environment and book, whatever their origin or account. A
manual trade and a spread count when their ticket named the plan. Real trades never count DRY
trades, nor the reverse. This is a part of the committed risk and no second reservation: one
reservation counts in both sums.

**A change that adds exposure (ADR-0042).** It is any change to a working entry after which the
worst-case loss of the order is higher: more quantity, a higher buy limit, a higher net debit or a lower
net credit. On an automated entry more quantity or a higher limit, each by itself, is refused with
`INTENT_TERMS_CHANGED`, because its quantity and limit come from its ApprovedIntent (§1); the order stays
as it is. On a manual entry or a spread, the engine's repricing of a combo (14 §3) included, the
RiskAuthority judges the new terms against the rows of §4 that §6 names, before the change is sent. `qty`
is then the new total, and this order's own reservation and open fills are left out of the sums, because
the new total counts them. A change that breaks a row is refused with that row's reason and never resized;
the order stays as it is. The raised reservation is journaled in `OrderReplaceRequested`. It falls back
only when the venue refused the change (T-FSM-038) or it was withdrawn before its release (T-FSM-252);
while it is unanswered or unsettled the higher amount stays.
"More" and "higher" are measured against the smallest terms that may be in force at that moment (08 "What counts as more",
ADR-0056). The approval of such a change names the order and its new terms. It holds for this change alone and expires
like an ApprovedIntent.

## 6. Manual orders (REQ-RSK-007)

The owner chooses the quantity. The RiskAuthority checks it against every row of §4 except the
first (the per-trade risk budget is a sizing rule for automated entries and is shown in the
ticket as information) and that of the open trades of a strategy, because a manual order has none (ADR-0056). A broken rail refuses the order with its reason; the quantity is never
changed. Preflight (19) runs the same checks and shows each one before the owner confirms.

**A manual entry has a limit price (ADR-0056).** A market buy names no price, so nobody can say what it
costs at most, and the rows on cost, buying power and committed risk cannot be judged. So the ticket offers no market
order for an entry. One that comes all the same is refused with `POSITION_COST_EXCEEDED`, whose text says to give it a limit.
An exit can still be a market order.

The ticket names the wealth plan the trade counts toward: by default the active plan, or none. The
choice is stored with the order (§5). It changes no quantity and refuses no order, also when the
plan's stage is unknown. The ticket shows the plan's free capital as information (§3a, ADR-0042). When
the plan's book is not opened in that environment, it says that the result will not count (15 §2).

## 7. No escalation (REQ-RSK-008, REQ-WM-015)

- No risk setting rises by itself, and nothing is sized above what the risk settings allow. A loss,
  a withdrawal, a negative correction, a drawdown or a shortfall against a plan never raises the
  quantity above what the same proposal would have got immediately before it, with the same positions
  open. A gain raises it only through real equity (§3) and through a stage the book has reached (§3a).
- Raising `risk.per_trade_risk_pct`, `risk.max_position_cost_pct`, `risk.capital_cap` or a rail
  is an owner command with re-authentication, recorded with the old and new value.
- No trade is forced or hurried. A session with no qualifying setup ends with no trade.
- The wealth tracker (15) gives one value to §3a, the stage capital. No milestone the book has not
  reached, no shortfall, no journey state and no week grade is an input. `trading::risk` imports only
  the type of that value from `trading::wealth` (06 L19).

## 8. Tests

| Test | Proves |
|---|---|
| T-RSK-001 | An intent whose terms differ from its proposal is refused; the account cannot be called without an `ApprovedIntent` (compile-fail test) |
| T-RSK-002 | Property: for every capital, fraction, price, multiplier and stop, `qty × loss_per_unit ≤ risk_budget`; for every stage capital and every amount in use, `qty = min(qty_risk, qty_plan)`; an entry that §4 refuses on `qty_risk` is refused with every plan |
| T-RSK-003 | Property: rounding is down; a result below one contract is NO_TRADE, and its evidence names both quantities and which one decided; a move of more than one tick voids the intent (ADR-0056) |
| T-RSK-004 | Property: cost never exceeds the cost bound or buying power; each refusal carries its evidence; a change that adds exposure to a manual entry or a spread is judged for the new total before it is sent, on an automated entry more quantity or a higher limit, each by itself, is refused with `INTENT_TERMS_CHANGED`, and a refused change leaves the order and its reservation as they were (§5) |
| T-RSK-005 | Replay of a losing streak: committed risk never exceeds risk capital, in each account and each book by itself; reservations survive a restart; nothing is released on a timeout. Two accounts trade on one plan: neither uses the capital of the other, and what the plan has in use is the sum of both. The daily loss of §4 counts a closing fill at once, refuses at the limit, and never holds an exit back |
| T-RSK-006 | An expired intent is refused; the account cannot alter a term |
| T-RSK-007 | A manual quantity that breaks a rail is refused, never resized |
| T-RSK-008 | After any sequence of wins and losses the risk settings are unchanged; a limit rises only by the re-authenticated command; on all five ladders no loss, withdrawal or negative correction raises the stage capital |
