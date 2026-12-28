# The proving plan: 10,000 trades before anyone relies on Intellect V2

**Status:** DRAFT, written on 2026-12-27 from the owner's own words. **Decided:** its place (decision D-81, "Yes, before
real money"): the proving milestone MP comes after M6 and before the first automatic trade with real money (27 §2, ADR-0060).
**Open:** everything else in this file. Its blocks, counts and figures are settled with the task list of MP, which the owner
approves. Until then nothing here binds a task, a test or a figure.

**The goal.** Prove that Intellect does exactly what its screens say, over thousands of trades, restarts and faults, and
find out with honest numbers which strategies are worth real money.

**The most important rule.** One wrong cent, one order too many or one position without protection stops the block. The
cause is found and repaired, a test is added, and **that block starts again from zero.** "999 of 1,000" is not a pass.

## How a trade is counted

| Kind | What it is | What it proves |
|---|---|---|
| **Simulated** | The real engine, recorded real market days, simulated broker. The same commands as the page sends | Rules, fills, faults, accounting. Thousands are possible |
| **Paper** | IBKR paper account, live prices. tastytrade's sandbox tests orders only, its prices are not real | The real broker: slow answers, rejections, partial fills |
| **Real money** | Only after Veera's approval, smallest size | The last difference: real fills and real fees |

A report always keeps the three apart. They are never added up into one number.

## Part 1 — The system

**A. Start, stop, restart, and the switches**
- 200 restarts: normal, crash, power loss, with no position, with an open position, with an order on its way.
- Dry Run → paper → Dry Run, 100 times, and at bad moments: during an entry, an exit, a lost connection.
- Dry Run → Live → Dry Run: first only on the simulator, with real money only in Part 5.
- **Pass:** no order sent twice, none lost, every stop still there. After every restart the app is back in Dry Run.

**B. Brokers and data sources**
- All four pairs: prices from IBKR or tastytrade, orders to IBKR or tastytrade. At least 100 switches between them.
- Switching while flat, while a trade is open, and while a broker is down. Wrong password, expired sign-in, lost network.
- **Pass:** an open trade stays with the broker that opened it. Bars of two sources are never mixed. The screen always names the source.

**C. Config**
- Every setting (179 today): change it, apply it, restart, look again. Then prove in a trade that the engine obeys it.
- The lowest, highest and wrong values. A change while a trade is open.
- **Pass:** 100 % kept, 100 % obeyed. An open trade keeps the settings that the page promises for it.

**D. Option data for the strike scanner (OSS)**
- Every minute of 20 market days: are the bars of every strike in the window complete? Compared with a second source.
- Restart at the open, at noon and near the close; a switch between SPX, SPY and QQQ; the price running out of the window.
- **Pass:** nothing is missing without being shown. Where data is missing, no entry happens. The time to refill is measured.

**E. Scanners and strategies obey their rules**
- Every condition: true, false, exactly on the limit, data missing. Every strategy: built in the Studio, applied, changed, paused, archived.
- 1,000 signals recalculated by an independent program.
- **Pass:** 1,000 of 1,000 the same, and every "no trade" names the right reason.

**E2. No broken piece: every control on every page**
- One list, made from the program itself, of every page, button, field, switch, table and message. Nothing is left out by hand.
- Each one is used in every state it can have: normal, loading, empty, old data, broker lost, engine stopped, refused, locked.
- On macOS, Windows and Linux, with the mouse and with the keyboard alone, in the installed app and not only in the browser.
- One long run: the app stays open for 10 trading days without a restart. Memory, speed and logs stay within their limits.
- **Pass:** every entry of the list has a green test. A control that does nothing is repaired or removed. No page shows an example value.

## Part 2 — The trades

**F. Manual page: 1,000 trades.** SPX, SPY and QQQ, calls and puts, about 167 each.

| What varies | Cases |
|---|---|
| Buy | At a limit, at the market price, cancelled, rejected, partly filled, never filled |
| Sell | Target, hard stop, soft stop, time stop, longest hold, by hand, half by hand, at the close, at expiry |
| Trouble | Lost connection, restart, late or doubled broker messages, a sale made in the broker's own app |

**G. Spreads page: 1,000 trades.** Credit and debit spreads, iron condors, on all three instruments. Also: one leg fills and the
other does not, early assignment (SPY and QQQ), settlement (SPX).

**H. OSS: 1,000 automatic trades. I. Other scanner strategies: 1,000 automatic trades.**

**Accounting, for every single trade of F to I:** an independent calculator works out fills, fees and profit or loss again. Paper trades
are also compared with the broker's own statement. **Pass: the difference is $0.00 every time.**

Of each 1,000, at least 100 run on paper at IBKR, spread over at least 20 market days. The others run on recorded days.

## Part 3 — Finding strategies

**J. The candidates.** 6 to 8, at least two of each kind: normal scanner strategies, OSS strategies, spread strategies.

1. **Register** the idea and its rules before the test. Every variant that is tried is counted.
2. **Search** on older days only. The newest days stay locked away.
3. **Test once** on the locked days, with fees and realistic fills. Below 30 trades on 20 days the result is "not enough".
4. **Walk forward:** the same rules on new days, in Dry Run or on paper.
5. **Choose** by what is left after fees, the largest fall, the losing streaks and the uncertainty.

**More than one type is searched:** steady ones with many small gains, and rare ones with a large gain and a small, fixed loss. Each is
tested alone and then together, because their losing days should not fall on the same day. Every AI model's variants are counted.

**6 to 8 are tested. How many survive is decided by the numbers.** It can be all, two or none. No rule is loosened to reach a count.

## Part 4 — With every wealth plan

**K.** Each strategy that survived is run with all five plans, thousands of times with its days in random order.
- The report says: how often was the goal reached, how long did it take, how deep was the worst fall, how often was the plan broken.
- The plan's books must agree with the trades to the cent.
- A step of 23% is a step of the account, not of a trade: several trades can make one step, one trade can complete several, and a
  loss counts against it. Each of these cases is tested to the cent.

**The order matters: first the strategy must prove itself, then the plan is put on top.** A strategy is never picked because it
reaches $500,000 on past days. Picked that way, the winner is usually the luckiest one, not the best one. A plan's goal stays a
wish to measure against, never a promise.

## Part 5 — Real money, then other users

- **L.** The smallest size, one approved strategy, one broker. Every trade compared with paper. More only on Veera's word.
- **M.** 10,000 trades in all, counted by kind, with no open fault: Veera decides about a release.
- Before other people get it: the terms of the brokers and data providers for passing on such an app, the legal rules (a lawyer),
  signed installers, updates, and help for users. One owner for each install stays the rule.

## When

Most tests grow with their milestone, so faults are found early. The full count is made at the end.

| Milestone | What is proven there first |
|---|---|
| M1 | A, C, E and F on the sample day and the simulator |
| M2 | A, B, D and F with IBKR paper. **Recording of real days begins; Part 3 depends on it** |
| M3 | H, I, J |
| M4 | G |
| M5 | B and F with tastytrade |
| M6 | K |
| **Proving milestone** | All blocks once more, complete, on the version that is to go live |

## What Veera decides

1. **The place. Decided by Veera on 27 December 2026:** the proving milestone comes **before** the first automatic trade with real
   money, so after M6 and before the live part of M7.
2. **Automatic spread strategies.** They are not part of version 2.0 today (decision D-05). Without them, G is done by hand and by
   test programs, and J tests spread strategies only as studies.
3. **The figures of Part 3:** how many new days and trades count as enough.

## What can go wrong with this plan

- **Too little data.** Real recorded days cannot be hurried. Older option data costs money and needs a licence that allows storing.
- **A thousand easy trades prove little.** So the cases are fixed first and spread evenly, and the rare ones come most often.
- **Paper is kinder than real money.** Fills on paper are often better. The reports say so.
