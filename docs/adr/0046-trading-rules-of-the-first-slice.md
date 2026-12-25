# ADR-0046 — Trading rules of the first slice

**Status:** Accepted — owner decisions D-46 (RV-20) and D-54 (CR-42, CR-117, CR-128, CR-157). **The owner
renewed the freeze with this record on 2026-12-24** (decision D-66). The section "Waits for the owner's
yes" is not part of it. Points d to i are questions that earlier records left to the planning of M1, and
point j came up in it; they are answered here for the first time.
**Review:** read twice by a model that did not write it, and once more together with the other three records;
the corrections are worked in. Point d goes to the definitions reviewer (GPT Astra) as well.
**Changes the wording of two requirements:** REQ-RSK-005 and REQ-API-006. None is added or retired.
**Amends:** ADR-0029 (point 5: "across all accounts"), ADR-0036 (point 17, and three inputs of its section
"Left for the M1 planning": RV-20, the number type of indicators, the backtest path of T-TEST-014) and
ADR-0041 (the class of the two ladder settings it added). It closes one point each of "Found while
writing this record" in ADR-0038, ADR-0040 and ADR-0041.
**Keeps unchanged:** every risk figure, every default and bound of 18, the sizing of 30 §3, the plan step of
30 §3a, the steps of the stop ladder, and the frozen text on CR-24, CR-43, CR-58 and CR-60.

## Context
M1 builds the first path from a signal to a closed trade, on the simulator. Twelve places of the frozen
text gave two answers there or none. A developer would have had to choose, and most of them decide money or
an exit. Each one gets one answer, in the document that owns it.

## Decision

1. **CR-42, the maximum hold.** It is `max_hold_minutes`. After a green time stop it is the longer of that
   and time stop plus extension. The extension can lengthen a hold and never shortens one. (13 §4 rule 2)
2. **CR-117, an open trade exits by the values of its receipt.** The four settings of the row become
   NEXT_TRADE. So do `ladder.market_order_wait_ms` and `ladder.round_pause_ms`, which ADR-0041 added after
   the row was written: they steer the same ladder. `protection.slow_retry_s`, the third one of ADR-0041,
   stays HOT, because it paces orders at a venue and ends no trade. 18 now lists every HOT field that can
   act while a trade is open, with its reason. The spread settings stay for the M4 list. (18 §Shields, 13 §4)
3. **CR-128, the loss counted today.** The RiskAuthority's own figure is defined and published on a new
   topic, `risk`, with its limit beside it. A closing fill counts at once and waits for no FINAL receipt. A
   result belongs to the day of its event, not of its report. (30 §4, 19 §2 and §5, 28 §5)
4. **CR-157, templates and Preview.** A template is installed as a DRAFT. Preview with nothing to replay is
   the refusal `NO_SESSION_TO_REPLAY`, never a pass. A result says how many sessions were synthetic.
   (12 §9.5 and §9.11, 19 §3 and §4, 05 §5, 26 §3e)
5. **RV-20, one budget per account and per book.** No account carries the risk of another. Only what a
   wealth plan has in use is summed over accounts. (30 §5, 04 §8, REQ-RSK-005) The block of all entries
   when an account has committed more than its risk capital was already in 30 and 20; 16 §7 now names it.
6. **d, the numbers of the indicators.** Each named value is one fraction, carried in trillionths and read in
   millionths. One rounding (nearest, half away from zero), one root in whole numbers, no value on overflow
   or when a divisor would read as zero. Millionths alone were measured and are too coarse: after 100 flat
   bars Moxy was off by 2.26 and the DI by 66. (11 §5a, 05 §2, 02)
7. **e, the backtest path of M1.** M1 builds the wiring of a backtest without the study command; M3 adds the
   command, the study folder and the registry. Until M2 a Dry Run reads the replay feed. (27, 33)
8. **f, a signal ends with its session.** It is never carried into the next one. (12 §5, 08 T-FSM-340)
9. **g, one event is one item of the journal.** A fill and the order that protects it are in one commit by
   construction and no longer by timing. (10 §2, 04 §5)
10. **h, a waiting value that takes effect voids a preflight token,** and so does every newly applied version.
    The token is bound to the config version and the values in force. (19 §4, REQ-API-006)
11. **i, an entry that rests when the liquidation window opens is cancelled,** if the window would sell its
    position at once; for a manual one the owner gets a message. (13 §5d, 08 T-FSM-341, 17 §3)
12. **j, several strategies on one scanner.** Each ACTIVE one gets a signal and a Decision of its own from one
    fire. "One signal, at most one trade" stays word for word. (12 §9.3, 08 T-FSM-002)

### The cases this record was checked against

| Case | Answer | Where |
|---|---|---|
| A setting of the ladder is changed while a ladder runs | Nothing changes in that ladder, also after a restart | 18 §Shields |
| The maximum hold ends during the extension | The action runs once, when the extension ends | 13 §4 rule 2 |
| An SPXW entry rests when the liquidation window opens | Cancelled until it is dead; what still fills is sold at once | 13 §5d |
| A signal arrives with the last bar of a session | The bar closes at the end, which is outside: `SESSION_CLOSED` | 12 §5 |
| One fill arrives in several pieces | Each piece is one item with its own protective order | 10 §2 |
| Two accounts and a plan share a budget | They do not share it. Each account has its own; the plan sums both and can only lower a size | 30 §5 |
| The daily limit is reached by a loss that is not final | It counts from the closing fill on, with the scheduled fee | 30 §4 |
| A token is held while a waiting setting takes effect | The token is void; the owner runs preflight again | 19 §4 |
| A settlement of yesterday is reported this morning | It belongs to yesterday and takes nothing from today | 30 §4 |
| Nothing moves for 300 bars | ATR reads zero, so Moxy and ±DI have no value and the condition is SKIP | 11 §5a |

### New entries

| What | Entries |
|---|---|
| Transition rows (08) | T-FSM-340, T-FSM-341 |
| Contract (19) | `EVENT topic.risk` (T-API-185); the field `synthetic_sessions` of a Preview result |
| Reason codes (05 §5) | `SESSION_CLOSED` (a reserved name until now), `NO_SESSION_TO_REPLAY`, `RISK_COMMITTED_OVER_CAPITAL` |
| Alert key (17 §3) | `order.entry.cancelled`; the canonical key `order.cancelled.v1` had no short one until now |
| Scenarios (26) | 108 `EXIT_BY_ITS_RECEIPT`, 109 `SESSION_AND_WINDOW_EDGES`, 110 `ONE_FILL_IN_PIECES` |
| Tests that prove more than before | T-RSK-005, T-STU-011, T-STU-032 |

## Readings
Each of these had more than one possible answer. The reason is given, so that a reviewer can overrule it.

| Point | Chosen | Why |
|---|---|---|
| CR-42 | The longer time applies after a green time stop only | The extension exists on that branch only; elsewhere a longer hold would be more exposure than the setting says |
| CR-117 | A position with no receipt takes the values in force when the owner assigns its policy; an exit the owner commands on one without a policy takes those in force when it is accepted | The first half is the row's own text. The second half fills the gap it leaves |
| CR-128 | "Today" is the calendar date in `America/New_York` | All three tradeable instruments trade on that date; "session date" would need one calendar for the whole account |
| CR-128 | A realized gain of today offsets a loss; an open gain does not | 30 §4 said "realized plus open loss" |
| CR-128 | With no price an open position counts as wholly lost here | This only blocks entries. For exits "no price is no breach" stands |
| CR-128 | An entry is refused at the limit, and nothing latches | The stricter side of "against the limit". A latch would be a new control, and CR-67 leaves those to the owner |
| CR-157 | A synthetic session counts for Preview | CR-156 ships one so that a new install can try a template. A Preview approves nothing (16 §8) |
| f | The session means the regular session, and the close of the bar is the time compared | The same rule as for trade windows (12 §4) |
| g | A piece of a fill is an event of its own | The protective order must follow at once and cannot wait for the last piece (REQ-PRT-001) |
| h | Every newly applied value voids a token, also one that has nothing to do with the order | One comparison instead of a list of fields that could be incomplete. The cost is one more preflight |
| i | The cancel is repeated at the pace of `ladder.rung_interval_ms` | 08 paces the other repeated cancels with it |
| d | HV uses the simple move from close to close and no logarithm | A logarithm in whole numbers needs a rule of its own. The reviewer is asked |
| d | VWAP takes `(h + l + c) ÷ 3` of a bar; the first bar has no true range | 11 §5 left both open. The reviewer is asked |
| d | VWAP starts at the regular open, also for SPY and QQQ, on the bars of the frame that is read | 11 §4 and §5 say only "session"; f reads that as the regular session |
| d | `vwap_relation` is not offered on the option strike (12 §9.2) | 11 §5 says "underlying only", so it could never pass there |
| d | DX is taken straight from the averages of +DM and −DM | By way of ±DI it is the same value, but off by up to 5.7 after some 260 bars without directional movement |
| d | `rvol` and `atr_expansion` compare a bar with the average before it | The approved rule catalogue counts one bar more than the average needs |
| d | An average starts from the oldest bar of the retention window, which moves only between sessions | Otherwise the last digit after a restart could differ from the one before it |

- **Settled when the four records were joined.** Committed risk above the risk capital is no longer called a
  defect in every case: a lower equity or a lower `risk.capital_cap` causes it too (20).

## Waits for the owner's yes
CR-39 and CR-55 are the owner's. **Nothing of this section is in the specification.** The mechanism is
written so that the owner can accept or strike each half by itself. The figures are open, as in 18 §Open
figures: no code, test or draft carries a guess in their place, and the task that builds a rule does not start before
its figure stands. Struck, the frozen text stays as it is.

### CR-39 — a held position with no price at all
Today "no price is no breach" (13 §4): a rule that reads a price decides nothing without one, for as long as
that lasts. On a yes this text follows that paragraph:

> **A held position with no price.** While the contract's session is open, the engine measures how long a
> single-leg long under SYSTEM_MANAGED or PROTECTION_ONLY has had neither a fresh bid nor a mark nor a stale
> bid. The time starts again at an engine start and ends at the first price. After
> `shield.no_price_alert_s` CRITICAL `position.no_price` names the position and the time, once. After
> `shield.no_price_exit_s` the stop ladder runs with the reason `<SHIELD>_NO_PRICE`; without a fresh bid its
> first order is the market order (§5). With that setting at "never" no exit is decided, and the position
> stays with its target and its time rules. A price that comes back ends the time and not an exit that has begun.

| Field id | Type | Default | Bounds | Activation |
|---|---|---|---|---|
| `shield.no_price_alert_s` | seconds | open | > 0 | NEXT_TRADE |
| `shield.no_price_exit_s` | seconds or `never` | open | `never`, or more than `shield.no_price_alert_s` | NEXT_TRADE |

With it come T-FSM-342 (the alert) and T-FSM-343 (the exit) in the Shield table of 08, the alert key in 17,
and both fields in 18 §Open figures, set by the owner.

What the owner should weigh:
- A feed that is down for every contract looks the same as one contract without quotes. With a time set,
  each such position is sold at market, unseen, when its time is over.
- An old bid still counts as a price. The hard stop goes on reading it, however old it is, and this rule
  does not start. In practice it covers the time after a start and a contract that never had a quote.

### CR-55 — the largest bid-ask spread per lane
Today no lane judges the width of a quote. On a yes this text joins 12 §4 and the strike selection gate of 12 §5:

> **The width of the quote.** The strike that the selection picked must have a quote with
> `2 × (ask − bid) × 1,000,000 ≤ lane.{lane}.max_quote_spread_pct × (bid + ask)`, in whole numbers, so equal
> passes. It is judged on the execution-qualified quote at the selection and again before dispatch
> (REQ-API-009). A wider quote ends the Decision as SUPPRESSED with `QUOTE_TOO_WIDE`. No neighbouring strike
> is taken in its place (REQ-SIG-018). It judges automated entries only, never an exit or a manual order.

| Field id | Type | Default | Bounds | Activation |
|---|---|---|---|---|
| `lane.{lane}.max_quote_spread_pct` | pct of the mid price | open | > 0 | HOT |

| `code` | `category` | `text` (template) | `evidence_schema` |
|---|---|---|---|
| `QUOTE_TOO_WIDE` | `SIGNAL` | "The gap between bid and ask of {contract} is {spread_pct} of its mid price; this strategy accepts up to {limit_pct}. Nothing to do: the rule kept the strategy out of a contract that is costly to trade." | `{contract: ContractId, bid: Px, ask: Px, spread_pct: Pct, limit_pct: Pct}` |

## What the owner should know before the freeze
- **Two accounts are two budgets.** `risk.capital_cap` holds for each account, so two accounts can together
  commit twice that figure. The owner's daily loss limit still holds over all accounts of one environment.
- **The daily limit does not latch.** When an open position recovers and the counted loss falls below the
  limit, entries are possible again on the same day.
- **Today's gains make room for new entries.** A gain closed today is set against today's losses.
- **Results count from the entry price,** not from last night's value of the position.
- **The limit stops new entries. It does not cap the day's loss:** what is open can still lose more.
- **Two strategies on one scanner can both trade on one fire.** Each entry is judged by the limits by itself.
- **The owner's daily limit has no "off".** The bounds of 18 allow 0, and 0 refuses every entry. Only the
  limit per account reads 0 as off.
- **A new ladder setting does not reach a trade that is open.** For that trade the owner has Flatten and the limit exit.
- **Without a stored session no template can be applied.** Until the first recorded session that is the
  sample day of CR-156, and only for the instruments it holds.

## Consequences
- **Built code that changes: `crates/storage/src/journal.rs`** (M0). Its `append` takes one record as one item
  of the queue, so the records of a fill can fall into two commits today. It needs a hand-over of several
  records as one item with consecutive `seq`, which the writer never splits. The callers in
  `crates/runtime` hand over single records, and an item of one stays valid for them.
- **The measurement of M0** counted a fill as four hand-overs (D-59, reading 6). Its repetition in M2 counts
  one.
- `crates/core` gains the fraction, the rounding and the root of 11 §5a beside its number types, and the two
  reason codes with their refusal paths. Neither changes a type that exists.
- The UI mock works the daily loss out by itself. That code goes when the Dashboard moves to the contract.

## What stays open
- CR-39 and CR-55, above. CR-24, CR-43, CR-58 and CR-60 stay with the owner, and nothing here touches them.
- The definitions behind point d, until the reviewer has answered. A changed definition changes its row in 11 §5a
  and no rule of rounding.
- Over which accounts `risk.max_open_positions` counts. 30 §4 does not say. M1 has one simulated account, so
  the question is due with the M2 list.
- The three groups of spread settings of CR-117, with the M4 list.

## Found while writing this record
None of these is changed here.

- **28 §6 says the liquidity gate is kept and points to 12,** which has none. It is true only after a yes to
  CR-55.
- **12 §9.2 offers `rvol` on the option strike,** where bars built from quotes (11 §4) have no volume.
- **08 T-FSM-003 lets a gate that ends SKIP pass to PROPOSED;** 12 §5 says that SKIP stops the Decision.

## Verification
- `node scripts/check-spec.mjs`. The text of 11 §5a, 13, 30 and 10 is read by a model that did not write it.
- The four worked examples of 11 §5a were computed with whole numbers, and Moxy, DI, RSI and DX were compared with
  exact fractions through flat stretches; the root was compared on 200,000 random cases.
- Scenarios 108 to 110 and the rows named under "New entries" are planned tests; none has run.
