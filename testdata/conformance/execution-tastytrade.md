# tastytrade execution: documentation notes and run sheets

Task M1b-11 of `docs/proposals/2026-12-23-m1b-task-list.md`. Rows T-CONF-001 … 020 and 031 … 033
of 31 §4, with the rows of 31 §5a for tastytrade. Written on 2026-12-24 by Claude Opus 5.6.

**Nothing was run and no broker was contacted.** Each row has a documentation note and a run sheet,
or the reason why no run in M1b can show it. No cell is proposed. The runs are M1b-24, M1b-25 and
M1b-26.

## 1. Must be settled before the first run

| # | Point | Who or what settles it |
|---|---|---|
| 1 | **A usable sandbox account.** The sandbox page says the account tool also makes the customer record, the funded account and the OAuth grant [S1]. The tool's own page says these are "coming next" [S2]. Without a sandbox grant with the scopes `read` and `trade`, nothing here can run | Owner, in M1b-06; else tastytrade API support |
| 2 | **Approval for spreads.** The sandbox account needs an options level and a margin type that allow a vertical and an iron condor. Otherwise the order is refused with `risk_check_failed` [S15] | Run A, step 3 |
| 3 | **Do option orders fill in the sandbox?** Only equity fills were seen. An order with no "equity-based" leg does not fill on arrival, only when a later quote arrives; whether an option counts as equity-based is not said [S1] | Run B, step 9 |
| 4 | **Where prices come from.** Request-based market data answers 502 in the sandbox. One sandbox user with a customer record got a `demo` quote token for a delayed stream; only a stock was seen on it [S1] | Run A, step 4. If there is no quote, the fallback rules of §3.3 hold |
| 5 | **The hour of the daily reset.** Not found: the page says only "every 24 hours" [S1]. It is not needed for steps 1 to 9a of run B, but for everything after them (§3.4) | Run D, in the night after the first fill. If nothing fills there is nothing to watch: then API support |
| 6 | **Hosts the guard allows:** `api.cert.tastyworks.com`, `streamer.cert.tastyworks.com`, and the one host the sandbox names in `dxlink-url`. The production hosts are refused by name | M1b-14, M1b-15 |
| 7 | **What the capture filter must also remove.** An order carries `user-id`, `username`, `cancel-user-id` and `cancel-username`; an account carries `external-id` and other customer ids [S16, S19]. B14 names account numbers and tokens only | M1b-14, M1b-15 |
| 8 | **Quantity 10** in one step of run B (partial fill, B7); at worst 19 contracts are held there (§5, step 13). Everything else is one contract, or two in one change that the venue should refuse | Owner, on reading this sheet |
| 9 | **Failed sign-ins.** Too many of them block the internet address for about 8 hours, and every endpoint then times out [S4]. The number is not published. Because other programs may share the address, the runs stay in the hours the owner allows (B15) | Owner, M1b-03 |

## 2. Sources

All read on **2026-12-24**. A key such as [S5] in this file means that address and that date.

| Key | Address |
|---|---|
| S1 | https://developer.tastytrade.com/docs/sandbox |
| S2 | https://developer.tastytrade.com/docs/sandbox/tools |
| S3 | https://developer.tastytrade.com/docs/guides/idempotency-and-retries |
| S4 | https://developer.tastytrade.com/docs/guides/rate-limits-and-backoff |
| S5 | https://developer.tastytrade.com/docs/concepts/order-lifecycle |
| S6 | https://developer.tastytrade.com/docs/concepts/orders-and-order-types |
| S7 | https://developer.tastytrade.com/docs/guides/stream-account-updates |
| S8 | https://developer.tastytrade.com/docs/concepts/streaming |
| S9 | https://developer.tastytrade.com/docs/authentication/oauth2 |
| S10 | https://developer.tastytrade.com/docs/release-notes |
| S11 | https://developer.tastytrade.com/docs/concepts/positions-and-balances |
| S12 | https://developer.tastytrade.com/docs/concepts/instruments-and-symbology |
| S13 | https://developer.tastytrade.com/docs/guides/multi-leg-spreads |
| S14 | https://developer.tastytrade.com/docs/guides/pagination-and-filtering |
| S15 | https://developer.tastytrade.com/reference/errors |
| S16 | https://developer.tastytrade.com/openapi/orders.yaml |
| S17 | https://developer.tastytrade.com/openapi/transactions.yaml |
| S18 | https://developer.tastytrade.com/openapi/balances-and-positions.yaml |
| S19 | https://developer.tastytrade.com/openapi/accounts-and-customers.yaml |
| S20 | https://developer.tastytrade.com/openapi/instruments.yaml |
| S21 | https://developer.tastytrade.com/asyncapi/tastytrade-streaming.asyncapi.yaml |
| S22 | https://developer.tastytrade.com/docs/concepts/api-versions |
| S23 | https://developer.tastytrade.com/docs/sdks-and-tools/mcp-server |
| S24 | https://developer.tastytrade.com/docs/concepts/accounts-and-customers |
| S25 | https://developer.tastytrade.com/reference/account-status/getAccountsAccountNumberTradingStatus |
| S26 | https://developer.tastytrade.com/docs/guides/place-an-equity-order |

**How they were read.** The parts of S1, S3, S5, S6, S9, S15 to S21 and S26 used here were read as raw
text. The other pages were read through a tool that answers questions about a page. **Could not be
read:** the source of the fill simulator, which S1 names as `tastyworks/market-simulator` version
1.20.0; https://github.com/tastyworks/market-simulator answers 404. What S1 says about fills comes from
that source and, by its own words, was mostly not observed.

## 3. Common setup of all runs

### 3.1 The runs

| Run | Task | Program | Rows | When |
|---|---|---|---|---|
| A, read side | M1b-24 | No order request in its code | 014, 015, 016 (read), 031 | One regular session |
| B, single leg: B-SPX, then B-SPY, then B-QQQ | M1b-25 | Order program | 001 … 005, 007 … 010, 012, 013, 016, 017, 020, 031 … 033 | Each start inside one regular session, 10:00 to 15:30 America/New_York. The first day ends after step 9a (§3.4) |
| C, multi-leg | M1b-26 | Order program | 006, 010, 013, 018, 033 | Same window, on a day of its own; its last dry run at 15:55, its day order until 16:30 at the latest |
| D, flat check, then reset watch | M1b-26 | No order request in its code | 010 (window) | Straight after each B and after C; the watch once, in the night after the first run that had a fill, so that the later runs avoid the hour |

- **Account kind:** sandbox, in every run. There is no read-only setting as at IBKR. Runs A and D ask
  for the scope `read` only: a refresh may ask for a part of the grant's scopes [S9], and changes need
  the scope `trade` [S9].
- **Inside one day.** The reset clears trades, transactions and positions; users and accounts stay
  [S1]. The gate of §3.4 watches for it before every order, and §3.5 says what follows.
- **Market hours only.** Per S1 an order is tried on arrival only in market hours.
- **Headers.** Every request carries a `User-Agent` of the form `product/version`; without it the
  answer is 401 [S15]. Order requests carry `Accept-Version: 20261012`. Without that header version
  20250813 is served, which goes away on or after 2027-04-12 [S10]. For orders, only a header older
  than every version still served gets 406 [S22].
- **Start.** The owner starts B and C through the launcher, after reading this sheet (B6). No program
  starts outside the launcher.
- **Ctrl-C is a halt** in B, in C and in the clean-up program: it opens and closes nothing more, cancels
  what works and says what is open.

### 3.2 Contracts

- Class `SPXW` for SPX, never class `SPX`; `SPY`; `QQQ`. Certification order SPX, SPY, QQQ.
- Expiry: the first one **after** the day of the run, so nothing expires while a run holds it.
- Single leg: the call at the strike nearest to the underlying's level.
- Vertical: that call bought, the call two strike steps above sold.
- Iron condor: put and call sold four strike steps from the level, put and call bought two steps further out.
- The level comes from the sandbox's delayed stream. Without it, the owner types the index or ETF level
  when starting the run and the program takes the nearest strike. No level is written into a note.

### 3.3 Prices, always by rule

Tick sizes come from `tick-sizes` of the nested option chain [S20].

| Name | Rule | Needs a quote |
|---|---|---|
| LOW | A buy at one tick, the smallest price of the class. LOW2 is two ticks | No |
| BUY-IN | Two ticks above the ask. Without a quote: two ticks above our own last fill of that contract, and the very first fill comes from a market buy | Yes, or the fallback |
| SELL-OUT | Two ticks below the bid, never under one tick. Without a quote: two ticks below our own last fill | Yes, or the fallback |
| HIGH | A sell at twice our own buy price, rounded up to a tick | No |
| MID | The middle of bid and ask, rounded up to a tick | Yes |
| MARKET | No price is sent | No |

The live data sign-in is never used for a price (B5), although S1 describes reading production data
beside sandbox orders as a common pattern. A stream value is used in memory and not stored (B10).

### 3.4 Guards

| Guard | Rule |
|---|---|
| Start | Refuses unless the host is the sandbox host, the account is the noted sandbox account, the account is not the noted live account, and the account holds nothing and has no working order |
| Every order | `external-identifier` is the `client_ref` of 05 §1a: `I2` and ten base32 characters. `source` is `m1b-spike`. `time-in-force` is `Day`. `strict-position-effect-validation` is `true` |
| Why strict | By default a `Sell to Close` with no position is routed as `Sell to Open` [S6]. With the flag it is refused [S6, S16] |
| Opening quantity | 1 per leg. Run B: 2 in step 5, 10 in step 13 |
| Closing quantity | At most the position just read, on a contract of this run. No other figure limits it, so that a larger holding can always be closed |
| Number of orders | Run B: at most 18 buys to open per instrument, changed orders included. Run C: at most 7 opening orders, 6 with several legs and the day order of step 9. Cancels and closing orders are not counted |
| Written first | Each request is on disk, with its reference, contract, side and quantity, before it is sent. The order id follows as soon as it is known |
| Hour of the reset | Until it is known, run B ends after step 9a on that day: what is held is sold the same day by step 16, with the reading of steps 14 and 15 beside it. Run C does only its dry runs. Once it is known, no opening order is sent from one hour before it to one hour after it (chosen) |
| One program at a time | An order program and the clean-up program take the same lock before they connect. The one that does not get it stops. The lock ends with its process, so a program that still runs cannot be cleaned up behind its back (shared parts, M1b-14) |
| Sign-in | One failed sign-in ends the program (B15) |
| Refused with 429 | Reads and cancels only: the program waits, doubles the wait, and stops after five tries. An order or a change answered with 429 is not sent again; it counts as refused |

**The gate.** It stands before every new order and every change of an order, closing orders included.
The steps of §5 and §6 do not repeat it. All four must hold:

1. **Nothing is open.** Every earlier order has a terminal status, read by request and not taken from
   the stream. An order that reads `Filled` shows fills for its whole quantity; they may come later
   [S5]. An order refused in the reply counts as ended once today's orders do not show it as working.
2. **The position is known.** It was read after that, and it equals the fills of this run, bought less
   sold.
3. **It is what the step starts from**, the column "Starts with" in §5 and §6. A later order of the same
   step starts from what the one before it should have left. A repeat after an order that did not fill
   starts from what that order started with; if it filled after all, there is no repeat.
4. **No reset.** Every order, transaction and position that the run has read before is still there,
   except a position it closed itself.

The gate waits at most five minutes (chosen). If it does not open, no opening order is sent any more
for that instrument and §3.5 follows. Four cases are set apart:

- **The closing orders of §3.5** need point 1 and a position read after it. Points 2 to 4 may be what
  failed, so they do not hold these orders back. An order that was never found blocks there only a
  further order on the same side of the same contract, so nothing is closed twice.
- **A change** (`PUT`, `PATCH`) needs its own order still working. What that order has filled so far
  counts in point 2, and point 3 does not apply.
- **Step 10 of run B** may have one buy and one sell working together, as row 032 asks.
- **A long leg is sold on its own only when the position shows no short leg** in the same class and
  expiry. The strict flag does not stop such a sale.

**A lost reply**, wanted or not, is a timeout, a dropped connection or **any 5xx answer**; the venue calls
all three uncertain [S3]. The program sends no other order meanwhile. It looks for the order by its
reference, and by contract, side, quantity and time, every ten seconds for five minutes (chosen). Found:
it is the earlier order of the gate. Not found: the run ends by §3.5. It is **never sent again**,
although the venue calls that safe when the order is absent [S3]. Only a cancel may be repeated, after
the order has been read again [S3].

### 3.5 How a run ends flat, and what to do when it died

- **End of run.** Cancel every working order; wait until each has **any** terminal status, since one
  may have filled. Read the positions. Buy back short legs first, then sell long ones, one order at
  a time through the gate, at most the position just read. An order unfilled after five minutes is
  cancelled and tried once more as a market order. If that one does not fill in five minutes either, it is
  cancelled too, and the program waits for its end **before** it stops. It then tells the owner what is
  held. If the end cannot be had, it says that this order may still work; the clean-up program decides.
  At the end run D reads it with a program that cannot send an order.
- **The one exception: the day order of run C, step 9.** If it fills before the close, the contract is sold
  at once, as above. If it fills after the close, no sale is sent: the program says what is held, and the
  reset ends it.
- **A reset in the middle.** S1 names trades, transactions and positions as cleared, not working
  orders. So the same is done: cancel first, then read, then close what is there. The run counts as
  not run.
- **Clean-up program.** The owner starts it after a run that died. It takes the lock of §3.4 first; if
  it does not get it, the first program is alive, and it stops. It reads the requests on disk and today's
  orders. An order belongs to the run if its `external-identifier`, its id, or an id reached
  through `replaces-order-id` or `replacing-order-id` stands there. It then does the same as at the end
  of a run, but it closes with **market orders** only. A close that has not filled after 60 seconds is
  cancelled, named to the owner and not repeated. A close whose end cannot be found is never sent a second
  time. It reports an order or position it cannot match, and does not touch it. If the daily reset has taken
  away a position whose fill stands in a capture, the program cannot show how it ended: it says "not complete"
  until the day after the contract's expiry, and for shares always.
- **By hand.** A web page to trade a sandbox account was not found in the documentation. The owner
  starts the clean-up program again, or leaves it: day orders expire at the close, and the reset
  clears positions within 24 hours [S1]. Run D checks both the next day.

### 3.6 What every run records

The names, order and times of all messages; status and error codes; which fields are present; counts.
For B16, the **acknowledgement time** of each order: from handing the submit to the connection to the
first message that names the order. The reply and the stream message are timed separately; the
earlier one counts.

For CR-188, a time that can check the computer's clock: the `Date` header of each reply and the
`timestamp` of each stream message [S7], against this Mac's clock, less half the answer time for a
reply. The page does not say who sets `timestamp` or when; it counts only if the runs show that it is set
at sending. The time of a fill or of a balance does not count.

## 4. Run A, read side

1. Sign in: `POST /oauth/token` with grant type `refresh_token`, scope `read`.
2. List the accounts. Compare the noted number in memory; record field names only.
3. Read the trading status: closed, frozen, closing-only, options level [S25].
4. Ask once for a quote token. Record `level` and whether `dxlink-url` ends in `/delayed`. If given,
   subscribe to the quotes of one option of each class for ten minutes and record how many came.
5. Read the nested option chains of SPX, SPY and QQQ. Map every contract to a ContractId and back.
6. Open the account stream, `connect`, then a `heartbeat` every 30 seconds.
7. Renew the token at 12 minutes, asked for by two callers at once: one request must go out. Use the
   old and the new token once each. Send the new one with the next heartbeat.
8. Cut the connection without a close. Wait 60 seconds, connect again, read orders, positions and
   transactions.
9. On a second connection send no heartbeat. Record when and how it ends; stop after 15 minutes.
10. Use one expired access token once and record the refusal. Whether such a refusal counts towards the
    block of §1, point 9, was not found; so it happens once and last.
11. Read the balances every 60 seconds through the session, and record every balance message.

**Flat:** the program cannot send an order. **Died:** nothing to clean up.

## 5. Run B, single leg

"Wait" means until the terminal status, at most five minutes; an order still working then is
cancelled. The gate of §3.4 stands before every order. If step 9 gives no fill, steps 9a to 13 and 15
are left out for that instrument, and their rows keep the reason of §7. An instrument whose first day
ended after step 9a goes on from step 9 on a later day. There is no step 8.

| Step | Starts with | What is sent | Price | Rows |
|---|---|---|---|---|
| 1 | 0 held | Limit buy to open, 1. Then look it up by id, in today's orders and in the search | LOW | 001, 005, 008, 009 |
| 2 | 0 held | Replace it: `PUT`, the whole original body, only the price changed, a new `external-identifier`. If that is refused and the order still works, once more with the original identifier | LOW2 | 004, 008 |
| 3 | 0 held | Edit the new order: `PATCH`, only the price changed | LOW | 003, 008 |
| 4 | 0 held | Wait until it is live. Drop the stream. Cancel by request. Connect again after 60 seconds | — | 005, 012, 016 |
| 5 | 0 held | A new limit buy, 1. `PUT` with quantity 2 in the legs and the identifier that step 2 showed to be accepted: **the change the venue must refuse**. Then cancel whatever works | LOW | 003, 005 |
| 6 | 0 held | A buy with price effect `Credit`: **the order the venue must refuse**; documented code `cant_buy_for_credit` | LOW | 001, 008, 009 |
| 7 | 0 held | Cancel an order that is already cancelled; documented code `cannot_update_order` | — | 005 |
| 9 | 0 held | **Fill probe.** Limit buy, 1. Wait; if it ends unfilled, price again, three tries in all. Then one market buy | BUY-IN; MARKET | 001, 007, 008, 010, 013, 031 |
| 9a | 1 held | Dry run of an OCO pair, a limit sell and a stop sell, 1 each (`complex-orders/dry-run`). Nothing is routed | HIGH; stop trigger one tick | 017 |
| 10 | 1 held | Limit buy, 1, and beside it a limit sell to close, 1. Then cancel both | LOW; HIGH | 032 |
| 11 | 1 held | Limit sell to close, 1. If it filled: a limit buy, 1. Then a **market sell** to close, 1 | SELL-OUT; BUY-IN; MARKET | 001, 002, 013 |
| 12 | 0 held | Drop the stream. Limit buy, 1, and close the request connection **without reading the reply**. Wait 60 seconds. Connect again. Then the rule for a lost reply | BUY-IN | 008, 009, 010, 016 |
| 13 | 1 held, or 0 | Sell what step 12 bought. Then, **only from 0 held**, a limit buy of **10**. If a part fills and the rest works: one `PUT` with the price LOW, then cancel the rest. Only on the first instrument that fills | SELL-OUT; MID; LOW | 004, 007, 012 |
| 14 | — | Read every cancelled order again, each minute until the run ends | — | 012 |
| 15 | — | Read the transactions each minute from the first fill on; read the balances every 10 seconds for ten minutes after step 9a, while 1 is held | — | 010, 013, 031 |
| 16 | any | End flat (§3.5) | SELL-OUT; MARKET | all |

If step 5 or 6 is accepted against the documentation, it is a buy at one tick that the program cancels.

### 5.1 The worst case of each step

Counted with a fill during the cancel, a partial fill, a lost reply, a program that dies at the worst
moment, and a venue that keeps to its documentation. "Works" is what a dead program leaves behind.

| Step | Held at most | Works at most |
|---|---|---|
| 1, 4, 6 | 1 | 1 buy at one tick |
| 2, 3 | 1; a fill of the original aborts the replacement [S16] | 1 buy at one or two ticks, the replacement waiting behind it |
| 5 | 2, and only if the forbidden quantity is accepted | 1 buy, of 2 in that case |
| 7, 9a, 14, 15 | What the step before left | Nothing new |
| 9 | 1; no second try before the first is dead | 1 buy, at last without a price |
| 10 | 2 if the buy fills, 0 if the sell fills | 1 buy and 1 sell |
| 11 | 1 | 1 order; never two sells |
| 12 | 1 | 1 buy that the program may not know of. If it is not found, the run ends |
| 13 | **19**: up to 9 of the original, then a replacement that repeats the full quantity of 10 [S16]. By the documentation a fill aborts it; whether a fill from before the request does so too is not said. At LOW a fill of it is not expected | 1 buy of 10 |
| 16 | What was held | 1 sell, at most the position read |

- **A reset at that moment.** The position is gone and a working order may stay. A buy that stays can
  open what the row says. **A sell that stays can open a short of 1** (steps 10, 11, 13), in step 16 of
  the quantity being closed: whether the strict flag is checked again at the fill was not found. §3.5
  cancels first and buys a short back. While the hour is unknown, step 16 is the only one that sells.
- **If the venue breaks its word** and a replacement works before the original is dead: 2 held in
  steps 2 and 3, 3 in step 5, 20 in step 13.

## 6. Run C, multi-leg

SPX first. An order that does not fill in five minutes is cancelled; if it ends unfilled, the same is
tried on SPY, then on QQQ, inside the limit of six opening orders with several legs. Step 9 is the
exception to both. The gate of §3.4 stands before every order. "Spread" below is one contract of each leg.

| Step | Starts with | What is sent | Price | Rows |
|---|---|---|---|---|
| 1 | 0 held | Dry run of the vertical with **today's** expiry. Nothing is routed | One strike distance less one tick, `Debit` | 006 |
| 2 | 0 held | Dry run, then submit, of the vertical, one order, two legs, 1 each | Net MID and two ticks. Without a quote: the strike distance less one tick, `Debit` | 006, 007 |
| 3 | 1 long, 1 short | **Buy to close the short leg**, 1. Read the position again, after the last fill | BUY-IN for the leg, or MARKET | 018 |
| 4 | 1 long, **no short** | Sell to close the long leg, 1 | SELL-OUT, or MARKET | 010 |
| 5 | 0 held | Dry run, then submit, of the iron condor, one order, four legs, 1 each | Net MID less two ticks, never under one tick, `Credit`. Without a quote: one tick, `Credit` | 006 |
| 6 | 2 long, 2 short | Close it with one order of four legs. If it ends unfilled: leg by leg, both short legs first | Net MID and two ticks, `Debit`; without a quote the strike distance less one tick | 006 |
| 7 | 0 held | Read the transactions and the total fees of the day | — | 010, 013 |
| 8 | 0 held | After run D: the dry run of step 1 at 15:30, 15:45 and 15:55 (chosen), for the code `too_close_to_expiration` | As step 1 | 006 |
| 9 | 0 held | Straight after step 8: limit buy to open, 1, the single leg of §3.2 in SPXW, left working until its session ends by itself. Read it each minute. If it still works at 16:25, cancel it and wait for the end. If it fills: §3.5 | LOW; SELL-OUT | 033 |

If step 3 does not fill as a limit order, it is sent once more as a market order. If the short leg is
still open then, step 4 is not sent and §3.5 follows.

| Step | Held at most (worst case, counted as in §5.1) | Works at most |
|---|---|---|
| 1, 7, 8 | 0 | Nothing |
| 2 | 1 spread; the loss is limited to its debit | 1 order of two legs |
| 3 | 1 spread, or 1 long leg once the buy filled | 1 buy to close |
| 4 | 1 long leg | 1 sell |
| 5 | 1 condor; the loss is limited to the wider strike distance less the credit | 1 order of four legs |
| 6 | 1 condor, or what is left of it; never more short legs than long ones | 1 closing order, of four legs or of one |
| 9 | 1 call, if the order fills at one tick, which is not expected. Before the close it is sold at once; after it, no sale is sent and it stays until the reset | 1 buy at one tick, or 1 sell; a dead program leaves it, and it ends with the session |

A leg may show its fill later than another although the order is `Filled` [S5]; the gate waits for all of
them. A lost reply leaves the holding as it is, and nothing is sent until the order is found.

**Not excluded:**

- **One leg fills alone.** That a multi-leg order fills whole or not at all is only read from the
  simulator's source [S1] and was never seen. The table above assumes it. If the order is not `Filled` and
  the position shows a short leg without its long leg, the program cancels the rest at once and goes to
  §3.5: **the short leg is bought back first**. Until then 1 short leg can stand alone in step 2, and 2 in
  steps 5 and 6.
- **A reset** clears the position and may leave a closing order. In step 4 it can open a short of 1; in
  step 6 the four-leg order can open the condor the other way round, 2 long and 2 short. §3.5 then closes
  it, short legs first.

**Ends** flat as in §3.5. **Run D** reads orders and positions with the scope `read` straight after
step 7 and again after step 9. In its night watch it reads the transactions every ten minutes until the
list is empty. That is the hour of the reset, to ten minutes.

## 7. The rows

For every row that needs a fill, one reason holds if step 9 of run B fills on no instrument: **the
sandbox does not fill option orders; M5** tests it, with a live order that the owner approves (B4).

### T-CONF-001 — LMT buy and sell

**Documentation.** An order needs `order-type`, `time-in-force` and legs; a limit order also `price`
and `price-effect` [S16]. A buy must be a `Debit`, a sell a `Credit` [S6]. Refusal comes in two
forms: the submit fails with 422, `preflight_check_failure` and a list of codes [S15], or an accepted
order later becomes `Rejected` with `reject-reason` [S5, S16].

**Run B, steps 1, 6, 9, 11.**

| 26 §2a asks | Observed |
|---|---|
| Accepted, acknowledged | The submit reply holds an order id; statuses in order |
| Filled or left working at the stated price | Status, `remaining-quantity`, fill count; whether the fill was at the limit or better (yes or no, never the price) |
| Reported with its native identity | The same `id` in reply, stream and lookups |
| Which codes that carry an order id are terminal | Whether a 422 leaves an order id behind and shows in today's orders; whether `Rejected` carries `terminal-at` |
| Whether trying again can help, for each terminal code (31 §5a, ADR-0041) | Temporary or permanent: our own classification, made from the recorded code or `reject-reason` and the step that caused it. No order is sent for it |

**LIMITED:** accepted and filled only for some class or time in force. **UNSUPPORTED:** limit orders on
options are refused by rule. **Unclear:** the simulator fills at its rounded mid, not at the limit [S1].

### T-CONF-002 — MKT sell

**Documentation.** A market order has one leg only, carries no price and may not be `GTC` [S6]. A price
on it gets it rejected [S16]. An opening market order is refused when the market is closed [S15]. A rule
for market orders on index options: not found.

**Run B, step 11.** Observed: acceptance, statuses, fill, time to fill, and every warning or code.

**LIMITED:** the venue refuses at some times or for some class; the restriction is the policy.
**UNSUPPORTED:** refused in every try.

### T-CONF-003 — Change a working order in place

**Documentation.** No in-place change was found. There are two requests, and both work by replacement:
`PUT` "Cancel-replaces a live order with a new one" [S16]; `PATCH` edits "by replacement" [S16]. Only
`price`, `order-type` and `time-in-force` may change, so **a quantity cannot be changed**. Any fill of
the original aborts the change [S16]. An order names `edited`, `replaces-order-id` and
`replacing-order-id` [S16]. That `PATCH` gives a new id is not said in words.

**Run B, steps 3 and 5.**

| 26 §2a asks | Observed |
|---|---|
| Price and quantity change keep one native order | The `id` before and after `PATCH`; the code of the refused quantity |
| A fill during the change is reported once | Not provoked: the test order stays at one or two ticks. Watched in step 13 |
| Never two orders able to fill for one quantity | The end time of the old order against the live time of the new one |
| The quantity of a modify is the order's total | Does not arise if the quantity cannot be changed |

**UNSUPPORTED:** `PATCH` gives a new id. **LIMITED:** it keeps the id, for price only. See §8, X1.

### T-CONF-004 — Broker cancel-replace in one request

**Documentation.** One `PUT`. The original becomes `Replace Requested`; the replacement waits as
`Contingent` and is routed only after the exchange confirms the original as `Cancelled` [S5]. A fill
of the original aborts it [S16]. The body holds all legs of the original; whatever is not price, type or
time in force must match it [S16]. So a new `external-identifier` may be refused, although the body has
that field [S16]. This is why step 2 tries both.

**Run B, step 2; step 13 on a partly filled order.**

| 26 §2a asks | Observed |
|---|---|
| One request cancels and replaces | One request sent; both orders end as documented |
| The old one cannot fill once the new one can | `terminal-at` of the old against `live-at` of the new, and the order of the stream messages. **A race with a fill cannot be provoked** in a simulator; the note says so |
| Both identities are reported | `replaces-order-id` and `replacing-order-id`; which `external-identifier` each order carries |

**LIMITED:** works, but not on a partly filled order, or only with the original identifier.
**UNSUPPORTED:** refused with the new **and** with the original identifier. Evidence only: it switches no
mode on (31 §4). See §8, X2.

### T-CONF-005 — Cancel, with terminal confirmation

**Documentation.** The reply shows `Cancel Requested`; `Cancelled` follows when the exchange confirms
[S5, S16]. A cancel of a finished order answers 422 [S16] with `cannot_update_order` [S15]. An order
has `cancelled-at` and `terminal-at` [S16].

**Run B, steps 4, 5, 7.** Observed: `Cancel Requested` and `Cancelled` as two reports; the time between
them, against the 2,000 ms of `protection.replace_gap_max_ms`; `cancellable` going false; the code of
step 7; the final filled quantity the ended order reports, after step 13 too (31 §5a).

**LIMITED:** the end is seen only by asking, not on the stream. **UNSUPPORTED:** the two states cannot
be told apart.

### T-CONF-006 — Native multi-leg order and leg mapping

**Documentation.** Up to four legs per option order; no symbol twice [S6]. One net `price` with
`price-effect` [S13]. An order with two or more legs cannot be a market order [S15]. Each leg has
its own `fills`, with `ext-group-fill-id` among the fields, undescribed [S16]. A separate report for
the combination: not found. An opening sell is refused some time before the close on the day of expiry
(`too_close_to_expiration`); the length of that time is not published [S15].

**Run C, steps 1, 2, 5, 6, 8.** Steps 1 and 8 compare the same dry run in the morning and near the close:
the code appears at 15:30, 15:45, 15:55 or not at all.

| 26 §2a asks | Observed |
|---|---|
| One combination order | One order id for two and for four legs |
| Each leg's execution reported and mapped | Each leg has fills; its symbol maps to the right ContractId |
| The net price is honoured | Computed in memory from the legs, against the limit: yes or no |
| A combination report is told apart | Whether any message or transaction stands for the whole; whether legs share `ext-group-fill-id` |

**LIMITED:** verticals only, or not near the close. **UNSUPPORTED:** multi-leg option orders are refused.
**If accepted but unfilled:** the note shows acceptance and leg structure; the fills wait for M5.

### T-CONF-007 — Partial fill events

**Documentation.** A leg has `quantity`, `remaining-quantity` and a list of `fills`, each with `fill-id`,
`ext-exec-id`, `quantity`, `filled-at` and `destination-venue` [S16]. Every stream message holds the
whole order, never a difference [S7]. The order may read `Filled` before each fill is processed [S5].
The simulator's available size is the smaller of bid and ask size. A larger order fills in steps and
**reports the average price**; a limit order stops at its limit [S1].

**Run B, step 13 (quantity 10); every other fill.** Observed: the number of fills against the number of
messages; each `fill-id` seen once; the sum of the fills against the quantity; any `Filled` whose fills are
still incomplete, and for how long.

**LIMITED:** each part is a fill of its own, but its `fill-id` differs between two reads.
**UNSUPPORTED:** no id per fill. **No evidence about the venue:** if 10 fill at once, or if the steps arrive
as one fill at an average price, which is how the simulator is built. The row then waits for M5.

### T-CONF-008 — Order identity echoed

**Documentation.** The request body takes `external-identifier`; the order object returns it [S3]. It is not a
key against duplicates: a repeated value does not stop a second order [S3]. `ext-client-order-id` is
the venue's own field and is never sent [S3]. The order schema lists `external-identifier` [S16]. The
transaction schema does not; it has `order-id` [S17]. A length limit: not found. The venue's example has
24 characters [S26]; ours has 12.

Rule 1 of 05 §1a and 26 §2a ask for the reference on every status **and execution**. A transaction does
not carry it, so **the row cannot be CERTIFIED as written**, whatever the run shows.

**Run B, steps 1, 2, 3, 6, 9, 12.** Each answer is yes or no, and "yes" means without one exception in
the run:

| Question | Yes means |
|---|---|
| a. Accepted? | The submit reply of step 1 holds an order id and the reference |
| b. On every status? | Every `Order` message of every order holds it. The refused order counts only if it has an id |
| c. In every lookup? | By id, in today's orders and in the search, for a working, filled, cancelled and replaced order |
| d. Does every execution name an order id? | Every fill stands inside an order object that holds the reference, **and** every transaction of type `Trade` has an `order-id` that is the id of such an order |
| e. After a replace and an edit? | The new order holds a reference of ours: the one sent with the change, or the original's |
| f. Unchanged? | Equal, character by character |

The criterion, fixed before the run:

| Answers | The row | What follows for 05 §1a |
|---|---|---|
| a to f yes | **LIMITED**, with the policy "an execution is joined by its order id to the order that carries our reference" | With the policy, `client_ref` is sent and `lookup` is `BY_CLIENT_REF` |
| Only e is no | **LIMITED**, with that policy, and a replaced order is followed by its id | The same: the engine changes orders here by cancel and place (13 §3) |
| a is yes; b, c, d or f is no | **LIMITED**, with the policy `HISTORY_ONLY` | Rules 2 and 3 |
| a is no | **UNSUPPORTED** | Rules 2 and 3 |

- **The first policy goes further than rule 1 as written.** So by 31 §2 it is written as proposed, and
  rules 2 and 3 hold until it is adopted.
- **How soon it can be found** is measured in step 12, from the submit until today's orders show it. A
  lookup made too early finds nothing, and that is no proof.

### T-CONF-009 — Lookup by our id

**Documentation.** No request finds an order by `external-identifier`: the search takes dates, status,
symbol, instrument type, paging and sort [S16]. **So finding it means listing orders and matching the
field.** Today's orders hold every order made or changed in the trading day, in any status [S16]. The
search needs `start-date` or `start-at`, or it answers 400 [S10]. Its dates go by the last change, in
US Eastern time [S14]. A page holds at most 200 orders [S16]. The venue recommends this lookup
after a lost reply [S3].

**Run B, steps 1, 6, 9, 12, and the end of the run.** Observed: the order itself with final status and
filled quantity, for a working, filled, cancelled, replaced and refused order; in both lists; again
after the reconnect; all pages read; the number of orders found against the number sent.

**LIMITED:** complete only for the current day, or an order appears late (policy: the wait measured in
step 12). **UNSUPPORTED:** some finished order is missing.

### T-CONF-010 — Execution history recovery

**Documentation.** Fills are in the order [S16] and in the transactions, which filter by date and type,
at most 2,000 a page [S17]. A transaction has `executed-at` and `order-id`, the order that produced it
[S17]. It also has `exec-id`, `ext-exec-id` and `ext-group-fill-id`, without a description [S17]. How far
back it goes: not found [S14].

**Run B, steps 12 and 15; run C, step 7.** Observed: the fill made while the program was away is found; which
id is the same in the fill and in the transaction, for the ExecKey of 05 §1; the count is complete;
the time until the transaction appears.

**Not shown in M1b:** a window longer than one day, because of the reset. **M5.**
**LIMITED:** found only through the order. **UNSUPPORTED:** a fill cannot be recovered.

### T-CONF-011 — Execution corrections and busts

**Documentation.** A transaction has `reverses-id`, without a description [S17]. The only mention of a
bust found is that a promotion's counter may fall after one [S17]. How a correction reaches the order,
its fills or the stream: not found.

**No run can show it.** Neither can be provoked, and the reset leaves no later day. **Milestone: M7**, live
use (ADR-0039); the adapter watches for one from M5 on. Runs B, C and D record any transaction with
`reverses-id`.

### T-CONF-012 — Late fill after a confirmed cancel

**Documentation.** `Cancelled` is a final status with no further updates [S5]. That a fill after it is
impossible is not said.

**No run can force it.** Run B, steps 4, 13 and 14, watches every cancelled order until the run ends: status,
fills, `updated-at`. **Milestone: M7**, live use (ADR-0039); the adapter watches for one from M5 on.

### T-CONF-013 — Commission reports

**Documentation.** A fill has no fee field [S16]. The submit reply and the dry run hold an estimate,
`fee-calculation` [S16]. The transaction holds `commission`, `clearing-fees`, `regulatory-fees`,
`proprietary-index-option-fees` and `is-estimated-fee`, "Whether the fees on this transaction are
estimated rather than final" [S17]. A total per day can be asked for [S17]. When an estimate becomes
final: not found. See §8, X11.

**Run B, step 15; run C, step 7** (row 9 of 31 §5a). Observed: that no fill carries a fee; the time from
fill to transaction; which fee fields are present for SPXW, SPY and QQQ; `is-estimated-fee` at first and at
the end of the run; whether transactions and the day's total agree (yes or no).

**Not shown in M1b:** fees that arrive or change on a later day. **M5.**
**LIMITED:** fees come, but nothing says when they are final (policy: the fee timeout, T-FSM-017).
**UNSUPPORTED:** no fee per execution or order.

### T-CONF-014 — Option contract mapping

**Documentation.** Orders use the OCC symbol: root padded to six characters, `yymmdd`, `C` or `P`, strike
times 1000 in eight digits; the spaces count [S12]. The page shows `SPXW` as a root [S12]. The stream
uses another symbol, `streamer-symbol` [S20]. The nested chain gives `root-symbol`, `settlement-type`,
`expiration-type`, `shares-per-contract` and both symbols per strike [S20]. That the SPX chain holds
`SPXW`: not found in words.

**Run A, step 5.** Observed: for every contract of the three chains, symbol → ContractId → symbol gives the
same text; no two symbols give one ContractId; `SPX` and `SPXW` stay apart on a day that has both; a
strike with a fraction; chains that are not `Standard` counted and refused; a planted conflict refused.

**LIMITED:** one class cannot be mapped both ways. **UNSUPPORTED:** a class is missing. See §8, X3.

### T-CONF-015 — Sign-in and re-authentication

**Documentation.** OAuth2 only; the older session sign-in ended with release 20260211 [S9, S10]. An
access token lasts 15 minutes. **A refresh token does not expire and is not replaced on use** [S9].
Regenerating the client secret ends every active grant [S9]. Sandbox and production credentials do
not work for each other [S1]. A daily restart: not found; the sandbox has its reset [S1].

**What tells the sandbox from a live account (CR-48).** No field was found: the documentation names the
host only [S19, S24]. Hints: quote token `level` `demo` against `api`, and `MARKET_SIMULATOR_A` as
`destination-venue` of a fill [S1].

**Run A, steps 1 to 4, 6, 7, 10.** Every message of the account stream carries the access token, and a
new one can be given on the open connection [S8]. Observed: sign-in; one renewal for two callers;
whether the old access token still works after a renewal; the reply to an expired one; whether the
stream needs the new token, and what happens when it is not sent; which environment hints are there.

**LIMITED:** the stream drops at each renewal. **UNSUPPORTED:** renewal needs the owner.

### T-CONF-016 — Reconnect and resync

**Documentation.** The stream takes `connect` with the account numbers, then a `heartbeat` every 2 seconds
to 1 minute [S7]. Without heartbeats the server may close it; after how long is not said [S7]. Messages
sent while away: nothing about a replay was found. A sequence number: not found.

**Run A, steps 8 and 9 (CR-50); run B, steps 4 and 12.** Observed: how a dead connection shows and
after how long; whether missed messages come again; open orders, executions and positions after the
reconnect against the state expected; **no submit is sent twice**, counted in the capture.

**LIMITED:** the stream does not replay, and the requests fill the gap. **UNSUPPORTED:** the state cannot
be rebuilt.

### T-CONF-017 — Native OCO or broker-side stop

**Documentation.** `Stop` and `Stop Limit` exist; so do OCO, OTO and OTOCO as complex orders [S6]. A stop
market order on an option cannot be `GTC` or `GTD` [S15].

**Run B, step 9a: a dry run only**, for information, with one contract held; without it the strict flag
would refuse the pair for that reason alone. Observed: accepted or refused, with codes. A live pair is
not sent: two sells for one held contract are more than the rule of the spike allows, and the engine
does not use it (13). **UNSUPPORTED** is a possible and harmless end (27 §2).

### T-CONF-018 — Buy-to-close of one leg of a spread

**Documentation.** `Buy to Close` is an action of its own [S6]. Closing more than held is refused
(`cannot_close_more_than_existing_position`) [S15]. Positions show quantity and direction; one that is
closed has quantity 0 and is purged overnight [S11]. How soon a position follows a fill: not found.

**Run C, steps 3 and 4.** Observed: the buy closes the short leg and nothing else; the fresh query, asked
after the last execution, shows the short leg gone and the long leg unchanged; the delay from fill to
position; `updated-at` of the position.

**LIMITED:** the position lags (policy: how long the query waits). **UNSUPPORTED:** a single leg cannot be
closed. Automatic buyback needs CERTIFIED here (REQ-SPR-012).

### T-CONF-019 — Expiry

**Documentation.** `Receive Deliver` is one of the transaction types; the sub-types include
`Assignment`, `Exercise` and `Expiration` [S17]. A sub-type for cash settlement of an index option, and
when any of them arrives: not found.

**No run can show it.** The sandbox is reset every day, and M1b-26 ends flat. **Milestone: M5.**

### T-CONF-020 — Rate and pacing limits for orders

**Documentation.** No number is published for requests; only "reasonable thresholds" [S4]. Too many
give 429, without a header that names a limit or a wait [S4]. The same page and [S23] say the venue's own
command server respects published ceilings per second and endpoint and 50 a second in all; the
ceilings are not listed, and S4 offers this as a default for a client, not as a limit of the venue.

**No run provokes it** (B8: a number must be published). Every run records any 429, with the number of
requests in the last second, ten seconds and minute. **Reason:** no published limit. **Milestone: M5**,
for the pacing the adapter declares (REQ-A-031), and only if the venue has given a number by then. The
owner may ask API support for one in writing.

### T-CONF-031 — Account summary and its refresh

**Documentation.** `GET /accounts/{account_number}/balances` gives `net-liquidating-value`,
`derivative-buying-power` and `updated-at`, "Timestamp when the balance was last updated" [S18]. The stream sends the
whole balance when it changes [S7, S21]. How often it changes: not found.

**Run A, step 11; run B, step 15.** Observed: both values and the time are present; whether `updated-at`
moves **while nothing happens in the account**; the interval between two values while a contract is held; the delay from a
fill to the first new balance; the distribution of the intervals, against the shipped 30 s of
`venue.tastytrade.account_summary_max_age_s` (B16).

**LIMITED:** a value without a usable time (policy: receive time). **UNSUPPORTED:** no net liquidation
value or buying power. See §8, X6. A practice account's timing is not a live account's.

### T-CONF-032 — A sell accepted while a buy on the same contract works

**Documentation.** Two refusals exist that may apply [S15]: `illegal_buy_and_sell_on_same_symbol`, "Cannot
buy and sell against the same symbol", and `cannot_close_against_more_than_existing_position`, given when
a closing order for the symbol already works. Whether the first looks at one order or also at orders
that already work: not said.

**Run B, step 10.** Exactly one contract is held and at most one sell exists. Observed: the sell is accepted
and live beside the buy, or refused with its code; then both cancelled and dead, and the held quantity
read again before any other sell.

**LIMITED:** accepted only in some state of the buy. **UNSUPPORTED:** refused; the code goes to the rule
that CR-36 still has to write.

### T-CONF-033 — Day order for every order class

**Documentation.** `Day`: "Works until filled or the market closes" [S6]. An unfilled day order becomes
`Expired`, a final status that the venue sets by itself [S5]. A market order may not be `GTC` [S6]. The
page's example with several legs is a `Day` order [S6]. In which sessions a `Day` order works beyond that:
not found.

**Every order of the spike is sent with `Day`** (§3.4). **Run B, steps 1, 9 and 11; run C, steps 2, 5
and 9.**

| 26 §2a asks | Observed |
|---|---|
| A limit, a market and a combination order are accepted as day orders | Limit: run B step 1. Market: run B steps 9 and 11. Combination: run C steps 2 and 5. The `time-in-force` that the order gives back |
| How the venue names it, and in which sessions it works | `Day`; the time the order of step 9 ended, against the close of SPXW |
| The status of an unfilled one at the end of the session | Run C, step 9: the status, `terminal-at`, the filled quantity, and whether the stream reports it |

**LIMITED:** one class takes no `Day` order, or it ends at another time than the session; the policy names
it. **UNSUPPORTED:** a limit `Day` order is refused. If the hour of the reset is unknown or near the close,
step 9 is not sent and that item waits for M5.

## 8. Contradictions between the documentation and the frozen specification

For the owner. Nothing is resolved here. **X7 comes first:** it is the one that can open a position nobody
asked for. X7, X9 and X10 are gaps in the specification, the others are differences.

| # | The documentation says | The specification says | Place |
|---|---|---|---|
| X7 | A close without a position is turned into an opening order, unless `strict-position-effect-validation` is `true`; its default is `false` [S6, S16] | No rule names the flag. **The product's adapter needs it on every order it sends.** Without it, a sell that arrives after the position is gone opens a short option. A replace request takes the complete original body, so the flag is sent with it; the schema does not list it, nor does it list `legs` [S16]. The returned order does not show the flag, so reading cannot show whether it was kept [S16]. The edit request says nothing about it. The spike changes only buys, so no short can come from that here. It must be known before `BROKER_CANCEL_REPLACE` is ever used for a sell | 13 §3, 08 §Order |
| X1 | No in-place change: both change requests replace the order, and a quantity cannot be changed [S16] | T-CONF-003 may therefore end UNSUPPORTED here. Only rows 004, 017 and 029 may do so without holding an exit that asks for certified cells (M7 does; M5 asks for a filled matrix). Yet the engine changes orders here by cancel and place and does not need the row | 27 §2 ("Certified" in the exit criteria), against 31 §4 and 13 §3 |
| X2 | The replacement is routed only after the original is confirmed cancelled, and any fill of the original aborts it [S5, S16] | The mode expects the venue to reduce the replacement by the fills that raced. By the documentation the replacement is dropped, not reduced. That it counts as two sells is the open point there | ADR-0012, 13 §3 |
| X3 | One contract has two native symbols: the OCC symbol for orders, the stream symbol for data [S12, S20] | A ContractId with two native ids at one venue is refused (`CONTRACT_MAPPING_CONFLICT`); the example for tastytrade is the stream symbol, which orders do not take | 05 §1 (VenueContractRef), 05 "Venue mappings" |
| X4 | The refresh token is used again and again; the session sign-in is gone [S9, S10] | "Single-use token"; "session and refresh tokens"; concurrent refreshes invalidate the token | 17b L-21, 31 §4 T-CONF-015, 02 (tastytrade) |
| X5 | The client's own free text is `external-identifier`; `source` is a second one [S6, S16] | The reference is `I2` and ten characters, and the fence marker is an order reference prefix `IV2-<install_id>`. One field cannot hold both forms | 05 §1a against 21 §3 |
| X6 | `updated-at` is when the balance was last updated [S18]; in a quiet account it may stand still | A summary older than 30 s blocks entries. Whether its age counts from the venue's time or from receipt is not said; the venue's time is named only for putting losses in order. From the venue's time, a quiet account would be blocked | 30 §3, 18 `venue.{venue}.account_summary_max_age_s` |
| X9 | An administrator can end an order as `Removed` or `Partially Removed` [S5] | No order state answers to them | 08 §Order |
| X10 | An opening sell is refused near the close on the day of expiry; the time is not published [S15] | 0DTE spreads have no such limit | 14, 31 §4 T-CONF-006 |
| X11 | A fill has no fee field; fees are on the transaction [S16, S17] | "Fees on the fill and the transaction" in one place, "not on the fill" in the other. The documentation agrees with the second | 31 §4 T-CONF-013, against 31 §5a |

The venue's pages disagree with each other on two points: what the sandbox tool can do (S1, S2), and whether
ceilings per endpoint are published (S4, S23).
