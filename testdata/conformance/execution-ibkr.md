# IBKR execution: documentation notes and run sheets

Task M1b-09. Rows T-CONF-001 … 020 and 031 … 033 of 31 §4, with 31 §5a. Written 2026-12-24, corrected the same day after
an independent review, then brought in line with D-54, ADR-0040 and ADR-0043.

**What this is.** For each row: what the documentation says, and the exact plan of the run that will test it. Nothing
has been run and no broker was contacted. No cell is proposed. The evidence notes (task list §5) are added after the
runs. A price is always a rule, never a number.

**How the pages were read.** On 2026-12-24, through a tool that returns an extract of a page, not the page itself. The
strict review (M1b-13) checks each statement at its address. "Not found" means: not in any page listed in §1. "Chosen"
marks a figure that no source gives and this sheet sets before the run.

## 1. Sources

All read on 2026-12-24. Three kinds, and they do not weigh the same.

**G: IBKR's current guides.**

| Key | Page | Address | Page date |
|---|---|---|---|
| G1 | IB Gateway, API settings | https://www.ibkrguides.com/ibgateway/api-settings.htm | 2026-11-18 |
| G2 | IB Gateway, Lock and Exit | https://www.ibkrguides.com/ibgateway/lock-and-exit.htm | not found |
| G3 | Auto restart considerations | https://www.ibkrguides.com/traderworkstation/auto-restart-considerations.htm | 2025-10-08 |
| G4 | About paper trading accounts | https://www.ibkrguides.com/clientportal/aboutpapertradingaccounts.htm | 2026-10-22 |
| G5 | Manage the paper trading account | https://www.ibkrguides.com/clientportal/papertradingaccount.htm | 2026-10-23 |
| G6 | API release notes 2026 | https://www.ibkrguides.com/releasenotes/prod-2026.htm | not found |
| G7 | API release notes 2025 | https://www.ibkrguides.com/releasenotes/prod-2025.htm | not found |
| G8 | TWS 10.51 release notes | https://www.ibkrguides.com/releasenotes/version-10.51.htm | 2026-09-14 |
| G9 | Statement section: exercises, assignments, expirations | https://www.ibkrguides.com/reportingreference/reportguide/options_exercises_expirations_fq.htm | not found |

**R: IBKR's older API reference.** Base address `https://interactivebrokers.github.io/tws-api/`. IBKR marks it
deprecated and points to its new site, which could not be read (§3, point 1).

| Key | Page | Key | Page |
|---|---|---|---|
| R1 | `order_submission.html` | R13 | `initial_setup.html` |
| R2 | `modifying_orders.html` | R14 | `third_party.html` |
| R3 | `cancel_order.html` | R15 | `oca.html` |
| R4 | `open_orders.html` | R16 | `basic_orders.html` |
| R5 | `executions_commissions.html` | R17 | `options.html` |
| R6 | `message_codes.html` | R18 | `contract_details.html` |
| R7 | `order_limitations.html` | R19 | `classIBApi_1_1EClient.html` |
| R8 | `spread_contracts.html` | R20 | `interfaceIBApi_1_1EWrapper.html` |
| R9 | `account_summary.html` | R21 | `classIBApi_1_1Execution.html`, `classIBApi_1_1ExecutionFilter.html`, `classIBApi_1_1Contract.html` |
| R10 | `account_updates.html` | R22 | `support.html` |
| R11 | `positions.html` | R23 | `market_data.html` |
| R12 | `connection.html` | R24 | `classIBApi_1_1Order.html` |

**C and W: the `ibapi` crate**, a community library and not IBKR. Version 6.2.0 of 2026-12-06, licence MIT. The W pages
are dated observations by its author, mostly on paper accounts. They are hints for what to look for, never evidence for
a cell.

| Key | Page | Address |
|---|---|---|
| C0 | Front page of the crate | https://docs.rs/crate/ibapi/latest |
| C1 | `Client` | https://docs.rs/ibapi/latest/ibapi/struct.Client.html |
| C2 | `ClientBuilder`, `RateLimiter` | https://docs.rs/ibapi/latest/ibapi/struct.ClientBuilder.html, https://docs.rs/ibapi/latest/ibapi/struct.RateLimiter.html |
| C3 | `orders`: `Execution`, `ExecutionFilter`, `OrderStatus`, `OrderStatusKind`, `CompletedOrder`, `OrderLookup`, `CommissionAndFeesReport`, `ApiOnly` | https://docs.rs/ibapi/latest/ibapi/orders/index.html |
| C4 | `notices`: `Notice`, `LinkState`, the code lists | https://docs.rs/ibapi/latest/ibapi/notices/index.html |
| C5 | `contracts`: `SpreadBuilder` | https://docs.rs/ibapi/latest/ibapi/contracts/struct.SpreadBuilder.html |
| C6 | `accounts`: `AccountSummary` | https://docs.rs/ibapi/latest/ibapi/accounts/struct.AccountSummary.html |
| C7 | `Error` | https://docs.rs/ibapi/latest/ibapi/enum.Error.html |
| W1 | Observed order behaviour | https://raw.githubusercontent.com/wboayue/rust-ibapi/main/docs/wire-facts/orders.md |
| W2 | Observed protocol behaviour | https://raw.githubusercontent.com/wboayue/rust-ibapi/main/docs/wire-facts/protocol.md |
| W3 | Observed account behaviour | https://raw.githubusercontent.com/wboayue/rust-ibapi/main/docs/wire-facts/accounts.md |
| W4 | Observed contract behaviour | https://raw.githubusercontent.com/wboayue/rust-ibapi/main/docs/wire-facts/contracts.md |

## 2. Common setup

**Account and gateway.** The owner's paper user (ADR-0043). During a run nothing else is connected to the gateway. The
port and the client ids come from the owner's settings file. The owner sees to it before each group of runs (§4); the
guard checks it.

**The guard.** It is in every program of this file: order programs, reader and clean-up.

| Check | When | If it fails |
|---|---|---|
| The port is the one port the settings file names for the spike | Before the run connects | The run does not start |
| The client id is not 0 and not on the file's list of refused ids | Before the run connects | The run does not start |
| The operating system shows no established connection of another client to that port, that is, none that does not belong to the run's own process. The gateway's own end of a connection and closed sockets do not count | Before the run connects; before every opening order; at least every two seconds during the run | Before the start: the run does not start. During the run: it opens nothing more, cancels its own working orders, closes what it opened, and ends. **Positions held for the expiry row stay** (RUN-20A). No answer from the system counts as a failure. In a program that only reads, which can send no order, the question is asked again at once, and the third in a row without an answer, after six seconds at most, ends the run; an answer that names another client ends it at once |
| The gateway reports exactly one account, and it is the noted paper account | At every connect, before any other request | The program ends |
| The quantity and the number of opening orders are inside the sheet's figures | Before every order | The order is not sent |

The older reference says the API does not tell a paper from a live session (R14), and the crate's author saw orders with
a wrong account value accepted (W1). So the program compares the account itself. The account list of the connect is
there without a request (C1, `handshake_managed_accounts`).

**The crate's own reconnect is switched off in every program** (`max_reconnect_attempts(0)`, C2). After such a reconnect
that account list is not updated (C1), and the crate sends the market-data type again by itself if one was set (C0): the
account could not be compared before the first request. The program makes a new client for every connect. Criterion (c) of
B11 asks only that the caller can handle a disconnect.

**Only the owner starts an order program**, and no program starts outside the launcher. **Ctrl-C is a halt in every order
program**, the clean-up included: it opens and closes nothing more, cancels what works and says what is open. Every
program ends on code 326 (client id in use) and on code 10141 (paper disclaimer not accepted; exceptions: RUN-16A step 8
and RUN-20B, which only read), and does not try again. Both come at the connect, before any order. Code 10197 (another
session took preference, R6) can come in the middle of a run: there it is a fault, and the working orders are cancelled
(see "The gate"). All programs together stay at 25 messages a second through the crate's limiter; the crate has none by
default, and the limit counts for all clients of one gateway together (C2).

**What was there before.** The account may hold positions and orders that the spike did not open. The reader lists them
before and after every order run; the order program asks again at its start and stops if its list differs from the
reader's. None of them is ever changed, cancelled or closed. A contract that stands in the first list, as a position or
with a working order, is never used. For RUN-20A to 20D the first list is the one made before RUN-20A, so the spike's own
positions do not count as "there before". What the spike opened, and the stock its expiry delivered, are no difference
that stops RUN-20C, RUN-20D or the clean-up. The request that cancels everything, `reqGlobalCancel`, is in no program: it
cancels all open orders, however they were placed (R3, R19). The note says only "unchanged", or what kind of thing
differs; it never names a contract, a quantity or a count of what was there before.

**How the spike knows its own orders.** An open order is ours only if all three marks agree. If they disagree, the
program leaves it alone and stops.

| Mark | Rule of the spike | What IBKR says |
|---|---|---|
| Client id | One fixed id for the order programs and the clean-up. The reader uses another | Orders are bound to the client that sent them, and only that client can change or cancel them (R2, R3, R4). An execution carries the client id (R21) |
| Order reference | Starts with the spike's mark, then the run and a counter | A free text that stays with the order for its life and comes with its executions (R21) |
| Permanent id | Written to the capture from the first message that carries it | It identifies an order uniquely in the account (R2, R4). The order id alone does not (R21) |

*No permanent id yet* (RUN-17 step 11): the order id journaled before the submit takes its place, with the other two.
*Completed orders:* they can come back with order id 0 and client id 0; the crate's author saw it on most records of
TWS, and on a gateway too (W1). So a completed order is matched by permanent id **and** reference, never by order id or
client id. If no reference comes back either, the note says so and the permanent id alone serves, for reading only.

**Client id 0 and the master client id are not used.** Client 0 also receives orders placed by hand in TWS, and its
request for open orders binds them to itself (R1, R4, R19); binding cancels and resubmits a working order, which can
cost its place in the queue (R2). The master client receives the orders and status messages of all clients (R1, G1). The
spike needs neither. `reqAutoOpenOrders`, which only client 0 may call (R4), is not used. The gateway's master client id
field is left as it is, and the program refuses to start if it is told to use that id.

**Gateway settings.** Only the owner changes them. Before a group the owner writes down the value found for each setting
below, sets the value for the run, and puts the found value back after the group (G1 unless marked).

| Setting | During a run | Why |
|---|---|---|
| Read-Only API | On or off, as the run says (§4) | Task list rule 7. IBKR ships it on (R13) |
| Allow connections from localhost only | On | A gateway update to 10.45 clears it once (G6) |
| Create API message log file; include market data in it | Off | The log is a file outside our capture filter, and it always holds historical bars (R22) |
| Maintain and resubmit orders when connection is restored | Off in order runs and on the evening of RUN-20A | The gateway would keep orders and send them again by itself, after a lost connection and after an automatic restart (G1, G7) |
| Reject messages above maximum allowed message rate | As found; on for RUN-20E only | When off, excess messages are slowed down |
| Send instrument-specific attributes in | As found | Only written down: the form of an execution's time depends on it (C3) |
| Reset API order ID sequence | Never used | It would reuse order ids |
| Time of the daily restart (G2) | 16:45 for RUN-16A; 17:15 from the end of RUN-16A until RUN-20C has ended; then the value found | 16:45 would fall into group 2, which ends at 17:00. RUN-20B reads across the one at 17:15 |

**No unfiltered output.** The launcher refuses to start when the variable `IBAPI_RAW_CAPTURE_DIR` is set, because the
crate can then write raw messages (C2). No logger is installed for the crate.

### The gate

**Every order step obeys it.** The next order goes out only when all of these hold:

1. **The previous order is terminal.** One of these: its status is `Filled`, `Cancelled` or `ApiCancelled`; or `Inactive`
   and the order is gone from the open list; or no status came and its executions add up to its full quantity (a market
   order may send no status, R1); or **it was refused by a code and is absent from two reads of the open orders**, five
   seconds apart (chosen). The last one is needed because a refusal with 103, 110 or 200 brought no status (W1: all three
   on TWS, 103 on a gateway too). Such a code is an answer, so the 30 seconds below do not run out.
2. **The numbers agree.** For every contract the spike used: the net of its executions equals the position of a new
   request, made after the last execution, less the first list. **Two answers in a row must say so.** The program asks
   every two seconds, for at most 60 seconds (chosen). A contract whose last trade time has passed is left out. Position
   requests carry no request id (W3), so only one is open at a time, and it is cancelled only after its end marker.
3. **No fault** has occurred, and for an opening order the guard has just answered.

**How much may be closed.** A sell is at most the smallest of three figures: the sheet's, the net of the spike's
executions, and the position less the first list. At 0 there is no sell. Buying back a short leg follows the same rule.

**Every order has a time limit.** All are chosen, except the 120 seconds (18, `spread.fill_timeout_s`).

| Order | Without a fill for | Then |
|---|---|---|
| Resting buy, far sell, stop | 60 seconds after its last change, or as the step says | Cancel |
| Filling buy | 60 seconds | Cancel. What follows in the step and needs a held contract is not run |
| Buy at the ask (RUN-17 step 9) | 20 seconds | Cancel |
| Filling sell, or buying back a short leg | 60 seconds | Cancel; gate; the same rule with a new price, at most three times; then stop, with the alarm if a short leg stands alone |
| Market sell | 60 seconds | Cancel; gate; "filling sell" |
| Combination | 120 seconds | Changed by five cents against us, at most three times (14 §3); then cancel |
| An answer to an order, a change or a cancel | 30 seconds | Fault |

**A fault** is: an answer that does not come, code 1100, code 10197, a connection lost without the step wanting it,
numbers that do not agree in time, or marks that disagree. From then on the program opens nothing and closes nothing. It
looks up its orders, cancels those that work, and stops. After code 1100 it waits at most ten minutes for 1101 or 1102
before it looks up. What is held then is closed by the clean-up program, which the owner starts; positions held for the
expiry row stay.

**Code 355 under order id 0 is an answer, not a fault,** while a change of ours waits (W1, seen on TWS, not tested on a
gateway). Only one change waits at a time, so it belongs to that one: the change was refused. The program reads the order
and its filled quantity again.

**A short leg that stands alone** (RUN-19, and E4 while RUN-20A opens it). The program opens nothing more. If the
combination order still works, it is cancelled at once; its time limit is not waited for. *Bought back at once:* if the
executions and two position requests in a row agree that a short leg of ours stands without its long leg, the program
buys it back under the gate, with "filling buy", never more than that quantity. Then it sells the long legs of that
combination that are left. *Alarm:* if the numbers disagree, a reply is lost, the link is down, or no quote gives a price,
it stops as after any fault, sounds an alarm in the terminal and names the leg. The owner is at the computer during these
steps, and starts the clean-up program or buys the leg back by hand.

**Exceptions**, and there are no others:

| Where | What differs |
|---|---|
| RUN-17 step 6 | A sell goes out while a buy works. It needs exactly 1 held before |
| RUN-17 steps 10 and 11 | The program closes its own connection on purpose; that is no fault. After the new connect the gate must hold as always; if it does not, it is a fault |
| RUN-20D parts 1 and 2 | Two buys of one OCA group work together |
| RUN-20A | Each order obeys the gate, but the run does not end flat |
| RUN-20C | Delivered stock counts as ours, also without an execution (ADR-0043 point 4). The bound is the position less the first list, read twice at least 60 seconds apart with the same result, and never more than the sheet says |
| RUN-20D, the delivered SPY and QQQ stock | Its executions show only the sale, so they never net to zero. The gate asks only that its position equals the first list |
| E1 to E5 after their expiry | They are left out of the gate's sum, also if the account still shows them. They do not hold up RUN-20C and RUN-20D |
| The clean-up program | Condition 2 does not hold it up: it often runs because the numbers disagree. Its bound is given under "A run that died" |

**Contracts.** Never one that stands in the first list.

| Name | Rule |
|---|---|
| A | A call of the class, expiring on the next trading day, at the first listed strike at least ten strikes above the underlying whose bid is at least ten ticks. If none, one strike nearer at a time. It still trades the next morning, so a run that died can be closed |
| B | A call or put of SPXW, expiring on the next trading day, inside 20 strikes of the money, whose displayed ask size is 1 to 4. The nearest to the money is taken |

**Orders and prices.** Every order is a day order (`DAY`, sent explicitly). Prices come from the paper session's own live
quotes, read in the same program. A quote is used only if its market-data type is live, both sides are present with a
size, and it is at most two seconds old. If no such quote comes within 60 seconds, the step is not run and the note says
so. Delayed or frozen data never prices an order.

| Name | Rule |
|---|---|
| Resting buy | Five ticks below the bid, never below one tick |
| Lowest buy | One tick |
| Filling buy | SPXW: two ticks above the ask. SPY and QQQ: the ask rounded up to a five-cent step, plus one such step |
| Filling sell | SPXW: two ticks below the bid. SPY and QQQ: the bid rounded down to a five-cent step, less one such step. Never below one tick (one step) |
| Far sell | Ten ticks above the ask |
| Off-tick | The resting buy plus half a tick |
| Stop | Trigger at half the bid |
| Combination | Every leg at its worse side for the order at hand (bought at the ask, sold at the bid), then rounded against us to a five-cent step |

*The price grid.* The tick of an SPXW option is larger from 3.00 on (11 §2). After every rule except "off-tick" the price
is put on the grid that holds **at the new price**: a buy is rounded up, a sell down, a resting buy and a stop down.
Without this, two ticks above an ask just under 3.00 can lie off the grid.

*The sign of a combination's price.* A credit structure has a negative price, when it is bought to open **and** when the
same combination is sold to close: the crate's author saw a condor bought at −1 accepted, bought at +1 refused and sold
at +1 refused, both with 201 (W1, C5). "Against us" means a higher number for a buy and a lower one for a sell.

*Five-cent steps* are there because a paper account gives no penny fills on US options (G4).

**When.** Only on a full trading day, 10:00 to 15:00 New York time, unless a run says otherwise.

**What is captured.** Requests and replies with wall and monotonic time. Quotes only as presence, type, count and time.
For every order: the time from handing it to the connection to the first message that names it (B16).

**The reader.** A program with no order request in its code. It reads open orders (all clients; this request does not
bind them, R2), completed orders, executions, positions and account values, then disconnects. It asks for executions
twice: the crate's author saw the first request after a start of TWS return fewer rows (W1).

**"Ends flat" means:** what the spike opened is closed, and what was there before is unchanged. The reader shows it by
three checks. (1) No open order carries the spike's marks. (2) For every contract the spike used, its executions net to
zero and the position equals the first list; for E1 to E5 and the stock they delivered the position alone counts. (3)
Every other position and order equals the first list. A difference in (3) that the account's executions show to be not
ours (an old order that filled, an old option that expired) is noted and not repaired.

**A run that died: by program.** The clean-up program uses the order programs' client id and the same guard. (1) It
cancels, one by one, the open orders that carry all three marks, and waits until each is terminal. (2) It nets the
spike's executions per contract, from the gateway and from the captures. (3) It closes with **market orders**, short legs
first, one order at a time, each after the end of the one before. The two figures need not agree. **No close is larger
than the position less the first list, whatever the executions say,** and where the executions say less, the smaller
figure is closed: a position that lags behind can then not lead to a second close. Before every order both figures are
read again. A close that has not filled after 60 seconds is cancelled, named to the owner and not repeated. **A close
whose end cannot be found is never sent a second time. A long leg is sold only when two position requests in a row show
no short leg of ours in the same class and expiry. Otherwise it stays, and the owner is told.** The owner decides on a
rest. Expired contracts are left out. (4) The reader compares with the first list.

**Positions held for the expiry row** are recorded in the capture as held: E1 to E5, and E4 only when both its legs are
there. The clean-up program names them and leaves them alone. It closes them only when the owner types a sentence that
serves for nothing else. So a clean-up after RUN-20A leaves E1 to E5 open.

**A run that died: by hand.** The owner closes the gateway, because one user name cannot be signed in to two trading
applications at once (R13), signs in with the same paper user in IBKR's own application, cancels the orders whose
reference starts with the spike's mark, and closes the contracts and quantities that the run's capture lists, except
those held for the expiry row. Nothing else is touched. While this lasts the gateway is not usable.

## 3. Must be settled before the first run

| # | Point | What was found | Who |
|---|---|---|---|
| 1 | **IBKR's current API reference was not read.** `https://www.interactivebrokers.com/docs/tws-api/` answers the reading tool with "403 Forbidden". No way round it was tried | Rule 9 asks for the current documentation. The statements that rest only on R pages must be confirmed there by a person before a sheet is used. Pages seen in a search and not read: `/doc/pacing-limitations/introduction`, `/doc/pacing-limitations/pacing-behavior`, `/doc/error/codes`, `/doc/connectivity/introduction`, `/doc/md/market-data-limitations` | Reviewer or owner |
| 2 | **Which live user's market data can the paper user receive, and when does it stop?** | Subscriptions belong to a live user name, not to an account. A paper user gets live data by sharing, switched on in the paper account settings (G5, R23); a change takes up to 24 hours (R23). **Which live user** can be chosen if there are several: not found; IBKR's page on it (https://www.ibkrguides.com/kb/en-us/article-1719.htm) redirects to the site of point 1. **It stops** while that live user is signed in on a different computer (R23), and it may stop while that live user is signed in to Client Portal (R13). Signed in on the same computer: not found. Code 10197 reports that a live session took preference (R6) | Owner |
| 3 | Does the paper session receive live option quotes now? | Open. Every row that needs a fill needs them (table below) | Shown by the first step of the data runs |
| 4 | What does the read-only setting hide, and what tells a program that it is on (CR-160)? | IBKR's two texts disagree on the first (§8, X1). The second: not found | Shown by RUN-16A and RUN-16B |
| 5 | **First the number of data lines, then the message limit** | R6 and R7: 50 messages a second. The crate's documentation says IBKR ties the limit to the data lines, about lines divided by two, for all clients of one gateway together (C2). 100 lines, the default (R23), give 50. The formula was not found on an IBKR page that could be read | The formula: a person, on the site of point 1. The lines: RUN-21D of `data-ibkr.md`. Both before RUN-20E |
| 6 | Option and combination permissions of the paper account | G4: permissions are those of the regular account, and combination trading on paper is limited. What that limit is: not found | Owner; else RUN-19 shows it |
| 7 | The sign of a combination's price | Not found on an IBKR page. §2 rests on the crate (C5, W1) | Reviewer, on the site of point 1 |
| 8 | The versions | The crate as pinned in the lock file, and the gateway's version. This file was written against crate 6.2.0. The crate's author observed servers up to number 226 | M1b-14 |
| 9 | The paper disclaimer | The crate reports code 10141 until it is accepted, once again after a restart (W2). Only the owner accepts it | Owner |
| 10 | The sign-in and the order of the runs | Settled: ADR-0043 allows both, and the owner renewed the freeze with it on 2026-12-24 (D-61) | Done |
| 11 | Who reads the captures of RUN-17 and writes go or no-go | A reader who did not write the programs, free on that day from about 12:15 New York time (ADR-0043 point 7) | Architect |

**Rows that need live quotes** (points 2 and 3): 001 (fill), 002, 003 (partly filled), 006, 007, 010, 012, 013, 017 (fill),
018, 019, 032, 033. Without them no price can be formed, and these rows keep that reason.

**Rows that what was there before can spoil:**

| Row | How | What the sheet does |
|---|---|---|
| 009, 010 | The lists hold orders and executions that are not ours | Only entries with our marks count |
| 018, 032 | The position query shows a total | The contract is one that was not held; else another is taken |
| 019 | Expiry reports, stock and cash carry no order reference | A position is opened only if the first list shows neither that underlying nor an option on it (ADR-0043 point 4). Else its part of the row keeps that reason |
| 031 | Net liquidation value moves with other positions | Harmless: only the interval is measured, and the note says whether anything was held |

## 4. The runs, grouped

One group is one time in which nothing else is connected to the gateway. During a group nobody signs in to Client Portal
with the paper user or with the live user whose data it shares: the first can stop the gateway's own reconnect, the second
can stop the data (R13). In group 3 the reader also runs between any two order runs. All times are New York time.
**Every length is an estimate**, made from the number of steps and waits; none was measured or found in a source.

| Group | Runs, in this order | Read-only: before, during, after | Length (estimate) | Gateway unusable |
|---|---|---|---|---|
| 1 | RUN-16A | As found → **on** → stays on for group 2, else as found | About 8 hours: 09:00, and not after 09:20, to about 17:00; 17:35 at the latest | Once: its daily restart, set to 16:45 (§2). 2 to 20 minutes (estimate). Before it, ten minutes without its own link, if the owner agrees on the day (step 7a) |
| 2 | The runs of `data-ibkr.md`; then RUN-16B, the reader's first run with the setting off | As found → **on**, then **off** for RUN-16B → as found | 7.75 hours: 09:15 to 17:00 | No |
| 3, first day | Reader; RUN-17; **go or no-go**; RUN-18; RUN-19; RUN-20A; RUN-20B in the evening | As found → **off** → stays off overnight | 9 hours: 09:30 to 18:30 | Once: its daily restart, set to 17:15 (§2). 2 to 20 minutes (estimate) |
| 3, next trading day | RUN-20B in the morning; RUN-20C; RUN-20D; RUN-20E; reader; then the reader once more with the setting on | **Off** → **on** for the last reader → as found | 4.5 hours: 08:00 to 12:30 | No |
| 4 | The last check of M1b-38 | As found → **off** → as found | 15 minutes | No |

**Suggested order.** Groups 1, 2 and 3 on four trading days in a row, Monday to Thursday, so that the owner frees the
gateway only once. If that is too long, three separate times: group 1, group 2, group 3. Group 2 comes before group 3,
because RUN-20E needs the line count of RUN-21D and the order runs need to know that live quotes come. With RUN-16B at
the end of group 2, M1b-16 can end before the first order. Group 3 cannot be split: M1b-17 to M1b-20 stay on two trading
days in a row (ADR-0043 point 7). Group 4 comes after the review. Between Monday and Thursday the weekly sign-in of
Sunday (G3) does not fall into a run.

**Before group 3** every program of the group is on the reviewer's pass list.

**Go or no-go after RUN-17** (45 minutes, estimate). A reader who did not write the programs goes through its captures and
writes down three things: which codes ended an order and which did not; how long the position lagged behind an execution,
at most; what a lost reply looked like in steps 10 and 11, and how it was resolved. Then the reader writes **go** or
**no-go**. It is no-go if a fault occurred that the captures do not explain, if an order of step 11 was never found, if the
position ever failed to agree within 60 seconds, or if RUN-17 did not end flat. Without a written go RUN-18 does not
start.

**Each run starts only when the one before has ended as its sheet says.** Planned times of the first day, all estimates:
RUN-17 10:00 to 12:15, reading to 13:00, RUN-18 to 13:30, RUN-19 to 14:15, RUN-20A 15:00 to 16:30, the evening part of
RUN-20B from then to 18:30. If RUN-19 has not ended flat by 15:00, RUN-20A is not started; the day ends flat, and the
owner chooses another two days for M1b-20.

**The restart.** No run restarts the gateway beyond the daily restart it has anyway. **Only a program that reads crosses
it:** RUN-16A and RUN-20B. An order program ends before it and leaves no order working, because it ends when IBKR reports
a lost session (ADR-0043 point 3). No program cuts the gateway's link to IBKR or the computer's network; the owner may do
it once by hand, in RUN-16A step 7a, when nothing of the spike is open. Otherwise runs only close their own connection,
which leaves the gateway usable. How long a restart takes: not found on an IBKR page. The crate's author measured it on
TWS, not on the gateway: under a minute three times, and once still blocked after 19 minutes, because a person had to
accept the paper disclaimer (W2). So the owner stays near, and the estimate holds only if the disclaimer is accepted at
once.

| Run | Task | Account | Largest quantity | Planned orders | Opening orders at most |
|---|---|---|---|---|---|
| RUN-16A | M1b-16 | paper | — | 0; no order request in the code | 0 |
| RUN-16B, the reader | M1b-16 | paper | — | 0; no order request in the code | 0 |
| RUN-17 | M1b-17 | paper | 5 | 22: 14 buys, 8 sells | 14 |
| RUN-18 | M1b-18 | paper | 2 | Per class 3: 2 buys, 1 sell | 2 per class |
| RUN-19 | M1b-19 | paper | 1 of each leg | 7: 3 opening, 4 closing | 3 |
| RUN-20A | M1b-20 | paper | 1 of each leg | 6 | 6 |
| RUN-20B, the reader | M1b-20 | paper | — | 0; no order request in the code | 0 |
| RUN-20C | M1b-20 | paper | What the expiry delivered: 200 shares of SPY and 100 of QQQ at most; and 1 call, if the day order of RUN-20A filled | For each stock 2, for the call 1, closing | 0 |
| RUN-20D | M1b-20 | paper | 1 for an opening order, 2 for the last sell | 6: 4 buys, 2 sells | 4 |
| RUN-20E | M1b-20 | paper | — | 0; no order request in the code | 0 |

Cancels and closing orders are never held back by these numbers (rule 6). A changed order is not a new order. **No step is
repeated.** What a step could not show keeps its reason.

### What can be working and held at each step, at worst

Counted for the spike's own orders only, if every order fills at the worst moment. "+" is long, "−" is short. The step
never starts with more than the row above has left, because the gate stands between them.

| Step | Working at once, at worst | Held, at worst | What keeps it there |
|---|---|---|---|
| RUN-17, 1 and 2 | One buy, total 2 | 0 to +2 | One order; a change keeps its id. Anything filled is sold before step 3 |
| 3 | One buy of 1 | 0 to +1 | The three are sent one by one. They work only if a refusal fails |
| 4 | One buy of 1 | 0 to +1 | — |
| 5 | One buy of 1; after its fill one more buy of 1, if the re-sent order is not refused | +2 | Step 6 needs exactly 1. At 2 it is not run, and step 7 sells both |
| 6 | One buy of 1 **and** one sell of 1 | 0 to +2 | The sell is not above the 1 held, so no short can arise |
| 7 | One sell, 2 at most | +2, then 0 | Sells what is held, not a fixed 1 |
| 8 | One buy of 1, then one market sell of 1 | 0 to +1 | The market sell goes out only if the buy has filled |
| 9, each try | One buy, total 5; then one sell, 5 at most | 0 to +5 | The total never goes above 5. The next try needs 0 held |
| 10 | One buy of 1, unseen for 30 seconds | 0 to +1 | — |
| 11, each try | One buy of 1, unseen until it is found | 0 to +1 | The second try needs the end of the first one's order. An order that is not found ends the run's orders: it may still work until the day ends |
| 12 | None, or the lost buy of step 11 | 0 to +1 | No order is sent |
| RUN-18, per class, 1 | One buy, total 2 | 0 to +2 | Anything filled is sold before part 2 |
| 2 and 3 | One buy of 1, then one sell of 1 | 0 to +1 | Part 2 goes out only at 0 held |
| RUN-19, 1 and 2 | One combination; or one buy of 1 that buys a lone short leg back | −1 and +1 put. If the legs fill apart: −1 put alone | Bought back at once if the numbers agree. If not: alarm, and it stands alone until the owner acts |
| 3 and 4 | As above, one order at a time | −1 and +1 put, −1 and +1 call. If the legs fill apart: −1 put and −1 call alone | As above, one leg after the other |
| 5 | One combination, then one buy of 1, then one sell of 1 | −1 and +1 put; then +1 put | The long put is sold only when two answers show the short one at 0. If the buyback does not fill, the covered vertical stays |
| RUN-20A, 1 | One order at a time, 1 of each leg | E1 +1, E2 +1, E3 +1, E5 +1, E4 −1 and +1. If the legs of E4 fill apart: −1 put alone | Held on purpose, also if the guard fails. A lone short leg of E4: as RUN-19 |
| RUN-20A, 2 | One buy of 1 at one tick. If the program dies, it works until the session ends | As above, and 0 to +1 call | A fill at one tick is not expected. It is sold at once, or by RUN-20C the next day; its cost is one tick |
| After the expiry, RUN-20B | None | 0 to +200 SPY shares; −100 if only the long put of E4 is processed. 0 to +100 QQQ shares. 0 to +1 call of RUN-20A part 2. E1 to E5 may still be shown | At most 100 for each of E3, E4 and E5 |
| RUN-20C | One order: 1 call, 200 shares of SPY or 100 of QQQ at most | As above, then 0 | Every order waits for the one before |
| RUN-20D, 1 | Two buys of 1 | 0 to +2 | OCA type 1 should allow one fill (R15). The plan does not rely on it. Anything filled is sold before part 2 |
| 2 | Two buys of 1 | 0 to +2 | As above |
| 3 | One stop sell of 1 | 0 to +2 | Only if at least 1 is held and no buy works |
| 4 | One sell, 2 at most | +2, then 0 | Waits for the end of the stop. At 0 there is no sell |
| Clean-up | One market order at a time | What the run that died left, then 0; after RUN-20A also E1 to E5, which stay | Never above the smaller of the two figures. A rest it may not close stays for the owner |
| Any step | — | Plus the rest of the order cancelled last: 5 at most in RUN-17, 2 in RUN-18, 1 elsewhere | A late fill after a confirmed cancel (row 012). No sell counts on it; the next gate or the reader finds it, and the clean-up closes it |

### RUN-16A: read side

**The gateway's daily restart falls into this run** (step 8), **and, if the owner agrees on the day, ten minutes without a
network** (step 7a). Read-only: as found → on → on or as found. Everything runs in one process, the second connection of
step 7 included; the guard refuses any other.

1. Before the connect, ask macOS, without administrator rights and changing nothing, whether it sets its clock from the
   network and when it last did (CR-188). Connect with the crate's notice stream open from the start (C2). Record every
   message until 10 seconds of silence: order, type, time, number of accounts, next valid id, server version, farm notices.
2. Ask once for open orders and once for completed orders. Record the reply or its code (§3, point 4). With step 1 this is
   what a program sees while the setting is on (CR-160).
3. Contract details, for today's expiry: every strike within 20 of the money, calls and puts, for SPXW, SPY and QQQ.
   Then the same contracts by contract id alone. Record the trading hours, the last trade time and the price grid.
4. Contract details for SPX on the next third Friday, one strike and one right: without a trading class, then with
   class SPXW, then with class SPX. Ask all three for the Thursday before it too: a contract that is settled in the morning
   can have the day before as its last trading day. Record for each of the six questions how many contracts answer.
5. Positions, until the end marker. While the gateway answers that they are not available yet (code 2151), or has no link,
   the program tries again every two minutes, until 10:00; without the link it does not ask. After silence it does not ask
   again, because the crate would let the new question wait behind the first. Without an answer the step stays open. After
   silence, what step 7a writes about positions proves nothing either.
6. Account summary (net liquidation value, buying power) and account updates, both open from 09:25 to 16:15. Record each
   row's arrival time, whether its value changed, and any time the venue gives.
7. A second connection with another client id, through a byte stream of our own (C2, `connector`) that stops passing
   bytes in both directions without closing. Record what the crate reports, and after how long, up to 30 minutes. On the
   first connection, record the longest silence of a healthy link, and for a server-time request each minute its answer
   time and how far the time it names is from this Mac's clock, less half the answer time (CR-188). The gateway stays
   usable.

   7a. **The gateway without its own link (CR-171): the owner's choice on the day,** and only if no other program on this
   Mac holds a position or a working order. Everything on this Mac is without a network for ten minutes (chosen), and the
   owner is told before that Claude cannot answer during them. The owner says yes by typing NETWORK into the window of the
   program before 16:20; NO takes it back. At 16:20, when steps 6 and 7 have ended, the program shows
   "network off now", and ten minutes later "on again now". At each of the two the owner switches by hand; until then the
   owner does nothing. If the second does not come within 15 minutes (chosen), the owner switches the network on all the
   same. If "network off now" has not appeared by 16:25, the step is skipped. If the owner does not want the step, or the
   condition does not hold, it is skipped too. A skipped item keeps the reason "not shown" and names M2, and nothing else
   in the run changes. Our connection to the gateway is local and does not need
   the network. Record: every message and code, 1100, 1101, 1102 and 2110 among them, and how long after the cut or the
   return it came; whether our connection stays open; whether a server-time request and a new position request are still
   answered. A server time that comes during the cut comes from the gateway alone. Worst case: the gateway does not find
   its link again and the owner signs in by hand. Nothing of the spike is open. No extra time: the run waits for the
   restart anyway.
8. Stay connected until the daily restart (G2), then connect again with a new client. Record: the end of the socket, each
   refused attempt, codes 1100, 1101, 1102, 1104, 2110 and 10141, the first accepted connection, the next valid id before
   and after, and whether the account name comes again. Here and in RUN-20B, code 10141 does not stop the program: it
   tries to connect every 15 seconds for at most 30 minutes, because the code can pass by itself after a restart (W2).
   A list of orders or of positions that does not come after the restart is asked for again every two minutes, until 17:30.
   If no restart came by then, the step is open as "no restart was seen".

It ends by cancelling the subscriptions and disconnecting. A run that died leaves nothing behind.

### RUN-16B: the reader, for the first time with the setting off

At the end of group 2, 10 minutes (estimate). Read-only: on → **off** → as found. The reader of §2, once. It shows what
the setting hides, against step 2 of RUN-16A, and it closes the read side of row 016.

It also records the messages of the connect, as step 1 of RUN-16A does. A message, a code or a missing reply that comes only
while the setting is on is the sign that tells a program so (CR-160). The last reader of group 3 checks that sign with the
setting on, when orders of ours are known to exist. All of them have ended by then, so it checks the completed list only:
whether the setting hides working orders is not shown there, and waits for M2. If there is no such sign, the note says
so: an empty order list then proves nothing.

### RUN-17: SPX, single leg

Read-only: off before (set at the start of the group), off, off after. Contract A in SPXW, except step 9. **The gate of §2
stands before every order.** "Sell what is held" means its rule for a close, with "filling sell".

| Step | Sent, in order | Order no. |
|---|---|---|
| 1 | Limit buy 1 at "resting buy". When it works: the same order id with the price one tick lower; then with quantity 2; then with the off-tick price, which must be refused. Each change waits for the answer to the one before | 1 |
| 2 | Cancel it. When it is terminal, cancel it a second time | — |
| 3 | Three orders the venue must refuse, 1 contract each, at "resting buy" unless stated: an off-tick price; an order id left out on purpose, below the highest used one; a strike that is not listed. A refusal without a status ends the order by the last case of the gate's condition 1. If one is accepted, it is cancelled | 2, 3, 4 |
| 4 | A warning on a live order: limit buy 1 at "resting buy" with the outside-regular-hours flag. Then cancel | 5 |
| 5 | Limit buy 1 at "filling buy". If it filled: the same order id again, at "resting buy". The venue must refuse it; if it opens an order, it is cancelled | 6 |
| 6 | Only if exactly 1 is held. Limit buy 1 at "resting buy", left working. Then limit sell 1 at "far sell". Record accepted, or refused with its code. Cancel both, wait until both are terminal, gate | 7, 8 |
| 7 | Sell what is held, 2 at most: 0, 1 or 2, because either order of step 6 may have filled | 9 |
| 8 | Limit buy 1 at "filling buy". Only if it filled: market sell 1 | 10, 11 |
| 9 | Contract B, partial fill, at most three tries: limit buy 5 at the ask. If part of it fills: the same order id with a total equal to the filled quantity, then with that quantity plus one. If it filled further meanwhile, the first change can be refused with 355 under order id 0: that is its answer. Record what the venue shows as remaining. Cancel, wait for the end, gate, sell what is held, 5 at most. The next try needs 0 held | 12 … 17 |
| 10 | Limit buy 1 at "resting buy". When it works, close our own connection. After 30 seconds connect with a new client and the same client id. Read open orders, completed orders, executions, positions. Then cancel it | 18 |
| 11 | At most two tries: limit buy 1 at "filling buy", and close our own connection as soon as its bytes are written, without reading. After 30 seconds connect and read as in step 10, at most every 5 seconds for 60 seconds, until the order is found. Found: the gate, then sell what is held. **Not found: that is no proof that it does not exist. It is a fault: no further order is sent, and it is a no-go for that day** | 19 … 22 |
| 12 | Stay connected for 30 minutes after the last cancel and record any execution or status | — |

**The second try of step 11** goes out only if the first one's order was found terminal, its executions and the position
agree, and nothing is held.

**A resting buy that fills by surprise:** sell what is held. The step is not repeated, so the 14 buys stay the limit. The
extra sell is a closing order.

Ends flat: every step ends with 0 held. Largest quantity: 5 in step 9, 2 in steps 1 and 7, else 1.

### RUN-18: SPY, then QQQ

Read-only: off before, off, off after. Needs the written go. Contract A in the class. The gate stands before every order.
(1) Limit buy 1 at "resting buy", price one tick lower, quantity 2, cancel. If it filled: sell what is held, 2 at most.
(2) **Only at 0 held:** limit buy 1 at "filling buy". (3) Sell what is held, 1 at most. The reader runs between SPY and QQQ
and at the end. QQQ starts only when SPY has ended flat.

### RUN-19: SPX combinations

Read-only: off before, off, off after. **The owner is at the computer during the whole run**, because of the alarm of §2.
Legs in SPXW, expiring on the next trading day. Type `BAG`, ratio 1 per leg, routed `SMART`. To open, the combination is
bought with the legs as the structure names them; to close, the same combination is sold. **The gate stands before every
order, and here it is read per leg:** the executions and the position of every leg must agree.

| Step | Sent | Order no. |
|---|---|---|
| 1 | Credit put vertical, 1: sell the put ten strikes below the money, buy the put two strikes lower. Price "combination" | 1 |
| 2 | Only if both legs are held as sent (−1 and +1): close it as one order | 2 |
| 3 | Only if nothing is held. Iron condor, 1: the vertical of step 1 and its mirror in calls | 3 |
| 4 | Only if all four legs are held as sent: close it as one order | 4 |
| 5 | Only if nothing is held. The vertical of step 1 again. Only if both legs are held: limit buy 1 of the short put alone at "filling buy". **Only if two position requests in a row show the short put at 0:** limit sell 1 of the long put at "filling sell" | 5, 6, 7 |

An opening order that ends without a fill ends its structure; the next structure may still be tried. If a combination
order, opening or closing, leaves any other set of legs than the one planned, the run opens nothing more: a short leg
without its long leg is bought back at once, or the alarm sounds (§2, "A short leg that stands alone"); long legs alone
are a fault, and the clean-up sells them. If a closing order has no fill after its changes, the program stops, and the
clean-up buys the short legs back first and then sells the long ones. No single-leg order of ours on a leg works while a
combination order works.

*Measuring the lag for row 018* (step 5): for the first ten seconds after the execution the program asks anew as soon as
the answer before is complete, at most five times a second (chosen), then every two seconds. The time between two
requests is the finest lag it can see, and the note gives it.

### RUN-20A to 20C: expiry

**20A**, the order program. Read-only: off before, off, off after. 15:00 to 16:30. **It ends before the gateway's daily
restart and leaves no order working.**

*Part 1,* 15:00 to 15:30: contracts that expire the same day, 1 each, one after the other, each behind the gate. The owner
is at the computer until E4 is opened. It comes last, after E5, because the program opens nothing more if a short leg of
E4 stands alone. By the time limits of §2 the five need 27 minutes at most. "First list" is the one made before this run,
so E1 does not stand in the way of E2, nor E3 of E4:

| Position | Contract | Meant to show | Not opened if the first list shows |
|---|---|---|---|
| E1 | SPXW call, bought, 20 strikes out of the money, nearer if it has no ask | Ends worthless | An option on SPX |
| E2 | SPXW call, bought, 10 strikes in the money | Ends in the money, cash-settled | An option on SPX |
| E3 | SPY call, bought, 5 strikes in the money | Exercise, stock delivered | SPY or an option on it |
| E4 | SPY put vertical as one combination: sell the put 5 strikes in the money, buy the put 5 strikes out of the money | Assignment of the short leg | SPY or an option on it |
| E5 | QQQ call, bought, 5 strikes in the money | Exercise, stock delivered | QQQ or an option on it |

E3 and E4 both deliver long stock, at different strikes, so neither hides the other. E5 is there because 31 §5a asks what
the broker does with an expiring long in SPY, QQQ and SPXW.

**The money for the stock** is looked at once, before E3. E3 to E5 are opened only if the available funds the gateway
reports (`AvailableFunds` in the account summary, R9) are above the price of 200 SPY and 100 QQQ shares. The price is the
ask of the two stocks in the program's own live quotes, by the rule of §2. If the funds are not above it, or one of the
figures does not come, the program opens E1 and E2 only and says why; the parts of row 019 for SPY and QQQ then keep that
reason. Funds not given in US dollars count as a figure that did not come. The note gives no figure.

*Part 2, the day order that nobody fills (row 033).* Behind the gate, and not if a short leg of E4 stands alone: contract A
in SPXW, limit buy 1 at "lowest buy", left working until its session ends by itself. The end expected is that of the
regular hours in the contract details. Record the status, the code, the time and the filled quantity of the end. If the
order still works ten minutes after that end, or at 16:25, it is cancelled, and the item is "not shown". If the order
fills, the contract is sold at once with "filling sell"; if the session is over by then, RUN-20C sells it first.

The program opens nothing else. It stays connected until the day order has ended, 16:30 at the latest, and records every
execution, status, position, account and error message with its time, and whether the venue sells or exercises one of E1
to E5 by itself, and when. The account summary is subscribed during the whole run (row 031). **This run does not end flat:
the sheet holds these five positions for the expiry row.** If the guard fails, the program opens nothing more, cancels its
working orders, sells the call of part 2 if that order has filled, and ends; what is held for the expiry row stays. A
short leg of E4 that stands alone is not held for that row: it is bought back first (§2). What was there before is
unchanged all the same. Nothing else connects to the gateway until they are closed.

*When 20A has ended:* E1 to E5 are open and no order works. The reader is the only program that runs until RUN-20C, which
closes what the expiry delivered. **The owner's part until RUN-20C has ended:** leave these positions alone, start
nothing else, and be there at the restart at 17:15 to accept the paper disclaimer (§3, point 9).

**20B**, the reader. Read-only: off before, off, off after. **The gateway's daily restart falls into this run**; it only
reads, so it may cross it.

*In the evening* it starts as soon as 20A has ended, stays connected until the restart, connects again with a new client as
in step 8 of RUN-16A, reads once more and ends, 18:30 at the latest. It records what 20A records. IBKR may send an event
only to the client that sent the order, so the reader also asks for positions, executions and account values every five
minutes (chosen). *On the next trading day* it reads at 08:00, 09:00 and 10:00.

After the restart and on the next day it asks for executions in three forms: with no day filter, with the crate's
`last_n_days` at 2 (it counts today, W1), and with `specific_dates`: in the evening for that same day, on the next day
for the day before. **For each form it records whether the commission reports of that day come too** (CR-190). After the
last run of the group the owner opens the paper account's activity statement for the day of the expiry and tells which of
these it shows for each position: expiration, exercise, assignment, cash settlement (G9). No figure is told.

**20C**, next trading day after 10:00. Read-only: off before, off, off after. If the day order of 20A has filled and its
contract is still held, that one contract is sold first, behind the gate. Then it sells the delivered stock, SPY first and
then QQQ, each with one limit order at "filling sell": the position less the first list, read twice at least 60 seconds
apart with the same result, and never above 100 shares for each of E3, E4 and E5. **A second order for the same stock goes
out only when the first is terminal and its executions and two new position requests agree;** it sells what is left. QQQ
starts only when SPY has ended. If the account is short, the same rule buys at most 100 shares back. If one of the
expired options still shows as a position, it can no longer be traded and holds up no later run: the reader runs again on
the next two trading days, the note says how long it stayed, and the owner decides. By hand: the same orders in IBKR's own
application.

### RUN-20D: OCA and stop, for information

Read-only: off before, off, off after. Contract A in SPXW, 1 contract for each opening order, OCA type 1. Buys are used, so
that the sells never exceed what is held.

1. Two resting buys in one group. Cancel the first; record what happens to the second. If it is not terminal after 30
   seconds, cancel it too. Gate. Sell what is held.
2. A second group, only if nothing is held: one resting buy, then one "filling buy". Record what happens to the resting
   one after the fill. If it is not terminal after 30 seconds, cancel it. Gate.
3. Only if at least 1 is held and no buy of ours works: a stop sell of 1. Record its status and why it is held. Cancel it,
   **and wait until it is terminal.** Gate: the stop may have filled.
4. Sell what is held, 2 at most; at 0 nothing. Ends flat.

### RUN-20E: pacing

Read-only: off before, off, off after. The last order-free run of the group, only when no order of ours works and §3 point
5 is settled. **The size of the burst:** the measured data lines divided by two, plus 10 requests, within one second. With
100 lines that is 60. It is not run if RUN-21D found no limit, if the formula is not confirmed, or if the burst would be
above 110 (chosen).

The owner switches "Reject messages above maximum allowed message rate" on for this run and puts the found value back
after it. One program without the crate's limiter hands over the burst of server-time requests, once. Then it waits 10
seconds and sends one request a second for 20 seconds. It is not repeated. The gateway may end our connection. That it
accepts a new one right after is expected but not found in a source, so this run comes last.

## 5. Rows

Each row names its run, what must be observed for each item of 26 §2a, and what would make the cell LIMITED or
UNSUPPORTED. Account, read-only setting, prices, the gate, clean-up and the meaning of flat are those of §2 and §4.

### T-CONF-001 LMT buy and sell

**Documentation.** A limit order on an option needs action, type, quantity and limit price (R16). The status `Submitted`
means accepted and working at the destination. A status message is not promised for every change, and duplicates are
normal; executions should be watched too (R1). Every order needs an id higher than those used before (R1, R19). Codes:
103 id not higher, 110 price precision, 200 no such contract, 201 rejected, 202 cancelled, 399 order message, 2109 flag
ignored and order processed (R6). The crate sorts codes into refusals, refused changes, warnings and confirmations (C4).
Its author saw 201 come after a status message, and 103, 110 and 200 without any (W1).

**Runs:** RUN-17 steps 1, 3, 4, 5, 7; RUN-18.

| Must be observed | How |
|---|---|
| Accepted and acknowledged | The first message that names the order, its status, and the time to it |
| Filled or left working at the stated price | Buy: step 5 fills, step 1 works. Sell: step 7 fills, step 6 works if row 032 allows it. An execution is never worse than the limit |
| Reported with its native identity | Order id, permanent id and client id on each |
| Which codes that carry an order id are terminal | For each code seen in steps 1, 3, 4 and 5: the order's status after it, or that none came; and two reads of the open list, and the completed list. A code is on the terminal list only if the order is dead after it |
| Whether trying again can help, for each terminal code (31 §5a, ADR-0041) | Temporary or permanent: our own classification, made from the recorded code, its text and the step that caused it. No order is sent for it |

**LIMITED:** the price must be a five-cent step or another form; or a refusal carries no order id. **UNSUPPORTED:** a
limit order on a class is refused.

### T-CONF-002 MKT sell

**Documentation.** Market orders are offered for options (R16). On paper, the rest of a partly executed exchange-directed
market order is rejected, and a market order without an opposite quote is held (G4). A market order that fills at once
often sends no status message (R1).

**Run:** RUN-17 step 8. **Must be observed:** accepted; an execution for 1 contract; every status and code; the time
from the release of the order to that execution, from the capture, for `ladder.market_order_wait_ms` (ADR-0041); and whether
the end shows only through the execution. A refusal gets its class as in row 001. If the buy before it does not fill, the
row keeps that reason. **LIMITED:** a restriction by time, class or missing bid; it becomes the policy. **UNSUPPORTED:**
refused in regular hours with a two-sided market. A live venue may behave otherwise than the simulated fill, its time
included; the note says so.

### T-CONF-003 Change a working order in place

**Documentation.** The order is sent again with the same id and all its fields, only the changed one different; IBKR
recommends changing only price, size and time in force (R2). Codes 104 (filled), 105 (does not match), 329 (type change),
2102 (still being processed) (R6). Whether the size is the order's total: not found on an IBKR page. The crate's author
saw on paper TWS that it is the total, fills included; that a refused change leaves the order working; that a total equal
to the filled quantity drew 434; and that a total below it drew 355 **under order id 0** (W1).

**Runs:** RUN-17 steps 1, 5, 9; RUN-18.

| Must be observed | How |
|---|---|
| A price and a quantity change keep one native order | Same order id and permanent id before and after; one entry in the open list |
| A fill during the change is reported once | Step 9: executions counted by their id. If none falls into a change, the item stays "could not be provoked" |
| Never two orders for the same quantity | The open list, read after each change, holds one entry of ours; filled plus remaining equals the last accepted total |
| The quantity of a change is the total | Step 9: after a total of "filled plus one", the venue shows 1 remaining |
| Codes of a refused change | Off-tick, filled order, total equal to filled: the code, the id it carries, and that the order is unchanged |

**LIMITED:** changes work only for some fields, or lose the permanent id. **UNSUPPORTED:** a change makes a second native
order, or the old and the new terms can both fill. The engine then stays on CANCEL_THEN_PLACE.

### T-CONF-004 Broker cancel-replace in one request

**Documentation.** An order is changed by placing it again under its id (R2, R19). A separate request that cancels and
replaces: not found, in the older reference or in the crate (C1).

**No run of its own.** RUN-17 step 1 supports it: a change keeps one permanent id, so there is no second identity. The
three items of 26 §2a (one request cancels and replaces; the old cannot fill once the new can; both identities reported)
have no object at this venue. **UNSUPPORTED** needs the confirmation on the current site (§3, point 1).

### T-CONF-005 Cancel, with terminal confirmation

**Documentation.** `PendingCancel`: requested, not confirmed. `Cancelled`: the rest is confirmed cancelled, and it can
also follow a rejection. `ApiCancelled`: cancelled before the order was acknowledged (R1). Code 202 confirms; 161 and
10148 refuse (R6); the crate adds 10147, not found (C4).

**Runs:** RUN-17 steps 2, 4, 6, 9, 10; RUN-18. **Must be observed:** a message for "cancel received" and a different one
for the end, with the order of `Cancelled` and 202 and the time between them; the order gone from the open list and
present in the completed list; the code of the second cancel; the filled quantity at the end, for step 9. **LIMITED:**
the end is visible only by a query. **UNSUPPORTED:** no terminal status can be told from the receipt.

### T-CONF-006 Native multi-leg order and leg mapping

**Documentation.** Type `BAG`; each leg has a contract id, ratio, action and exchange (R8). Combination limit orders are
offered for options (R16). The page read shows two-leg examples; a largest number of legs, and index options: not found.
Paper trading of combinations is limited (G4). Smart combinations take no OCA group (code 356, R6). How a combination
fill is reported: not found on an IBKR page. The crate says one execution for the combination and one per leg, all with
the same permanent id and the same first two parts of the execution id; only the leg executions get a commission report
(C3).

**Run:** RUN-19 steps 1 to 5.

| Must be observed | How |
|---|---|
| One combination order | One order id and one permanent id for the vertical, one for the condor |
| Each leg's execution maps to its ContractId | Each leg execution's contract id is one of the ids sent; side and quantity follow leg action, ratio and order action, for the opening and for the closing order |
| The net price is honoured | Computed by the program from the leg executions: not worse than the limit. The note says only yes or no |
| A combination-level report is told apart | Which field differs (security type `BAG`), and in which order the reports arrive |

**LIMITED:** only some structures, or only some routes. **UNSUPPORTED:** refused, or the legs fill as separate orders.
Not shown here: leg reports that arrive with a gap in time; one unit gives one fill group.

### T-CONF-007 Partial fill events

**Documentation.** Each partial fill has its own execution id (R21). Paper fills come from the top of the book only (G4).

**Run:** RUN-17 step 9, which is why it needs 5 contracts: the order is larger than the displayed ask. **Must be
observed:** at least two executions for one order, each with its own execution id, their quantities adding up to the
status's filled quantity. **If all three tries fill whole:** the item stays "could not be provoked", with M2 as its next
milestone. **LIMITED:** fills are merged into one report. **UNSUPPORTED:** partial fills carry no id of their own.

### T-CONF-008 Order identity echoed

**Documentation.** The status message carries order id, permanent id and client id, and no order reference (R20). An
execution carries order id, client id, permanent id and the order reference (R21). An order id is not unique within an
account (R21); the permanent id is (R2, R4).

**Runs:** every order of RUN-17, 18 and 19. **Must be observed:** the order id journaled before the submit comes back on
every status and every execution; the reference comes back on open orders, executions and completed orders; which message
first carries the permanent id. The item on a client reference is for tastytrade only. **LIMITED:** one message kind
lacks both the id and the permanent id. **UNSUPPORTED:** an execution cannot be tied to its order.

### T-CONF-009 Lookup by our id

**Its list after a restart uses the gateway's daily restart** of group 3 (§4): 2 to 20 minutes unusable (estimate).

**Documentation.** Open orders: of this client, or of all clients (R4, R19). A finished order is not among them (R4).
Completed orders have a request of their own, with a flag for API orders only (R19). How far back it reaches: not found.
TWS 10.51 shows seven days of completed orders on its screen; the note does not speak of the API (G8). The crate's author
saw most completed records with order id 0, and with client id 0, on TWS and on the gateway (W1). The crate says the
permanent id is the key, the quantity field is the unfilled part, and a rejected order shows as cancelled (C1, C3).

**Runs:** RUN-17 steps 2, 7, 10, 11; the reader on the same day, after the restart, and on the next trading day.

| Must be observed | How |
|---|---|
| The order itself, with final status and filled quantity | For one filled, one cancelled, one refused and one partly filled then cancelled order: found, by which key (permanent id, reference, order id), status, filled quantity |
| Also after a reconnect | The same four, read by a new connection |
| How long they stay listed | Same day, after the restart, next trading day |

**LIMITED:** found by permanent id or reference only, or only until the restart; the policy names the key and the window.
**UNSUPPORTED:** a finished order of the session cannot be found.

### T-CONF-010 Execution history recovery

**Documentation.** By default executions since midnight; the TWS Trade Log setting widens this to seven days, and IB
Gateway cannot change it (R5). The request itself is described as the current day only (R19), the reply as the last 24
hours (R20). The older filter has no day field (R21). The crate's filter has `last_n_days`, at most 7, and
`specific_dates` (C3). Its author asked a **paper gateway** on 2026-09-27 and 2026-11-16: the default form gave today only,
`last_n_days` up to 7 gave fills of earlier days, and larger values gave none (W1). Whether the gateway had restarted
between those fills and the request: not stated. Commission reports come with the request (R19).

**Runs:** RUN-17 step 11; RUN-20B, which asks after a restart. **Must be observed:** the execution made while the program
was away comes back with the same execution id the reader sees later; nothing of ours is missing against the capture of
the whole day; on the next trading day the answer to each of the three forms; whether a second identical request gives
more than the first. **LIMITED:** the current day only, or a window of days; the policy names it. **UNSUPPORTED:** a
missed execution of the same day does not come back.

### T-CONF-011 Execution corrections and busts

**Documentation.** A correction arrives as one more execution report whose id differs only after the last period (R5,
R21). There is a flag for a pending price revision (R21). How a bust is reported: not found.

**No run can show it.** A correction or a bust cannot be caused on any account. Every run records whether one arrived.
**Next milestone:** M7, live use (ADR-0039, "Cells whose event may never occur").

### T-CONF-012 Late fill after a confirmed cancel

**Documentation.** `PendingCancel` does not promise a cancel (R1, C3). The crate's author saw fills overtake a cancel that
was sent within 10 ms of the order (W1). A fill after `Cancelled`: not found.

**It cannot be forced.** RUN-17 watches for it in steps 6, 9 and 12: after every confirmed cancel, any execution with that
permanent id is recorded with its time, for 30 minutes and in the reader's lists of the next day. **If it is seen:** the
identity it carries. **If not:** "could not be provoked"; next milestone M7 (ADR-0039).

### T-CONF-013 Commission reports

**Documentation.** A commission report follows an execution (R5, R20). It holds the execution id, amount and currency
(C3). When it is final: not found. The crate says some executions never get one, combination-level ones among them (C3).
Its author saw it on paper TWS 1 to 20 ms after the execution of an option (W1).

**Runs:** RUN-17, 18, 19; RUN-20B. **Must be observed:** one report for each single-leg and leg execution, joined by
execution id, and its delay; whether the same reports come with the next-day request (CR-190), for each of its three
forms, and equal or changed; whether commission and fees come as one amount. **LIMITED:** a report is missing for some
executions, or changes later. **UNSUPPORTED:** no report. Paper commissions are simulated; the note says that the final
amount on a live account is not shown.

### T-CONF-014 Option contract mapping

**Documentation.** A contract id is IBKR's unique contract identifier; a contract also has a trading class, a local
symbol in OCC form, a last trading day, strike, right and multiplier (R21). An incomplete contract returns every match
(R17, R18). Large requests are slowed down (R17, R18). The crate's author saw that an SPX option settled in the morning
carries the day before as its last trading day, that index options state times in Central time while some stock option
rows carry a wrong zone label, and that SPY options trade until 16:15 New York time (W4).

**Runs:** RUN-16A steps 3 and 4; RUN-18.

| Must be observed | How |
|---|---|
| ContractId to native and back, per class | For every contract of the window: class, expiry, strike and right give one contract id; the id alone gives the same four back. Counts: asked, matched once, not listed, matched twice |
| A mapping that resolves to two is refused | Step 4: without a class the venue returns more than one contract and the program refuses; with the class it returns one |
| Fields the registry needs | Multiplier, last trading day, last trade time with its zone, minimum tick and market rule: present or not, for each class |

**LIMITED:** a class needs an extra field or its last trading day is shifted; the policy names the rule. **UNSUPPORTED:**
a class cannot be mapped one to one.

### T-CONF-015 Sign-in at start and re-authentication

**The gateway's daily restart is used:** RUN-16A step 8, once, at the time the owner sets. Unusable for 2 to 20 minutes
(estimate).

**Documentation.** The gateway needs a person at its window to sign in; running without a window is not supported (R13,
R14). It can restart by itself each day at a set time without a new sign-in (G2, G3, R13). Once a week, Sunday at 01:00
Eastern time, the security token ends and the next sign-in is by hand; a sleeping computer can miss the restart (G3).

**Run:** RUN-16A steps 1 and 8. **Must be observed:** what the gateway sends at connect; whether anything except the
account name tells paper from live (CR-48); the restart as listed in step 8, and its length. Token renewal through one
store: not applicable, because the gateway holds the session and the program holds no token. The weekly sign-in is stated
from documentation; no planned run spans a Sunday. **LIMITED:** the owner must act after a restart or each week; the
policy says so. **UNSUPPORTED:** no unattended restart.

**Recorded beside the row,** for the rows of D-54. They decide no cell.

| Question | Where | Recorded |
|---|---|---|
| CR-160: which steps does a person do at the gateway? | M1b-05 and the restart of RUN-16A | Each step in the owner's own words, and whether a second factor was asked for. No port, no account, no name |
| CR-160: what tells a program that the setting is read-only? | RUN-16A steps 1 and 2; RUN-16B; the last reader of group 3 | The message, code or missing reply that comes only while the setting is on; or that there is none |
| CR-169: does one gateway serve the paper and the live account at once? | M1b-05; RUN-16A step 1 | Whether the sign-in window asks for one of the two; that one account is reported. No run signs in to a live account (ADR-0043 point 1) |
| CR-188: does the gateway give a time that can check the computer's clock? | RUN-16A steps 7 and 7a; RUN-21H | Difference and answer time, as a distribution. The older reference says the time follows the server, "not local computer" (R20). If the runs contradict that, it is no source. A gateway that only repeats this Mac's clock shows no difference either, so a small difference does not show whose clock it is: without evidence from step 7a the point is not decided. The time of an execution or of an account update is none either |
| CR-188: does the system say whether its clock is right? | RUN-16A step 1 | What macOS answers. No run is on Windows or Linux. No run changes this Mac's clock, so none shows a wrong one |

### T-CONF-016 Reconnect and resync

**Uses the same restart as row 015,** and the ten minutes without a network of RUN-16A step 7a. Its other disconnects
close only our own connection; the gateway stays usable.

**Documentation.** Code 1100: the gateway lost its link to IBKR. 1101: restored, market data lost. 1102: restored, market
data kept (R6). The client must notice a broken socket itself (R12, R20). A keep-alive message of the API: not found. The
crate ends every open stream at a reset and does not resume it (C1, C7); order events sent while away are not replayed
(C0). Its author saw the socket stay open while the gateway's own link was down (W2), and saw working and filled orders
again on a new connection to a paper gateway 3 seconds later (W1). Code 1104 names orders not created during such an
outage (C4).

**Runs:** RUN-16A steps 7, 7a and 8; RUN-16B; RUN-17 steps 10 and 11.

| Must be observed | How |
|---|---|
| Open orders, executions and positions are resynced | After each reconnect the lists equal what the capture says they must be; time from connect to the last end marker |
| Nothing is sent again | The capture of our own bytes holds no order message between the disconnect and our next step; the venue shows one order of ours |
| Orders of the earlier session can still be cancelled | Step 10: the cancel, sent by the new connection under the same client id |
| How and after how long a dead connection shows (CR-50) | RUN-16A step 7: the silent stream; the first request that fails, and when |
| A gateway that runs while its own link is down (CR-171) | RUN-16A step 7a: codes 1100 to 1102 and their times; what is still answered. This is what "no broker can be reached" rests on |

If 1100 comes by itself, an order run treats it as a fault (§2): it looks up, cancels and stops, and the note gives the
codes, their times and what the lookup showed.
**LIMITED:** the resync works but a dead link shows only through a request of our own; the policy is a regular request.
**UNSUPPORTED:** an order or an execution of the session stays invisible after a reconnect.

### T-CONF-017 Native OCO or broker-side stop

**Documentation.** Orders with one group name cancel each other; types 1 and 2 protect against overfill because only one
order of the group is routed at a time, type 3 does not (R15). Stop orders are offered for options (R16). On paper, stops
are always simulated (G4). The crate's author saw the second order end when the first was cancelled, on TWS and on the
gateway, and an order placed after its group had filled refused with 201 (W1).

**Run:** RUN-20D. **Must be observed (information only):** whether the second order ends when the first is cancelled, and
when the first fills; the stop's status while it waits. No result changes a rule: protection is engine-managed (13).
**LIMITED** or **UNSUPPORTED:** the group or the stop is refused.

### T-CONF-018 Buy-to-close of one leg of a spread

**Documentation.** A position request sends all positions, an end marker, and then only changes (R11). The crate's author
saw a closed position come as a row with quantity zero (W3). Closing one leg of a combination: not found.

**Run:** RUN-19 step 5. **Must be observed:** the single-leg buy is accepted while the long leg is held; its execution;
then, from new position requests made after that execution, the short leg gone or zero and the long leg unchanged; whether
any request made after the execution still showed the old quantity; the time to the first right answer.

**Rule, fixed before the run.** There is no harmless lag: an old answer that comes after the execution says "still short",
and a second buyback would open a long position. **LIMITED:** any request made after the execution shows the old
quantity, even once. The policy is that a second order needs two answers in a row that agree with each other and with the
executions, and it names the longest lag seen. One run without a lag does not prove that there is none; the note says so.
**UNSUPPORTED:** the answer is still wrong after 60 seconds, the time the owner has before an automatic buyback anyway (18,
`spread.leg_exposure_owner_window_s`), or the leg cannot be closed alone.

### T-CONF-019 Expiry reporting

**The gateway's daily restart falls into RUN-20B** (§4): 2 to 20 minutes unusable (estimate).

**Documentation.** IBKR's statement has a section for exercises, assignments, expirations, and cash settlement of index
options (G9). A message over the API for any of these: not found. The crate has a field for an exercise or lapse on an
execution (C3). Its author saw a requested exercise reported as executions without a commission report on TWS, and held
pending on the paper gateway; expiry itself was not observed (W1). How a paper account processes expiry: not found (§8,
X10).

**Runs:** RUN-20A, 20B, 20C.

| Must be observed, for each of E1 … E5 | How |
|---|---|
| The events, and when | Every message after the close that names the contract: type, fields, time. None is a result too |
| What there is without an event | The time the position is gone or zero; the change of cash (yes or no, sign, matches the settlement or not); stock delivered, and its quantity against the first list; the statement line |
| Which of these arrives first, and whether it is the same for all five | From the readings of the evening and the next trading day |
| What IBKR does by itself (31 §5a, ADR-0041) | For SPXW (E1, E2), SPY (E3) and QQQ (E5): whether it exercises the option in the money, and whether it sells the position before the close, and when |

**LIMITED:** no event, but a combination of position, cash and statement line that is certain; the policy names it.
**UNSUPPORTED:** the outcome of a lot cannot be known from the venue. A paper account may not process expiry as a live
one does: what the paper run leaves open waits for M7. If the price crosses a strike before the close, a position can show
something else than planned; the note then says "not shown".

### T-CONF-020 Rate and pacing limits for orders

**Documentation.** 50 messages a second, hence 50 orders a second; at most 20 active orders per contract, side and
account (R7). Code 100 above the limit (R6). The crate's documentation says IBKR ties the limit to the data lines, about
lines divided by two, shared by all clients of one gateway, and may end a session that keeps exceeding it (C2). A gateway
setting chooses between slowing down and rejecting (G1).

**Run:** RUN-20E, once (B8), with requests that are not orders, after RUN-21D has counted the lines. **Must be observed:**
how many requests of the burst were answered, the code and what it carries, whether the connection stayed up, and that
normal requests work afterwards. **Not shown:** the behaviour with the setting off, and the limit of 20 active orders;
both stay documentation. **LIMITED:** a limit other than the documented one, or a disconnect at the first excess.
**UNSUPPORTED** does not apply. If the burst cannot be sized (§3, point 5), it is not run and the cell keeps that reason,
with M2 as its milestone.

### T-CONF-031 Account summary

**Documentation.** The first request returns all values; after that, **changed** values come every three minutes, and the
interval cannot be set; two summary subscriptions at most (R9). Account updates come every three minutes, or at once when
a position changes (R10), with a time of the last update (R20). A summary row has account, tag, value and currency, and
no time (C6). The crate's documentation says rows also come when nothing changed (C1).

**Runs:** RUN-16A step 6, and the subscription held during RUN-20A and then by the reader until the restart.

| Must be observed | How |
|---|---|
| Net liquidation value and buying power, with a time | Present in both sources; which one carries a venue time and which only our time of receipt |
| The refresh interval | The distribution of the time between two arrivals of each value, in both runs; and whether anything was held at the time |
| What comes when nothing changes | Rows with the same value, an end marker, or silence |
| A fresh request | Whether cancelling and asking again returns all values at once, and with what delay |

**Figures, fixed before the run.** Expected: a new row at least every **200 seconds** (the shipped value of 18,
`venue.{venue}.account_summary_max_age_s`). The largest age that can be configured is **600 seconds**. **LIMITED:** no venue
time; or an interval above 200 and up to 600 seconds, and the policy names it; or silence above 600 seconds while nothing
changes, if a fresh request returns all values, and the policy is that request. **UNSUPPORTED:** one of the two values is
missing, or neither the stream nor a fresh request keeps the age below 600 seconds. If nothing is held during RUN-16A and
that run is silent, only the figure of RUN-20A counts (§9, F2).

### T-CONF-032 A sell accepted while a buy on the same contract works

**Documentation.** Not found on an IBKR page that could be read. The crate's author saw on paper TWS, on 2026-11-24, a
combination buy rejected with 201 while a sell of one of its legs worked, with the text "Cannot have open orders on both
sides of the same US Option contract" (W1). A single-leg pair was not reported.

**Run:** RUN-17 step 6. **Must be observed:** the held quantity is 1 before the sell; the buy is working; the sell is
accepted and working, or refused with a code and its text; the state of the buy afterwards; both orders confirmed dead and
the held quantity read again before any other sell. The sell is never above 1. **LIMITED:** accepted only in some form.
**UNSUPPORTED:** refused; the code is the reason. The rule for that case is not written (CR-36).

### T-CONF-033 Day order for every order class

**Documentation.** The time in force is a field of the order; `DAY` is "Valid for the day only" (R24). A flag lets an order
also work outside the regular hours (R24). Which status an unfilled day order gets when its session ends: not found.

**Runs:** RUN-17 steps 1 and 8; RUN-18; RUN-19 steps 1 and 2; RUN-16A step 3; RUN-20A part 2. No order is sent for this row
alone but the last one.

| Must be observed | How |
|---|---|
| Accepted as a day order | A limit order, a market order and a combination order, each sent with `DAY`: accepted, and the time in force that the open or the completed order gives back |
| In which sessions it works | The hours in the contract details, against the moment the order of RUN-20A ended. The runs see the regular session only; the others stay documentation |
| The end of an unfilled one | RUN-20A part 2: status, code, time and filled quantity; and whether the reader finds the order in the completed list |

**LIMITED:** one order class takes no day order, or it ends at another time than the session; the policy names it.
**UNSUPPORTED:** a limit day order is refused. The part on combinations is certified by the adapter in M4 (26 §2).

## 6. Behaviour of 31 §5a, and where it is shown

| Documented behaviour | Run and row |
|---|---|
| A combination fill is reported per leg and again as a whole | RUN-19; row 006 |
| No event for expiry or cash settlement of index options | RUN-20A, 20B; row 019 |
| Executions of the current day only | RUN-20B; row 010 |
| Error callbacks with an order id include warnings | RUN-17 steps 3 and 4; rows 001, 003 |
| The quantity of a change is the total | RUN-17 step 9; row 003 |
| A terminal code says whether trying again can help | RUN-17 steps 3 to 5 and 8; rows 001, 002 |
| What the broker itself does with an expiring long | RUN-20A, 20B; row 019 |
| An order that ended reports its final filled quantity | RUN-17 step 9; rows 005, 007 |

## 7. Rows that no run in M1b can show

| Row | Why | Milestone |
|---|---|---|
| 011 | A correction or a bust cannot be caused | M7 |
| 012 | It is watched for and cannot be forced | M7 |
| 004 | Nothing to run: the venue has no such request, as far as was read | — |
| 007, and the partly filled part of 003 | Only if no partial fill comes in three tries | M2 |
| 015, the weekly sign-in | No planned run spans a Sunday | M2 |
| 015, whether the read-only setting hides working orders (CR-160) | No order of ours works while the setting is on | M2 |
| 016, codes 1101 and 1102, and the gateway without its own link (CR-171) | The code that does not come in RUN-16A step 7a; all of it, as "not shown", if the owner skips the step | M2 |
| 019, the parts for SPY and QQQ | Only if the available funds do not cover the stock (RUN-20A) | M2 |
| 019, a live account's expiry processing | Paper trades do not settle at a clearing house (G4) | M7 |
| 020 | Only if the burst cannot be sized | M2 |
| 033, the end of an unfilled day order | Only if RUN-20A part 2 is not sent or is cancelled | M2 |

## 8. Contradictions with the specification and the task list, for the owner

Nothing here is decided. "Reported" means the crate's author or documentation says so and IBKR's text was not found. The
numbers are those of the first version; what was no contradiction moved to §9.

| # | What the documentation says | Place |
|---|---|---|
| X1 | **Read-only setting.** The gateway guide of 2026-11-18 says the mode shows all information, orders and trades included, and blocks changes (G1). The older reference says order information is not available in that mode (R13). The two IBKR texts disagree, and the task list rests on the second | Task list §6 rule 7 and §9 |
| X3 | **A sell beside a working buy.** Reported: rejected with 201 (row 032). Protection is owed at the first fill while the rest of the entry still works; at IBKR that sell may be refused. The reverse holds too: a buyback of a short leg may be refused while a sell on that contract works | REQ-PRT-001, 07; REQ-SPR-012; 31 §4 row 032; CR-36 |
| X4 | **A summary with nothing new.** IBKR's text says only changed values are sent again (R9); the crate says unchanged ones too (C1). If IBKR's text holds, an account without changes falls silent, its summary passes the age limit, and new entries are blocked although the value is right | 30 §3, REQ-RSK-005; 18 `venue.{venue}.account_summary_max_age_s` |
| X7 | **A refusal without its order.** Reported: a change to a total below the filled quantity is refused under order id 0 (W1). The rule for refused changes expects the code with its order | 31 §5a; ADR-0039 B11 (b); 08 T-FSM-038 |
| X8 | **The gateway can send an order again, by itself.** Since 10.40 it has a setting that keeps orders and submits them again after a lost connection **and after an automatic restart** of the gateway (G1, G7). The engine never re-sends after a restart, and with this setting on the gateway would. No text names a required value for it | REQ-A-013; 18; 28 |
| X10 | **Expiry on paper.** The task list says IBKR documents that a paper account's exercise and expiry processing differs. In the paper account page read (G4) nothing is said about it | Task list M1b-20 |
| X11 | **Penny prices on paper.** SPY and QQQ options have a one-cent grid, and a paper account gives no penny fills on US options (G4). This touches every later paper test of a fill, not only the spike | 11 §2; 27 §2 M2 (REQ-TEST-012) |
| X13 | **The message limit.** The specification says about 50 messages a second **per connection**. Reported: about the data lines divided by two, for **all clients of one gateway together** (C2). Two adapters or tools on one gateway then share one budget | 31 §4 row 020; REQ-A-031 |

**A gap, not a contradiction. X12:** at most 20 active orders per contract, side and account (R7). No text names this limit
among the capabilities the adapter declares (REQ-A-031).

## 9. Findings for the adapter

Useful, and in no conflict with the specification. "Was" gives the number of the first version.

| # | Finding | Was |
|---|---|---|
| F1 | Executions of earlier days can be asked for: reported for a paper gateway, up to 7 days (W1). 31 §5a marks "current day only" as unverified and its rules fail safe, so nothing is wrong; if row 010 shows a wider window, recovery on a later day gets a second source | X2 |
| F2 | On an account that holds nothing, the summary may show no refresh at all (R9). The interval must be measured while something is held | X5 |
| F3 | An order id must also exceed the ids that the request for all clients' open orders returned (R1). The crate's author saw order ids counted per client (W1). With one fixed client id the rule of 05 §1a holds | X6 |
| F4 | Code 1100 leaves the socket open (W2). It fits "partial outage" of T-FSM-082. The API has no keep-alive that was found, so "late" needs a request of our own; its figures are open (CR-50) | X9 |
| F5 | The crate's own reconnect does not update the account list, and sends the market-data type by itself if one was set (C0, C1). An adapter that must compare the account before its first request makes a new client for every connect | new |
| F6 | A completed order is found by permanent id. Order id and client id can be 0 (W1) | new |
| F7 | The first executions request after a start can return fewer rows (W1, on TWS). Ask twice and compare | new |
| F8 | An order whose connection broke right after the submit and that no list shows is UNKNOWN, not "not accepted" (05 §1a, 08) | new |
| F9 | The tick changes at 3.00 for SPXW. The price must be put on the grid of the result, not of the quote | new |
| F10 | REQ-SPR-013 asks for a position observed after the last execution. If row 018 shows a lag, one such answer can be old; two that agree with each other and with the executions are needed | new |
| F11 | A refusal with 103, 110 or 200 brings no order status (W1). The code itself, with the order absent from the open list, is the end of the order | new |
