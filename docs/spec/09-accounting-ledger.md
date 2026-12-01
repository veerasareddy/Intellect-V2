# 09 — Accounting and Ledger

The ledger is the only source of money truth (REQ-A-007). Positions, realized and
unrealized P&L, receipts, portfolio balances and wealth capital are all **calculated from
it**. Nothing stores an editable money total.

## 1. Chart of accounts

Kept separately per Book (LIVE, PAPER, DRY), per venue account and per currency (REQ-GLB-003).

| Code | Account | Normal side | Money? |
|---|---|---|---|
| `CASH` | Cash | Debit | Yes |
| `POS:{ContractId}` | Position at cost | Debit | Yes |
| `FEES:COMMISSION` | Broker commissions | Debit | Yes |
| `FEES:EXCHANGE` | Exchange, regulatory and clearing fees | Debit | Yes |
| `PNL:REALIZED` | Realized P&L | Credit | Yes |
| `EQUITY:DEPOSITS` | Owner deposits | Credit | Yes |
| `EQUITY:WITHDRAWALS` | Owner withdrawals | Debit | Yes |
| `MEMO:SIZING_CREDIT` | Wealth plan-floor credit | Debit | No (memo) |
| `FX:CLEARING`, `FX:ROUNDING` | Currency conversion clearing and rounding, one pair per currency (§2a) | Debit | Yes |

## 2. Posting rules

Every journal entry balances: Σ debit = Σ credit (REQ-ACC-002). Amounts are `Money` in
micro-units of the account's currency (V2.0: micro-dollars); `mult` is the instrument multiplier.

| Event | Debit | Credit |
|---|---|---|
| BUY fill q @ p | `POS` q·p·mult | `CASH` q·p·mult |
| SELL fill q @ p closing FIFO lots with cost c | `CASH` q·p·mult | `POS` q·c·mult and `PNL:REALIZED` q·(p−c)·mult (debit `PNL:REALIZED` if negative) |
| Commission f | `FEES:COMMISSION` f | `CASH` f |
| Exchange fee f | `FEES:EXCHANGE` f | `CASH` f |
| Fee correction Δ > 0 | `FEES:*` Δ | `CASH` Δ |
| Fee correction Δ < 0 | `CASH` \|Δ\| | `FEES:*` \|Δ\| |
| Execution correction | Reversal entry of the original fill plus a new fill entry (never an edit) | |
| Deposit d | `CASH` d | `EQUITY:DEPOSITS` d |
| Withdrawal w | `EQUITY:WITHDRAWALS` w | `CASH` w |
| Plan-floor credit k | `MEMO:SIZING_CREDIT` k | memo contra (non-money) |

Short option positions (spread legs) use the same rules with negative quantity; a SELL that
opens a short lot credits `POS` and debits `CASH`.

### 2a. Currency, conversion and fees (REQ-GLB-003, ADR-0019)
V2.0 trades US instruments in `USD`, so every balance in this file is one currency and nothing
above changes for it. The ledger is built so that a second currency is data, not new posting logic.
**Balance rule.** An account balance is the pair `(account code, CurrencyCode)`. Every journal
entry belongs to one currency, and Σ debit = Σ credit holds **inside each currency separately**
(REQ-ACC-002). No entry mixes two currencies, and nothing converts implicitly.
**Conversion (`FX_CONVERT`).** A conversion is one transaction made of **two separately balanced
entries**, one per currency, joined by one `fx_id` and clearing accounts that exist per currency:
| Chart code | Account | Normal side | Money? |
|---|---|---|---|
| `FX:CLEARING` | Conversion in transit; one per currency | Debit | Yes |
| `FX:ROUNDING` | Rounding difference of a conversion; one per currency | Debit | Yes |
Selling `S` units of currency A for `T` units of currency B (actual amounts reported by the
venue, not recomputed):
| Entry | Currency | Debit | Credit |
|---|---|---|---|
| Leg out | A | `FX:CLEARING` S | `CASH` S |
| Leg in | B | `CASH` T | `FX:CLEARING` T |
Each leg balances in its own currency. The two `FX:CLEARING` balances are in different
currencies, so they are **not** expected to cancel; together they are the audit trail of the
conversion (`S` of A out, `T` of B in) while `CASH` carries the money. Until the second leg
posts, the conversion is shown as in transit.
- **Effective rate** = `T / S`, calculated from the venue's actual amounts, kept with the
  `fx_id`, the venue's rate quote when given, its source and its timestamp. A rate is evidence
  of the conversion and never an input that changes a posted amount.
- **Rounding.** Each amount is in the minor units of its currency (USD 2 decimals, JPY 0, and so
  on). When the venue reports both amounts they are posted as reported and no rounding arises.
  When it reports one amount and a rate, the other is derived in integer arithmetic to the
  currency's minor unit. If the venue's later cash statement differs by a minor unit, that
  difference is posted once, in the currency in which it arose, to `FX:ROUNDING` with the cash
  correction. It is never spread across other entries.
- **Fees.** A conversion fee is its own `FEES:*` entry in the currency the venue charged, and is
  never netted into either leg.
- **One event.** A conversion is deduplicated on `(venue, environment, account, native
  conversion id, correction_seq)`, the same rule as an execution (ExecKey, 05 §1). A correction
  adds a revision with the same `fx_id`; it never edits earlier entries (REQ-ACC-005).
- **Reporting.** P&L, cash and exposure are reported per currency. A combined figure is shown
  only with an explicitly versioned valuation rate, its source and its timestamp, and it is a
  display value, never a ledger entry.
- `FEES:COMMISSION` and `FEES:EXCHANGE` come from the fee schedule of the instrument's market
  (11 §1) and are posted in the currency the venue charged them in.

## 3. Lots and P&L

- Lots are opened per BUY execution and closed FIFO per (account, contract, trade)
  (REQ-ACC-003). Several trades on the same contract keep separate lots.
- `realized = Σ (exit_px − lot_cost) × qty × mult` over closed lot quantities.
- `fees_allocated` = the trade's own execution fees.
- `net_pnl = realized − fees_allocated` (REQ-ACC-004).
- **Return metrics are named by what they divide by** (corrected 2026-11-14, third review;
  decision D-01). One unnamed "return %" is not used anywhere.

  | Structure | Primary metric | Denominator | Also shown |
  |---|---|---|---|
  | Long single option, straddle, strangle, debit spread | `return_on_premium_pct` = net ÷ premium paid | `Σ entry qty × entry px × mult` (= max loss) | gross version `gross_return_on_premium_pct` |
  | Credit spread, iron condor | `return_on_risk_pct` = net ÷ defined risk at entry | `max_loss_at_entry = (width − credit) × qty × mult`; iron condor uses the wider wing | `credit_captured_pct` = (credit − debit to close) ÷ credit; `return_on_credit_pct` = net ÷ credit received |
  | Any structure | `net_pnl`, `gross_pnl` in money | — | `return_on_plan_capital_pct` = net ÷ wealth-plan sizing capital at entry (Wealth page only) |

  Denominators are fixed at entry from the entry executions and stored on the receipt, so a
  later price never changes a closed trade's percentage. Averaging in adds to the denominator
  at each entry fill. Gross metrics exclude fees; net metrics include all allocated fees.
- Unrealized P&L (display only) = Σ open lot qty × (mark − cost) × mult, where mark is the
  bid for longs. It is never posted.

## 4. Receipts

| Field | Meaning |
|---|---|
| `receipt_id`, `revision` | Identity; revisions count from 1 |
| `status` | PROVISIONAL, FINAL, REVISED |
| `lots[]` | Per lot: open exec, close exec(s), qty, cost, exit VWAP, realized, hold seconds |
| `entry_vwap`, `exit_vwap` | Quantity-weighted |
| `gross`, `fees`, `net` | Money |
| `return_metric`, `return_pct`, `return_denominator` | The structure's primary metric name (§3), its value and the stored denominator; secondary metrics alongside |
| `first_entry_ts`, `last_exit_ts`, `cycle_hold_s` | Hold time in market time (REQ-ACC-009) |
| `venue`, `account`, `book`, `strategy`, `config_version` | Attribution |
| `diff_from_previous` | For REVISED: changed fields with old and new values |

## 5. Closure rule

A trade becomes CLOSED_FINAL only when (REQ-ACC-006, REQ-ACC-011):
1. ledger quantity for every lot of the trade's allocations is 0, **and**
2. a fresh broker position query (not a cached snapshot) agrees with Σ allocations on each of
   the trade's ExposureKeys, **and**
3. **every order of the trade is terminal with evidence** — no entry, add, protective, cancel
   or replace command can still produce a fill (UNKNOWN blocks closure), **and**
4. commission reports for every execution are received, or the fee timeout has elapsed (D-04).

A trade that is flat while an entry still works is FLAT_ENTRY_WORKING: no receipt, no wealth
posting. A FINAL trade is never reopened; a later quantity-changing execution opens a linked
continuation trade (REQ-ACC-012).

A missing position in a broker snapshot is never treated as zero. It triggers a fresh query
and, if the answer is still missing, the RECONCILING overlay.

## 5a. Expiration, exercise, assignment and settlement (REQ-ACC-013, third review item 9)

A 0DTE position can end without any order: it expires worthless, is exercised, is assigned or
is cash-settled. Each outcome is a broker-reported event (exercise, assignment, expiry or
cash-settlement notice) recorded as an execution-like journal record with its ExecKey; it is
never inferred from a position disappearing (REQ-ACC-008).

| Outcome | Applies to | Ledger entry | Position effect |
|---|---|---|---|
| Expired worthless | Any long or short option OTM at expiry | Long: Cr `POS` cost, Dr `PNL:REALIZED` cost. Short: Dr `POS`, Cr `PNL:REALIZED` premium kept | Lot closed at 0 |
| Cash settlement | SPX/SPXW and other cash-settled classes, ITM | Long: Dr `CASH` intrinsic × qty × mult, Cr `POS` cost, ± `PNL:REALIZED`. Short leg: the reverse | Lot closed at the settlement value (the series' settlement source: PM close, or AM SOQ published the next morning) |
| Exercise into stock | SPY, QQQ, IWM long ITM (physical) | Option lot closed at intrinsic; a new **underlying** lot opened at the strike, attributed to an EXTERNAL/UNRESOLVED allocation | Stock is outside V2's managed instruments; never auto-managed |
| Assignment | Physical short leg ITM | Option lot closed; underlying lot opened short at the strike, EXTERNAL/UNRESOLVED | Same, CRITICAL |
| Exercise / assignment into futures | ES, NQ options | Option lot closed; futures lot opened in the named future month (05 §1 UnderlyingId), EXTERNAL/UNRESOLVED | Same, CRITICAL |

Policy (decision D-23):
- **Avoid physical delivery.** For a system-managed long on a physically settled class, the
  0DTE liquidation window (`expiry.liquidation_offset_min` before the contract's calendar
  close, 11 §1) exits it through the stop ladder. A spread whose short leg is ITM inside the
  window closes as a combo. Cash-settled classes may be held to settlement only when the lane
  allows it (`lane.{lane}.hold_to_cash_settlement`, default off).
- **Closure barrier.** A trade holding a contract on its expiry day cannot become FINAL until the
  broker reports the outcome for every open lot (state EXPIRY_PENDING_SETTLEMENT, 08). An AM
  settlement value published the next morning keeps the receipt PROVISIONAL until then.
- **Pin risk.** A short leg within `expiry.pin_warning_points` of the underlying in the window
  raises CRITICAL `spread.pin_risk`; the owner is told that assignment may happen after the
  close.
- Any delivered stock or futures position is shown on Positions as EXTERNAL/UNRESOLVED with its
  cause, and is never traded automatically (REQ-A-023).

## 6. Reconciliation

- Every 5 s and on every reconnect, per ExposureKey: `broker_qty` vs `ledger_qty`
  (REQ-ACC-007).
- Equal → nothing.
- Different → RECONCILING overlay on that key, entries blocked on that key, alert
  `reconcile.mismatch` with both numbers.
- Repair: request the broker's execution history for the contract since the last confirmed
  execution; append any missing executions as normal fill entries (REQ-ACC-008). Never infer a
  fill from a position change.
- If history cannot explain the difference, the key stays RECONCILING and the owner decides
  (adopt broker quantity as an EXTERNAL adjustment, or investigate).
- Protection while RECONCILING (corrected 2026-11-14, R09): sells never exceed the sell bound
  (REQ-PRT-017). Broker **above** ledger (a fill not yet seen): protect the ledger quantity now,
  fetch execution history at once, and raise CRITICAL for the unexplained excess; a recovered
  fill joins its trade and is protected immediately. Broker **below** ledger with a snapshot
  newer than the last fill (an exit not yet seen): new sells are capped at the broker quantity;
  working sells stay; history is fetched. An older snapshot never limits protection.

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
| 10:05:41 | Broker position query = 0; every order terminal | — | — | Closure barrier holds → FLAT_PENDING_FINAL; receipt v1 PROVISIONAL (gross 10,000.00, fees pending) |
| 10:06:30 | Commission reports E1–E4 (1,000 contracts) | J5: Dr `FEES:COMMISSION` 650.00, Dr `FEES:EXCHANGE` 300.00 / Cr `CASH` 950.00 | — | Trade → CLOSED_FINAL; receipt v1 FINAL; wealth posting TRADE_PNL +9,050.00 |
| next day | Exchange fee correction on E4: +$0.05 × 300 | J6: Dr `FEES:EXCHANGE` 15.00 / Cr `CASH` 15.00 | — | Receipt v2 REVISED; wealth posting TRADE_PNL −15.00 |

**Receipt v1 FINAL**

| Field | Value |
|---|---|
| Entry VWAP | 4.00 (500 contracts filled of 1,000 ordered) |
| Exit VWAP | 4.20 |
| Gross realized | $10,000.00 (L1 $4,000.00 + L2 $6,000.00) |
| Fees | $950.00 |
| Net | $9,050.00 |
| Entry premium cost | 500 × 4.00 × 100 = $200,000.00 |
| Return on premium (net) | 9,050.00 ÷ 200,000.00 = 4.53% |
| Lot hold | L1 2 m 08 s; L2 17 m 10 s |
| Cycle hold | 09:45:02 → 10:05:40 = 20 m 38 s |

**Receipt v2 REVISED:** fees $965.00, net $9,035.00, return on premium 4.52%, diff `fees +15.00`,
`net −15.00`. v1 remains unchanged.

**Balance check after J6:** `CASH` = −80,000 + 84,000 − 120,000 + 126,000 − 950 − 15 =
**+9,035.00**; `PNL:REALIZED` = 10,000.00; fees = 965.00; 10,000.00 − 965.00 = 9,035.00 ✓;
`POS` = 0 ✓. Wealth: +9,050.00 − 15.00 = +9,035.00, matching the ledger exactly once
(REQ-WM-006).

## 8. Properties proven by tests

| Property | Test |
|---|---|
| Every entry balances | T-ACC-002 |
| Duplicate ExecId has no effect | T-ACC-001 |
| FIFO lot matching on random fill sequences | T-ACC-003 |
| Replay twice → byte-identical projections | T-A-007 |
| Late correction creates REVISED and never edits | T-ACC-005 |
| No CLOSED_FINAL without broker-zero | T-ACC-006 |
| No receipt or wealth posting while any order of the trade can fill | T-ACC-011 |
| Fill after FINAL opens a continuation trade, never edits the FINAL one | T-ACC-012 |
| Reconciliation repairs from history, never infers | T-ACC-008 |
| Wealth sum equals Σ TRADE_PNL net | T-WM-006 |
