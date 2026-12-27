# 09 — Accounting and Ledger

The ledger is the only source of money truth (REQ-A-007). Positions, realized and
unrealized P&L, receipts, portfolio balances and wealth capital are all **calculated from
it**. Nothing stores an editable money total.

## 1. Chart of accounts

Kept separately per Book (LIVE, PAPER, DRY) and per venue account. Every amount is in US dollars
(§2a). The DRY book is posted by these same rules from SimBroker executions, which the one fill
model produces (REQ-DRY-003, REQ-RSH-001); it never posts to wealth (REQ-WM-005) and is never
reconciled against a broker (REQ-DRY-004).

| Code | Account | Normal side | Money? |
|---|---|---|---|
| `CASH` | Cash | Debit | Yes |
| `POS:{ContractId}` | Option position at cost | Debit | Yes |
| `POS:STK:{UnderlyingId}` | Delivered stock at its settlement price. Opened only by exercise or assignment (§5a) | Debit | Yes |
| `FEES:COMMISSION` | Broker commissions | Debit | Yes |
| `FEES:EXCHANGE` | Exchange, regulatory and clearing fees | Debit | Yes |
| `PNL:REALIZED` | Realized P&L | Credit | Yes |
| `EQUITY:DEPOSITS` | Owner deposits | Credit | Yes |
| `EQUITY:WITHDRAWALS` | Owner withdrawals | Debit | Yes |

## 2. Posting rules

Every journal entry balances: Σ debit = Σ credit (REQ-ACC-002). Amounts are `Money` in
micro-dollars (§2a); `mult` is the instrument multiplier.

| Event | Debit | Credit |
|---|---|---|
| BUY fill q @ p opening a long lot | `POS` q·p·mult | `CASH` q·p·mult |
| SELL fill q @ p closing FIFO long lots with cost c | `CASH` q·p·mult | `POS` q·c·mult and `PNL:REALIZED` q·(p−c)·mult (debit `PNL:REALIZED` if negative) |
| SELL fill q @ p opening a short lot | `CASH` q·p·mult | `POS` q·p·mult |
| BUY fill q @ p closing FIFO short lots opened at c | `POS` q·c·mult | `CASH` q·p·mult and `PNL:REALIZED` q·(c−p)·mult (debit `PNL:REALIZED` if negative) |
| Commission f | `FEES:COMMISSION` f | `CASH` f |
| Exchange fee f | `FEES:EXCHANGE` f | `CASH` f |
| Fee estimate e, after the fee timeout (§5) | `FEES:*` e | `CASH` e |
| Fee correction Δ > 0 | `FEES:*` Δ | `CASH` Δ |
| Fee correction Δ < 0 | `CASH` \|Δ\| | `FEES:*` \|Δ\| |
| Execution correction | Reversal entry of the original fill plus a new fill entry (never an edit) | |
| Deposit d | `CASH` d | `EQUITY:DEPOSITS` d |
| Withdrawal w | `EQUITY:WITHDRAWALS` w | `CASH` w |

A short lot (a spread leg) leaves a credit balance on `POS` equal to the premium received.
Example, one contract, multiplier 100: SELL 1 @ 1.20 opens the short lot, Dr `CASH` 120.00 /
Cr `POS` 120.00. BUY 1 @ 0.60 closes it, Dr `POS` 120.00 / Cr `CASH` 60.00, Cr `PNL:REALIZED`
60.00. Bought back at 1.50 instead: Dr `POS` 120.00, Dr `PNL:REALIZED` 30.00 / Cr `CASH` 150.00.

### 2a. Currency and fees (REQ-A-016, ADR-0032)

- **Currency.** Every money amount carries its currency, and V2.0 accepts `USD` only. Every
  account, entry and balance in this file is in US dollars. A broker event that carries another
  currency is refused with a registered reason and its evidence (REQ-A-018). There is no
  conversion entry and no balance in a second currency.
- **Fees.** `FEES:COMMISSION` and `FEES:EXCHANGE` are posted in USD, as the broker reports them
  for each execution (§7). In the simulator (the DRY book, replay and backtest) they come from
  the fee schedule the instrument names (11 §1), one file per broker under `content/fees/`
  (REQ-RSH-001). The only fee the engine posts without a broker report is the estimate made
  after the fee timeout (§5).
- A fee is its own entry and is never netted into a fill.
- **Every fee entry names its execution.** A fee, a fee estimate and a fee correction each carry
  the ExecKey (05 §1) of the execution they belong to, so the fees of one execution can always
  be added up and a late report can be matched to its estimate. A fee belongs to the execution whatever the number of
  its correction. The report for the highest correction counts, and of two for the same one the later (ADR-0052).

## 3. Lots and P&L

- A long lot is opened by a BUY execution and closed by SELLs. A short lot (a spread leg) is
  opened by a SELL execution and closed by BUYs. Lots close FIFO per (account, contract, trade)
  (REQ-ACC-003). Several trades on the same contract keep separate lots.
- **The order of lots (ADR-0052)** is the venue's time of the execution, then the order of the journal; without a venue time, the time of
  its receipt. A correction keeps the time of what it corrects. When a correction or a late execution changes which lots later sells
  closed, those sells are taken back and posted again in this order, each with entries of its own.
- **A correction (ADR-0052)** belongs to the order and the trade of the execution that it corrects. When its contract or its side
  contradict that execution, it moves nothing, is kept as unmatched and opens no EXTERNAL trade. After FINAL the closed trade keeps its
  quantity and takes the corrected price (REVISED); the difference in contracts is a late execution at that price (08 T-FSM-139).
- **A trade whose executions were all taken back (ADR-0052)** ends by §5 as any other. Its receipt names no lot and no price, shows the fees
  that stay as the loss, and has no percentage.
- **Late executions (ADR-0052)** join the newest trade of the chain of continuation trades; when that one has ended, a new one continues it. A
  trade is final only when no order of the whole chain can still fill. After a replay of `emergency.log` the opening executions of
  the chain decide which trade gets one (10 §2 "The trade of an order", ADR-0057).
- **An execution whose money cannot be booked (ADR-0052):** a price below zero, an amount outside 64 bits, or an entry that does not balance
  (10 §4). Its record is written, and its quantity counts at once for its order, for the open quantity, for protection and for the sell bound.
  Only the money is missing: no entry is posted for it or for a sell that closes what it opened, and the trade gets no
  final receipt until a correction brings a price that can be booked. An earlier bookable price, or a valid price whose entry does not
  balance, still counts for the target and the stops (13 §2, §4). With neither, no average price contains the execution, and when nothing is
  left to work a price out from, CRITICAL `protection.gap` says that no price stop can act. The amount reserved for it counts as committed
  risk and, once it is sold, as today's loss (30 §4, §5). New entries on the contract are blocked
  (`EXPOSURE_RECONCILING`, 16 §7), and CRITICAL `reconcile.mismatch` names the execution. It opens no EXTERNAL trade.
  When a correction brings such a price to an ended trade, the entry of the execution is taken back, and so is that of each sell that
  closed it. The FINAL receipt stands until a price comes that can be booked; that one brings the REVISED receipt (ADR-0053).
- `realized = Σ (exit_px − lot_cost) × qty × mult` over closed long lot quantities, and
  `Σ (lot_px − exit_px) × qty × mult` over closed short lot quantities.
- `fees_allocated` = the trade's own execution fees.
- `net_pnl = realized − fees_allocated` (REQ-ACC-004).
- **Return metrics are named by what they divide by** (corrected 2026-11-14, third review;
  decision D-01). One unnamed "return %" is not used anywhere.

  | Structure | Primary metric | Denominator | Also shown |
  |---|---|---|---|
  | Long single option, straddle, strangle, debit spread | `return_on_premium_pct` = net ÷ premium paid | `Σ entry qty × entry px × mult` (= max loss) | gross version `gross_return_on_premium_pct` |
  | Credit spread, iron condor | `return_on_risk_pct` = net ÷ defined risk at entry | `max_loss_at_entry = (width − credit) × qty × mult`; iron condor uses the wider wing | `credit_captured_pct` = (credit − debit to close) ÷ credit; `return_on_credit_pct` = net ÷ credit received |
  | Any structure | `net_pnl`, `gross_pnl` in money | — | `return_on_plan_capital_pct` = net ÷ the book capital at entry of the trade's wealth plan in that environment (Wealth page only; a tracking figure, never an input to a size, REQ-WM-015). "—" for a trade with no plan |

  Denominators are fixed at entry from the entry executions and stored on the receipt, so a
  later price never changes a closed trade's percentage. Averaging in adds to the denominator
  at each entry fill. Gross metrics exclude fees; net metrics include all allocated fees.
- **Rounding.** A percentage is computed from the two integer money amounts and stored with two
  decimal places, rounded half away from zero: 4.525% is stored as 4.53%, −4.525% as −4.53%.
  The stored value is the one every screen shows; nothing rounds it again.
- Unrealized P&L (display only) is marked at the price the position could be closed at: the bid
  for a long lot, `qty × (bid − cost) × mult`, and the ask for a short lot,
  `qty × (premium received − ask) × mult`. It is never posted.

## 4. Receipts

| Field | Meaning |
|---|---|
| `receipt_id`, `revision` | Identity; revisions count from 0 (table below) |
| `status` | PROVISIONAL, FINAL, REVISED, VOID |
| `lots[]` | Per lot: open exec, close exec(s), qty, cost, exit VWAP, realized, hold seconds |
| `entry_vwap`, `exit_vwap` | Quantity-weighted |
| `gross`, `fees`, `net` | Money |
| `fees_estimated` | The part of `fees` that is an estimate (§5); 0 when every fee is broker-reported |
| `return_metric`, `return_pct`, `return_denominator` | The structure's primary metric name (§3), its value and the stored denominator; secondary metrics alongside |
| `first_entry_ts`, `last_exit_ts`, `cycle_hold_s` | Hold time in market time (REQ-ACC-009) |
| `venue`, `account`, `book`, `strategy`, `config_version` | Attribution |
| `diff_from_previous` | For REVISED: changed fields with old and new values |

**Every revision is a new row. No row is ever changed** (REQ-ACC-005, REQ-ACC-010).

| Revision | Status | Written when |
|---|---|---|
| 0 | PROVISIONAL | The trade reaches FLAT_PENDING_FINAL |
| 1 | FINAL | Fees are final, or the fee timeout has passed (§5) |
| 1 | VOID, in the place of FINAL | The trade went back to OPEN after a late execution (08 §Receipt). The receipt ends here, is kept for audit and is never counted; when the trade is flat again its receipt has a new `receipt_id` and starts at revision 0 |
| 2 and above | REVISED | A correction after FINAL |

The current receipt of a trade is the row with the highest revision. Revision 0 stays readable
after revision 1 is written, and revision 1 after a correction.

## 5. Closure rule

A trade becomes CLOSED_FINAL only when (REQ-ACC-006, REQ-ACC-011):
1. ledger quantity for every lot of the trade's allocations is 0, **and**
2. a fresh broker position query (not a cached snapshot) agrees with Σ allocations on each of
   the trade's ExposureKeys, **and**
3. **every order of the trade is terminal with evidence** — no entry, add, protective, cancel
   or replace command can still produce a fill (UNKNOWN blocks closure), **and**
4. commission reports for every execution are received, or the fee timeout has elapsed
   (`mode.fee_final_timeout_min`, 30 minutes from the journaled flat time, D-04).

**Fees when the timeout passes without a report.** A FINAL receipt never shows a missing fee as
zero. For each execution that still has no commission report, the AccountAuthority posts a
**fee estimate** from the venue's fee schedule (§2a): its own entry, marked as an estimate, with
the execution's ExecKey. The FINAL receipt (revision 1) then shows `fees` = reported + estimated
and `fees_estimated` = the estimated part, and the wealth posting uses that net. When the
broker's report arrives, the difference to the estimate is posted as a fee correction (§2), a
REVISED receipt is issued and the wealth plan receives the difference, as for any late
correction (§7). A report equal to the estimate posts no money; the revision only sets
`fees_estimated` to 0. No estimate is posted for a trade while an execution of its chain has no price that can be
booked (§3), because a fee can depend on the price (ADR-0053).

**Where a wealth posting goes (ADR-0042).** To the book of the plan stored on the trade, in the
environment of the trade's account, and it stores that environment and that account (15 §2, 10 §3). A
trade with no plan makes no wealth posting. Neither does a trade that became CLOSED_FINAL while that book
was not opened, nor a later correction of it (15 §2). From the first closing fill until this posting, a
realized loss of the trade counts as the pending loss of its plan. It is counted for each closing fill:
the loss of the quantity it closes, with its own fees and the entry fees of that quantity; a fee not
reported yet is taken from the fee schedule (§2a).

Example with the fixture of §7: at 10:35:41 the report for E4 is still missing. Estimate for E4 =
300 × (0.65 + 0.30) = 285.00. Revision 1 FINAL: fees 190.00 + 190.00 + 285.00 reported + 285.00
estimated = 950.00, `fees_estimated` 285.00, net 9,050.00. The broker later reports 300.00 for
E4: correction +15.00, revision 2 REVISED with fees 965.00, `fees_estimated` 0, net 9,035.00.

A trade that is flat while an entry still works is FLAT_ENTRY_WORKING: no receipt, no wealth
posting. A FINAL trade is never reopened; a later quantity-changing execution opens a linked
continuation trade (REQ-ACC-012).

A missing position in a broker snapshot is never treated as zero. It triggers a fresh query
and, if the answer is still missing, the RECONCILING overlay. **Where the ledger holds 0 (ADR-0052),** a venue that has nothing may simply not name
the contract. Two complete answers in a row that do not name it, the first asked for after the last execution in it and the
second after the first had come, then mean 0. This never ends a late-fill watch (08 T-FSM-168).

**Which answer about positions counts (ADR-0053).** Only one that was asked for after the last sign-in at the venue. A lost
connection ends every question and every answer from before it, so the two answers above both come from one connection.

## 5a. Expiration, exercise, assignment and settlement (REQ-ACC-013, third review item 9)

A 0DTE position can end without any order: it expires worthless, is exercised, is assigned or
is cash-settled. Each outcome is a broker-reported event (exercise, assignment, expiry or
cash-settlement notice) recorded as an execution-like journal record with its ExecKey; it is
never inferred from a position disappearing (REQ-ACC-008).

| Outcome | Applies to | Ledger entry | Position effect |
|---|---|---|---|
| Expired worthless | Any long or short option OTM at expiry | Long: Cr `POS` cost, Dr `PNL:REALIZED` cost. Short: Dr `POS`, Cr `PNL:REALIZED` premium kept | Lot closed at 0 |
| Cash settlement | SPXW, ITM | Long: Dr `CASH` intrinsic × qty × mult, Cr `POS` cost, ± `PNL:REALIZED`. Short leg: the reverse | Lot closed at the settlement value of the series (SPXW: the PM close) |
| Exercise into stock | SPY, QQQ long option (physical) | The delivery entry below: the option lot is closed at its intrinsic value and a stock lot is opened at the underlying's settlement price | Option lot closed. Stock lot opened in `POS:STK`, attributed to an EXTERNAL/UNRESOLVED allocation. Stock is outside V2's managed instruments; never auto-managed |
| Assignment | SPY, QQQ short leg (physical) | The delivery entry below | Same, CRITICAL |

**Delivery entries (exercise and assignment).** One balanced entry closes the option lot and
opens the stock lot.

| Symbol | Meaning |
|---|---|
| `N` | Shares delivered: contracts × `mult` |
| `K` | Strike |
| `S` | The underlying's settlement price: its official close on the expiry day |
| `c` | The option lot's price per share: the cost of a long lot, the premium received on a short lot |
| `v` | The option's value per share at delivery: `S − K` for a call, `K − S` for a put. In the money, this is its intrinsic value |

- The stock lot is opened at `S`, in its own account `POS:STK:{UnderlyingId}`: the strike plus
  `v` for a call, the strike minus `v` for a put. It is never opened at the strike.
- Cash moves at the strike, `K·N`, exactly as the broker reports it.
- The difference between the two is `v·N`, the value at which the option lot is closed. That is
  why the entry balances, and why the intrinsic value is counted once.

| Case | Stock lot | Debit | Credit |
|---|---|---|---|
| Long call exercised | Long `N` at `S` | `POS:STK` S·N | `CASH` K·N, `POS` c·N, `PNL:REALIZED` (v − c)·N |
| Long put exercised | Short `N` at `S` | `CASH` K·N | `POS:STK` S·N, `POS` c·N, `PNL:REALIZED` (v − c)·N |
| Short call assigned | Short `N` at `S` | `CASH` K·N, `POS` c·N | `POS:STK` S·N, `PNL:REALIZED` (c − v)·N |
| Short put assigned | Long `N` at `S` | `POS:STK` S·N, `POS` c·N | `CASH` K·N, `PNL:REALIZED` (c − v)·N |

A negative `PNL:REALIZED` amount is posted on the debit side, as in §2.

Worked example, long call exercised. One SPY 500 call bought at 2.00, multiplier 100; SPY settles
at 503.00. `N` = 100, `K` = 500.00, `S` = 503.00, `c` = 2.00, `v` = 3.00.

| Line | Debit | Credit |
|---|---|---|
| `POS:STK:SPY` (100 shares at 503.00) | 50,300.00 | |
| `CASH` (100 shares at the strike 500.00) | | 50,000.00 |
| `POS` (option lot closed at cost 2.00) | | 200.00 |
| `PNL:REALIZED` ((3.00 − 2.00) × 100) | | 100.00 |
| Total | 50,300.00 | 50,300.00 |

The option trade realizes +1.00 a share, +$100.00. Cash over the whole trade is −200.00 −
50,000.00 = −50,200.00, the stock is carried at 50,300.00, and 50,300.00 − 50,200.00 = +100.00 ✓.
A stock lot opened at the strike would count the intrinsic value twice: +1.00 on the option and
+3.00 of unrealized gain on the stock, +4.00 against a true +1.00.

Second check, short put assigned. One SPY 500 put sold at 1.50; SPY settles at 498.00. `v` =
2.00. Dr `POS:STK:SPY` 49,800.00, Dr `POS` 150.00, Dr `PNL:REALIZED` 50.00 / Cr `CASH` 50,000.00.
Both sides are 50,000.00 ✓. The option trade realizes (1.50 − 2.00) × 100 = −$50.00.

- **Where `S` comes from.** The broker's exercise or assignment report when it carries the
  price, otherwise the official close of the underlying's session as the market data records it
  (11). The entry names its source. It is posted only when the broker has reported the delivery
  and `S` is known; until then the trade stays in EXPIRY_PENDING_SETTLEMENT.
- **On a recorded day that the engine replays (ADR-0058)** no broker reports an outcome, so the simulator does it when the data of the day end. A cash-settled contract with the
  PM close (SPXW) settles at the last value of its index, if that value is from the settlement time of the series or later. This is a stand-in and no official
  close. Without such a value, and for SPY, QQQ and every series that settles at the opening prices, nothing is made up: the trade stays in
  EXPIRY_PENDING_SETTLEMENT. An official close needs a message of its own in the format of 10 §9 first. On live data this rule never holds.
- **`S` moves no money.** It only divides the result between the option trade and the stock lot.
  Their sum is fixed by the broker's cash at the strike, so a wrong `S` cannot create or lose a
  dollar in the ledger.
- **Delivery out of the money.** A short leg can be assigned at a pin with `v` below zero. The
  same entries apply with the negative `v`; the loss shows on the option trade.
- An exercise or assignment fee the broker reports is its own fee entry with the event's ExecKey
  (§2a).
- The stock lot belongs to its own EXTERNAL trade, never to the option's trade or its strategy.

Policy (decision D-23):
- **The liquidation window (13 §5d).** `expiry.liquidation_offset_min` before the contract's calendar
  close (11 §1) the window opens, and every single-leg long with automatic close is exited through
  the stop ladder, SPY, QQQ and SPXW alike. For the physically settled classes, the SPY and QQQ
  options, this avoids delivery. The cash-settled class (SPXW) is held to settlement only when the
  lane allows it (`lane.{lane}.hold_to_cash_settlement`, default off). A manual trade has no lane,
  so nothing holds it to settlement. A spread whose short leg is ITM inside the window closes as a
  combo.
- **A position the owner manages is not sold.** CRITICAL `position.owner_managed_at_expiry` says so when
  the window opens (REQ-PRT-013).
- **Closure barrier.** A trade holding a contract on its expiry day cannot become FINAL until the
  broker reports the outcome for every open lot (state EXPIRY_PENDING_SETTLEMENT, 08). The
  trade has no receipt before that; the PROVISIONAL one comes with the outcome (08 T-FSM-165, ADR-0053).
- **One outcome for several trades (ADR-0051).** The broker reports an outcome for a contract and not for a
  trade. It is divided among the lots that are open in this contract on the reported side: each trade closes its
  own quantity at the same price. If the quantities of all outcomes reported for the contract together are
  not the sum of these lots, nothing is booked, no trade concerned gets a FINAL receipt, and the difference is
  a mismatch (§6). When outcomes of two kinds are reported and several trades hold the contract, the owner says
  which trade had which (19 §4). Until then nothing is booked.
- **An outcome that cannot be booked, or that changes (ADR-0053).** An outcome whose amounts cannot be booked (§3) waits and closes
  nothing; T-FSM-167 of 08 then shows the difference. A correction that comes before the booking takes the place of the report; one to 0
  leaves no outcome. After the booking, a corrected value for the same quantity is booked in place of the old one, and a FINAL receipt
  is REVISED. A corrected quantity books nothing, and neither does a correction to 0, by which the broker takes the outcome back: the trade
  stays as booked, the difference is a mismatch (§6), and no FINAL receipt is issued while it stands.
- **Pin risk.** A short leg within `expiry.pin_warning_points` of the underlying in the window
  raises CRITICAL `spread.pin_risk`; the owner is told that assignment may happen after the
  close.
- Any delivered stock position is shown on Positions as EXTERNAL/UNRESOLVED with its
  cause, and is never traded automatically (REQ-A-023).

## 6. Reconciliation

- Every 5 s and on every reconnect, per ExposureKey: `broker_qty` vs `ledger_qty`
  (REQ-ACC-007).
- Equal → nothing.
- Different → RECONCILING overlay on that key, entries blocked on that key, alert
  `reconcile.mismatch` with both numbers. A number that the broker has not given is shown as "—", never as 0 (ADR-0053).
- Repair: request the broker's execution history for the contract since the last confirmed
  execution; append any missing executions as normal fill entries (REQ-ACC-008). Never infer a
  fill from a position change.
- If history cannot explain the difference, the key stays RECONCILING and the owner decides
  (adopt broker quantity as an EXTERNAL adjustment, or investigate).
- **How this is read (ADR-0057).** When a trade is on the contract, nothing is imported, and the last rule holds. When none is on it, the
  position is imported once as EXTERNAL, UNRESOLVED (REQ-A-023). With which entry it comes into the ledger, and the command with which
  the owner adopts the broker's quantity, are still to be written, before the first order at a real broker (ADR-0057, group C). Until
  then such a position is named with an alert and its contract stays RECONCILING.
- If history shows a sale at the broker and more than one trade holds the contract, the owner says which
  trade was sold, with `positions.assign_execution` (19 §4, 13 §1, ADR-0041).
- Protection while RECONCILING (corrected 2026-11-14, R09): sells never exceed the sell bound
  (REQ-PRT-017). Broker **above** ledger (a fill not yet seen): protect the ledger quantity now,
  fetch execution history at once, and raise CRITICAL for the unexplained excess; a recovered
  fill joins its trade and is protected immediately. Broker **below** ledger with a snapshot
  asked for, or sent unasked, after the last fill was reported (an exit not yet seen): new sells are capped at the broker quantity,
  also after further fills, until a newer position is here (13 §1 "A position below the ledger goes on limiting", ADR-0056);
  working sells stay; history is fetched. An older snapshot never begins such a limit.

## 7. Worked example (required fixture `T-ACC-010`)

SPX 0DTE call `SPXW:SPX:20261112:5900:C`, multiplier 100, Rapid Shield, target +3%, IBKR paper.
Fee fixture: commission $0.65 per contract, exchange fees $0.30 per contract.
Quantities are chosen to exercise partial fills, not to suggest a size.

**Target price.** 4.00 × 1.03 = 4.12. SPX options above $3.00 trade in $0.10 ticks, so 4.12 is
off-tick and the target snaps **up** to **4.20** (REQ-MD-008). On SPY (tick $0.01) the same
order would target 4.12.

| Time (ET) | Event | Ledger entry | Lots | Protection |
|---|---|---|---|---|
| 09:45:00 | BUY 1000 @ 4.00 working | — | — | NONE |
| 09:45:02 | E1 BUY 200 @ 4.00 | J1: Dr `POS` 80,000.00 / Cr `CASH` 80,000.00 | L1 200 @ 4.00 | OBLIGATED 200 → P1 SELL 200 @ 4.20 COVERED |
| 09:47:10 | E2 SELL 200 @ 4.20 (P1 fills) | J2: Dr `CASH` 84,000.00 / Cr `POS` 80,000.00, Cr `PNL:REALIZED` 4,000.00 | L1 closed | NONE. Trade → **FLAT_ENTRY_WORKING** (800 still working; no receipt) |
| 09:48:30 | E3 BUY 300 @ 4.00 | J3: Dr `POS` 120,000.00 / Cr `CASH` 120,000.00 | L2 300 @ 4.00 | Trade → OPEN; P2 SELL 300 @ 4.20 COVERED |
| 09:52:00 | Owner cancels the remaining 500; venue confirms at 09:52:01 | — | — | unchanged; entry order now terminal (CANCELLED) |
| 10:05:40 | E4 SELL 300 @ 4.20 (P2 fills) | J4: Dr `CASH` 126,000.00 / Cr `POS` 120,000.00, Cr `PNL:REALIZED` 6,000.00 | L2 closed | NONE |
| 10:05:41 | Broker position query = 0; every order terminal | — | — | Closure barrier holds → FLAT_PENDING_FINAL; receipt revision 0 PROVISIONAL (gross 10,000.00, fees pending) |
| 10:06:30 | Commission reports E1–E4 (200 + 200 + 300 + 300 = 1,000 contracts executed) | J5a–J5d, one entry per execution (table below): Dr `FEES:COMMISSION` 650.00, Dr `FEES:EXCHANGE` 300.00 / Cr `CASH` 950.00 in total | — | Trade → CLOSED_FINAL; receipt revision 1 FINAL; wealth posting TRADE_PNL +9,050.00 |
| next day | Exchange fee correction on E4: +$0.05 × 300 | J6, with the ExecKey of E4: Dr `FEES:EXCHANGE` 15.00 / Cr `CASH` 15.00 | — | Receipt revision 2 REVISED; wealth posting TRADE_PNL −15.00 |

**J5 is four entries.** Fees are posted per execution, each entry with that execution's ExecKey
(§2a):

| Entry | Execution | Contracts | Dr `FEES:COMMISSION` (× 0.65) | Dr `FEES:EXCHANGE` (× 0.30) | Cr `CASH` |
|---|---|---|---|---|---|
| J5a | E1 | 200 | 130.00 | 60.00 | 190.00 |
| J5b | E2 | 200 | 130.00 | 60.00 | 190.00 |
| J5c | E3 | 300 | 195.00 | 90.00 | 285.00 |
| J5d | E4 | 300 | 195.00 | 90.00 | 285.00 |
| Total | | 1,000 | 650.00 | 300.00 | 950.00 |

**Receipt, revision 1 (FINAL)**

| Field | Value |
|---|---|
| Entry VWAP | 4.00 (500 contracts filled of 1,000 ordered) |
| Exit VWAP | 4.20 |
| Gross realized | $10,000.00 (L1 $4,000.00 + L2 $6,000.00) |
| Fees | $950.00 |
| Net | $9,050.00 |
| Entry premium cost | 500 × 4.00 × 100 = $200,000.00 |
| Return on premium (net) | 9,050.00 ÷ 200,000.00 = 4.525%, stored as 4.53% (rounding rule of §3) |
| Lot hold | L1 2 m 08 s; L2 17 m 10 s |
| Cycle hold | 09:45:02 → 10:05:40 = 20 m 38 s |

**Receipt, revision 2 (REVISED):** fees $965.00, net $9,035.00, return on premium 9,035.00 ÷
200,000.00 = 4.5175%, stored as 4.52%, diff `fees +15.00`, `net −15.00`. Revisions 0 and 1 remain
unchanged.

**Balance check after J6:** `CASH` = −80,000 + 84,000 − 120,000 + 126,000 − 190 − 190 − 285 − 285
− 15 = **+9,035.00**; `PNL:REALIZED` = 10,000.00; fees = 650.00 + 300.00 + 15.00 = 965.00;
10,000.00 − 965.00 = 9,035.00 ✓;
`POS` = 0 ✓. Wealth: +9,050.00 − 15.00 = +9,035.00, matching the ledger exactly once
(REQ-WM-006).

## 8. Properties proven by tests

| Property | Test |
|---|---|
| Every entry balances | T-ACC-002 |
| Duplicate ExecKey has no effect | T-ACC-001 |
| FIFO lot matching on random fill sequences | T-ACC-003 |
| Replay twice → byte-identical projections | T-A-007 |
| Late correction creates REVISED and never edits | T-ACC-005 |
| No CLOSED_FINAL without broker-zero | T-ACC-006 |
| No receipt or wealth posting while any order of the trade can fill | T-ACC-011 |
| Fill after FINAL opens a continuation trade, never edits the FINAL one | T-ACC-012 |
| Reconciliation repairs from history, never infers | T-ACC-008 |
| Wealth sum equals Σ TRADE_PNL net | T-WM-006 |
