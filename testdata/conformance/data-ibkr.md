# IBKR market data: documentation notes and run sheets

Task M1b-10. Rows T-CONF-021 … 029 of 31 §5. Written 2026-12-24, corrected the same day after an independent review, then
brought in line with D-54.

**What this is.** For each row: what the documentation says, and the exact plan of the run that will test it. Nothing
has been run and no broker was contacted. No cell is proposed. The evidence notes (task list §5) are added after the
runs. No quote value stands here or in any note: only presence, types, counts and times.

**How the pages were read.** On 2026-12-24, through a tool that returns an extract of a page, not the page itself. The
strict review (M1b-13) checks each statement at its address. "Not found" means: not in any page listed in §1. "Chosen"
marks a figure that no source gives and this sheet sets before the run.

## 1. Sources

All read on 2026-12-24. The keys belong to this file only.

**R: IBKR's older API reference.** Base address `https://interactivebrokers.github.io/tws-api/`. IBKR marks it
deprecated and points to its new site, which could not be read (§3, point 1).

| Key | Page | Key | Page |
|---|---|---|---|
| R1 | `market_data.html` | R10 | `historical_bars.html` |
| R2 | `top_data.html` | R11 | `historical_data.html` |
| R3 | `md_request.html` | R12 | `historical_limitations.html` |
| R4 | `tick_types.html` | R13 | `message_codes.html` |
| R5 | `option_computations.html` | R14 | `initial_setup.html` |
| R6 | `tick_data.html` | R15 | `connection.html` |
| R7 | `market_data_type.html` | R16 | `order_limitations.html` |
| R8 | `market_depth.html` | R17 | `interfaceIBApi_1_1EWrapper.html` |
| R9 | `support.html` | R18 | `classIBApi_1_1Contract.html` |

**G: IBKR's current guides.**

| Key | Page | Address | Page date |
|---|---|---|---|
| G1 | IB Gateway, API settings | https://www.ibkrguides.com/ibgateway/api-settings.htm | 2026-11-18 |
| G2 | Manage the paper trading account | https://www.ibkrguides.com/clientportal/papertradingaccount.htm | 2026-10-23 |

**C and W: the `ibapi` crate**, a community library and not IBKR. Version 6.2.0 of 2026-12-06. The W pages are dated
observations by its author, mostly on paper accounts: hints for what to look for, never evidence for a cell.

| Key | Page | Address |
|---|---|---|
| C1 | `Client` | https://docs.rs/ibapi/latest/ibapi/struct.Client.html |
| C2 | `ClientBuilder`, `RateLimiter` | https://docs.rs/ibapi/latest/ibapi/struct.ClientBuilder.html, https://docs.rs/ibapi/latest/ibapi/struct.RateLimiter.html |
| C3 | `OptionComputation` | https://docs.rs/ibapi/latest/ibapi/contracts/struct.OptionComputation.html |
| C4 | `market_data`: `realtime` (`TickPrice`, `TickTypes`), `historical` (`BarSize`, `WhatToShow`, `HistoricalDataBuilder`) | https://docs.rs/ibapi/latest/ibapi/market_data/index.html |
| C5 | `notices`: `Notice`, `LinkState`, the code lists | https://docs.rs/ibapi/latest/ibapi/notices/index.html |
| W1 | Observed market data | https://raw.githubusercontent.com/wboayue/rust-ibapi/main/docs/wire-facts/market-data.md |
| W2 | Observed protocol behaviour | https://raw.githubusercontent.com/wboayue/rust-ibapi/main/docs/wire-facts/protocol.md |
| W3 | Observed contract behaviour | https://raw.githubusercontent.com/wboayue/rust-ibapi/main/docs/wire-facts/contracts.md |

## 2. Common setup

**Account and gateway.** The owner's paper user; during a run nothing else is connected to the gateway; the port and the
client ids come from the owner's settings file. **The guard is that of `execution-ibkr.md` §2:** the one named port, the
refused client ids and 0, the check of the operating system before the connect and every two seconds, and the account
compared at every connect before any other request. If it fails during a run, the program cancels its subscriptions,
disconnects and ends. It does the same on code 10197 (another session took preference). The check of
`IBAPI_RAW_CAPTURE_DIR`, the rule on output, the end on codes 326 and 10141, and the crate's reconnect switched off are
those of that section too.

**One process.** All runs of the day are steps of one program in one process, RUN-21H included. The guard would end a run
beside which a second process is connected.

**After code 1100** the program sends nothing new, records what follows for at most ten minutes, and ends if the link is
not back.

**Read-only setting: as found before, on during, as found after** (G1). The owner changes it. The API message log stays
off: it is a file outside our capture filter, and it always holds historical bars (R9).

**No program of this file has an order request in its code.** Largest quantity: none. Orders: 0. The account's positions
and orders are not read, not touched and not named. Every run ends flat because it opens nothing.

**No run of this file restarts the gateway or cuts its link.** RUN-21E closes only our own connection.

**What is captured.** Message type, tick type, field names, presence of a field, market-data type, codes, counts, wall
and monotonic time of receipt. Prices, sizes, Greeks and bar values are dropped before the disk until the licence row of
31 §6 allows them (B10). For a value the program notes only: present, absent, zero, or a "not available" mark.

**Never used.** The regulatory snapshot, because it costs a fee for each request (R3). Any request that switches the
session to delayed data without the step saying so.

**The scan window.** w strikes on each side of the money, calls and puts, for SPX (class SPXW), SPY and QQQ, expiring
today. The setting `instrument.{instrument}.strike_window` has the default 20 and the range 5 to 60 (18).

| | Strikes per right | One instrument | All three | With SPX, SPY, QQQ and VIX |
|---|---|---|---|---|
| Default, w = 20 | 41 | 82 | 246 | 250 |
| Largest, w = 60 | 121 | 242 | 726 | 730 |

A strike the exchange does not list is counted as "not listed", not as missing.

**How a run ends.** Every subscription and open request is cancelled; the program waits 10 seconds and counts messages
that still come; it disconnects. **A run that died:** closing the program closes its connection, and nothing else is
left. By hand: the owner sees in the gateway that no client is connected. Nothing in the account has to be undone.

**When.** A full trading day, inside group 2 (§4). A run on delayed data proves nothing and is not made, except the first
step of RUN-21A.

## 3. Must be settled before the first run

| # | Point | What was found | Who |
|---|---|---|---|
| 1 | **IBKR's current API reference was not read.** `https://www.interactivebrokers.com/docs/tws-api/` answers the reading tool with "403 Forbidden". No way round it was tried | The statements that rest only on R pages must be confirmed there by a person. Pages seen in a search and not read: `/doc/md/market-data-limitations`, the pages below `/doc/market-data-historical/historical-data-limitations/`, `/doc/pacing-limitations/introduction`, `/doc/error/codes`. Also https://www.interactivebrokers.com/docs/market-data/market-data-users | Reviewer or owner |
| 2 | **Which live user's market data can the paper user receive, and when does it stop?** | Subscriptions belong to a live user name (R1, R14). The paper user gets them by sharing, switched on in the paper account settings (G2, R1); a change takes up to 24 hours (R1). Which live user can be chosen if there are several: not found; IBKR's page on it (https://www.ibkrguides.com/kb/en-us/article-1719.htm) redirects to the site of point 1. It stops while that live user is signed in on a different computer (R1), and it may stop while that live user is signed in to Client Portal (R14). Signed in on the same computer: not found. Code 10197 reports that a live session took preference (R13) | Owner |
| 3 | Which subscriptions exist: options (OPRA), Cboe indexes for SPX and VIX, and SPY and QQQ | Open. The names of the packages that cover SPX and VIX: not found in a page that could be read. Option Greeks need live data for the option **and** its underlying (R5) | Owner; RUN-21A shows what comes |
| 4 | **How many market data lines the user has. This comes first: the message limit may follow from it** | 100 by default; more through booster packs, equity or commissions (R1). At most ten booster packs with 100 lines each (R8). Whether the paper user has the live user's number: not found. The crate's documentation says the message limit is about the lines divided by two, for all clients of one gateway together (C2); 100 lines give the 50 a second of R16. The formula: not found on an IBKR page that could be read | Lines: RUN-21D. Formula: a person, on the site of point 1. RUN-20E of `execution-ibkr.md` needs both |
| 5 | The hours in which shared data may be used (B15) | They follow from point 2: hours in which that live user is not signed in elsewhere | Owner |
| 6 | The versions | The crate as pinned in the lock file, and the gateway's version | M1b-14 |
| 7 | The sign-in | Settled: ADR-0043 allows it, and the owner renewed the freeze with it on 2026-12-24 (D-61) | Done |

**Every row except 029 needs live data.** Without it the cells of 021 to 028 keep that reason, and so do the rows of
`execution-ibkr.md` that need a price.

## 4. The runs, grouped

All runs are made by M1b-21 and form **group 2** of `execution-ibkr.md` §4: one trading day, 09:15 to 16:45 New York time.
After them the reader runs once with the read-only setting off (RUN-16B there, for M1b-16). Every length is an estimate.

| Run | What | Start | Length (estimate) | Rows |
|---|---|---|---|---|
| RUN-21A | Entitlement of each kind | 09:35 | 10 minutes | 021, 026 |
| RUN-21B | Every contract of the window, in blocks | 09:50 | 15 minutes | 021, 022, 023 |
| RUN-21C | Time between two updates | 12:00 and 15:25 | 2 × 30 minutes | 022, 023, 026 |
| RUN-21D | Number of subscriptions at once | 10:15 | 5 to 20 minutes | 024, 025 |
| RUN-21E | Our own connection closed and opened | 10:40 | 10 minutes | 027 |
| RUN-21F | History, small, 70 requests | 11:00 | 30 minutes, stopped at 11:55 | 028, 029 |
| RUN-21G | History, one full window, about 1,210 requests | 13:00 | 20 to 60 minutes, stopped at 60 | 028 |
| RUN-21H | Indexes over the day, 4 subscriptions; 3 options beside them outside the session | 09:15 to 16:45 | 7.5 hours, in the same process as the others | 026 |

RUN-21D needs RUN-21H paused, so that the count starts at zero. If the owner can free the gateway only for a part of the
day, 21A, 21B, 21D and 21E come first: one hour (estimate).

### RUN-21A: entitlement

1. Connect. Ask for live data (type 1). One subscription each: SPX, VIX, SPY, QQQ, and one option of each class at the
   money. Wait 60 seconds.
2. For each, record: the market-data type the venue names, which tick types came, and every code: 354, 10090, 10186 and
   10197 (R13); 10089, 10091 and 10167 (C5, W1).
3. For a kind without live data: cancel, ask once for delayed data (type 3), record what comes, switch back to type 1. This
   shows how "delayed" looks; the kind counts as not entitled.

If options have no live data, only 21F for the underlyings and 21H are still run.

### RUN-21B: every contract of the window

The 246 contracts at w = 20, resolved by contract details first. In blocks of 90, so that the default of 100 lines holds.
Each block is subscribed for 120 seconds, then cancelled. SPX, SPY and QQQ stay subscribed, because Greeks need them (R5).
Recorded per contract: the time to the first bid, ask, bid size, ask size and option computation; which never came; the
market-data type; zero or "not available" marks.

### RUN-21C: time between two updates

One SPXW, one SPY and one QQQ option at the money, and the three underlyings. Twice 30 minutes: 12:00 to 12:30 and 15:25 to
15:55. Recorded: the time between two quote messages of one contract and the time between two option computations, as a
distribution (smallest, median, 95th, 99th, largest); whether bid, ask and sizes of one change come as separate messages;
whether any of them names a venue time (CR-32).

### RUN-21D: number of subscriptions

Options of the largest window in a fixed order, then the underlyings. The first 90 subscriptions go out at 20 a second,
below the documented 50 messages a second (R16). After that one at a time: the next goes out when the one before has
answered, or after one second. It stops at the first refusal (101 is documented, R13) or at 730. Then: hold 60 seconds,
check that the earlier ones still update, cancel ten, add ten, cancel all. Recorded: the count at the first refusal, its
code, whether the refused request harmed an earlier one, and the time until a cancelled line is free. If a refusal comes
among the first 90, the later ones of these 90 are refused too; after them it never goes past the first refusal.

### RUN-21E: reconnect

20 subscriptions. (1) Close our own connection, wait 30 seconds, connect with a new client, send nothing for 30 seconds:
record whether any quote comes by itself. (2) Subscribe the same 20 with new request ids: record market-data type, first
quote, its time against the new connection, and any message under an old request id. The crate's own reconnect is not
tested: after it the account cannot be compared before the first request (`execution-ibkr.md` §2). RUN-21H has a
connection of its own in the same process, with a second client id, and goes on. Codes 1100, 1101 and 1102 are recorded if
they come by themselves on any run.

### RUN-21F: history, small

One request at a time, never the same twice within 15 seconds.

**Every history request has a time limit of its own**, here and in RUN-21G, because the crate waits 30 minutes by default
(C2): 60 seconds, and 180 seconds for the single request over 10 sessions (both chosen). After it the program cancels the
request, counts it as "no answer in time" and does not ask again.

1. The earliest bar time the venue names for: SPX, VIX, SPY, QQQ and one option of each class at the money.
2. One option contract per class: 2-minute bars of the mid (`MIDPOINT`), regular hours, for the last 10 regular sessions,
   **in five requests of 2 days each**. Then the same 10 sessions once in a single request, for information. Then 5-minute
   and 15-minute bars for the same 10 sessions, in two requests of 5 days each for each frame.
3. SPX, SPY and QQQ: the same with trades (`TRADES`).
4. Recorded: requests needed, answer time, bars per session against the expected number, first and last bar time with its
   zone, gaps, whether the single request gives the same bars as the five, and whether today's unfinished bar is marked.
5. Row 029: 2-minute bars of the mid for one option of each class that expired on the session before. Once each.

*Number and time.* 7 requests in step 1, 30 in step 2, 30 in step 3 and 3 in step 5: **70 in all**. In 30 minutes each may
take about 25 seconds (estimate). The hard limits of the page, 60 requests in ten minutes among them, are for bars of 30
seconds or less; for ours a soft slow-down is left (R12). If every request ran into its time limit, the run would take 82
minutes. So no new request goes out after 11:55 (chosen), because RUN-21C starts at 12:00, and the note names what is missing.

*Why five requests.* The step table of the older reference allows 2-minute bars for up to 2 days in one request; for a
week the smallest bar is 3 minutes, so two requests are enough for 5- and 15-minute bars. The page gives the table as an
example of a rule: only a few thousand bars at a time (R12). The crate's author saw much longer requests answered, for a
stock: a year of 1-minute bars in 15 seconds, on a paper gateway (W1). The plan follows the table; the single request
shows whether the split is needed.

*The expected number of bars* is computed for each class and day from its regular hours in the exchange calendar (11), and
never from a fixed figure. The contract details list hours for the week around the request only (W3); they check the
calendar for those days. 195, 78 and 26 bars of 2, 5 and 15 minutes hold for a session of 390 minutes only. SPY options
trade until 16:15 (W3): 203, 81 and 27. For QQQ the crate's author saw a last trade fifteen minutes after the early close of
a short day (W3), so the same is likely there.

Ten sessions are taken for every frame because 26 §2b asks for them (ADR-0040). A contract that was listed later than
ten sessions ago has fewer; its first bar time shows that.

### RUN-21G: history, one full window

SPX at the largest window: 242 contracts, 2-minute bars of the mid over 10 sessions. With 2 days in one request that is
five requests for each contract, **1,210 in all** instead of 242. 4 at once (`md.history.max_parallel`, default 4), through
the crate's limiter at 25 messages a second (C2). Contract by contract, nearest to the money first, so that a stopped run
leaves complete contracts.

*What that does to the length.* With 4 at once, 1,210 requests end within 60 minutes only if an answer takes less than 12
seconds on average, and within the 30 minutes of row 028 only below 6 seconds. No source gives the answer time for such a
request. RUN-21F measures it just before, but with one request at a time; four at once may be slower. So the length stays
an estimate until the run itself. If RUN-21F already shows more than 12 seconds, the note says beforehand that the run will
probably be stopped.

Recorded: total time, answer times, requests without an answer in time, contracts complete after 30 minutes and at the
end, codes 100, 162, 165, 420, a disconnect. A contract with a request that had no answer counts as not filled. **It
stops** at the first pacing message, at a disconnect, or after 60 minutes, and the note gives the number filled by then.
It is not repeated.

### RUN-21H: indexes over the day

SPX, VIX, SPY and QQQ, from before the open until after the close, on a second connection of the same process. The guard
of `execution-ibkr.md` §2 would end the day's runs if this were a process of its own. Recorded: tick types that come for
an index, time between two updates, any venue time, first message after the open, last after the close, the longest
silence.

**The closed session (CR-184, CR-185).** The same connection also holds one option of each class at the money: from 09:15
to 09:45 one that expires today, so that these three lines are free again before RUN-21B, and from 15:55 to 16:45 one of
the next expiry, because one that expires today proves nothing after the close. At 09:15 the strike is the listed one
nearest to the previous session's close of the underlying, which the venue sends as tick type 9 (R4); a class without it
is left out in the morning. At 15:55 it is the one nearest to the underlying. Recorded for each of the seven, before the
open and after the close: what comes (type, tick type, present or marked "not available"), the longest silence, and the
time of the first quote with both sides. A server-time request each minute shows whether the link is alive while no quote
comes, and how far the gateway's time is from this Mac's clock (CR-188, row 015 of `execution-ibkr.md`). No extra time.
**Not shown:** what comes before 09:15, in the night and at a weekend.

## 5. Rows

Each row names its run, what must be observed for each item of 26 §2b, and what would make the cell LIMITED or
UNSUPPORTED.

### T-CONF-021 Options NBBO streaming

**Documentation.** A market data request sends bid, ask and their sizes by default (R3, R4). They are sampled, not every
change: every 100 ms for US options, 250 ms for stocks and others (R2). Without the subscription: 354, 10090 or 10186
(R13). With live permission the type "live" is reported by itself (R7). Whether the size of the option quote is that of the
national best quote or of one exchange: not found.

**Runs:** RUN-21A, 21B.

| Must be observed | How |
|---|---|
| Bid, ask and both sizes for every contract of the scan window | Counts: asked, not listed, all four present, one side missing, nothing. For each missing side, whether it was sent as a mark or never sent |
| A missing entitlement is reported, never shown as zero | The code per kind, and that no zero price came in its place. If every kind is entitled, this item is shown only by documentation, and the note says so |

**Figures, chosen before the run.** (1) Every listed contract of the window has shown both sides and both sizes, or a mark
that a side is missing, within **15 seconds** of its subscription. (2) For the option at the money, 95 of 100 times between
two updates are at most **2 seconds** in both periods of RUN-21C. The two figures are the engine's own limits:
`market.feed_stale_s` and `md.exec_quote_max_age_ms` (18). A quiet contract may be slower without fault, so (2) is judged
only at the money.

**LIMITED:** (1) fails for some contracts, or (2) lies above 2 and up to 15 seconds, or quotes come only for a part of the
classes or only in blocks; the policy names it. **UNSUPPORTED:** no live option quotes for this user, or (2) above 15
seconds.

### T-CONF-022 Quote source timestamps

**Documentation.** The tick types for bid, ask and sizes carry no time (R4), and neither do the crate's types (C4). Type 45
is the time of the last trade, not of a quote (R4). Tick-by-tick data of the kind "BidAsk" has one time in whole seconds,
for both sides together; **for options it is offered only for the past, not in real time** (R6).

**Run:** RUN-21C. **Must be observed:** whether a bid or an ask of an option names a venue time of its own; if not, the
delay between messages of one change, which tells how good the time of receipt is as a substitute. **LIMITED:** no time per
side; the policy then says that our time of receipt is used and marked `NO_SOURCE_TS` (11 §3a). **UNSUPPORTED** does not
apply while a time of receipt exists.

### T-CONF-023 Venue delta and IV per contract

**Documentation.** Option computations come with a market data request: for bid, ask, last and the venue's model, each with
implied volatility and Greeks (R4, R5). They need live data for the option and its underlying (R5). They have no time (R5,
C3). The crate's author saw values not available sent as −1 or −2 (W1).

**Runs:** RUN-21B, 21C. **Must be observed:** for every contract of the window, the model computation with delta and implied
volatility present or marked "not available"; how many never get one, by distance from the money; any venue time; time
between two computations. **LIMITED:** no time of their own, or missing for a part of the window; the policy names the time
used and the source of the missing ones (02). **UNSUPPORTED:** no computation for a class.

### T-CONF-024 Concurrent subscription capacity

**Documentation.** 100 market data lines for a user by default; TWS and the API of the same user share them; more through
booster packs, equity or commissions (R1). Code 101 above the limit (R13). Market depth is counted apart (R8). Historical
requests: at most 50 open at once (R12).

**Run:** RUN-21D. **Must be observed:** the number at the first refusal, which is what REQ-STU-014 reads, for one user on
one gateway; the code; that the refusal harms no earlier subscription. Greeks come on the same line as the quote, so they
need no count of their own; the run confirms that. The limit of 50 historical requests stays documentation. **LIMITED:** a
number below 250, or a number that is not constant. **UNSUPPORTED** does not apply.

### T-CONF-025 Full scan-window breadth

**Documentation.** As row 024. **No run of its own:** the number of RUN-21D is compared with the table of §2.

| Must be observed | How |
|---|---|
| The window's count against the capacity | 250 at the default window and 730 at the largest, against the measured number |
| A shortfall is LIMITED with a config policy | With 100 lines the largest window for all three instruments with the four underlyings is w = 7 (94 lines). For one instrument with all four it is w = 23 (98 lines). The note repeats this arithmetic for the measured number |

**LIMITED:** the number is below what the window needs. The policy names the largest window for the configured
instruments; nothing is left out in silence. **UNSUPPORTED:** not even the smallest window (w = 5: 66 contracts and 4
underlyings) fits.

### T-CONF-026 SPX and VIX spot streaming

**Documentation.** How often an index is sampled: not found; the table of R2 does not name indexes. Tick-by-tick data for
indexes exists only for CME (R6). The crate's author saw the bid and ask of an index as −1 with size 0, and a last value
about every five seconds, on delayed data (W1). The last-trade time is type 45 (R4); whether it comes for an index: not found.

**Runs:** RUN-21A, 21H. **Must be observed, for each of SPX and VIX:** it streams live; which tick type carries the value;
whether a venue time comes with it, and in which form; the time between two updates; first and last message of the day; how
a missing entitlement looks.

**Figures for SPX, fixed before the run**, in regular hours, over the times between two updates: at most **2 seconds** for 95
of 100 (that share is chosen) needs no limit. **LIMITED:** no venue time; or above 2 and up to **15 seconds**, and the policy
names the age. **UNSUPPORTED:** above 15 seconds, where the engine calls the feed stale (18, `market.feed_stale_s`), or it
does not stream live.

**For the VIX no figure is set.** How often it is published: not found in a source that was read, so a slow stream may be
the index itself and not the venue. The interval is recorded and not judged; the row judges that the VIX streams live.
**LIMITED:** no venue time, because 26 §2b asks for timestamps on both indexes. **UNSUPPORTED:** it does not stream live.
The two results are given apart.

### T-CONF-027 Quote epoch at reconnect

**Documentation.** After a loss of the gateway's link: 1101, data lost, ask again; or 1102, data kept (R13). After a broken
connection of the client all requests must be made again by the client (R15, R17). An epoch, or a sequence number in the
quote stream: not found. The crate counts the restorations of the gateway's link (`LinkState`) and ends every open stream at
a reset (C1, C5). Its author cut the internet several times and saw 1102, never 1101 (W2).

**Run:** RUN-21E. **Must be observed:** the end of our own connection is seen, so the adapter can start a new
epoch; no quote comes without a new request; no message under an old request id is taken as current; whether the first
quote after a new request is fresh or a stored one. 1101 and 1102 cannot be caused without cutting the gateway's link, and
RUN-16A step 7a, which does that, holds no quotes; if they do not come by themselves, that item stays "could not be
provoked", with M2 as its next milestone. **LIMITED:** the venue gives no epoch and no sequence number; the policy says
that the adapter makes both.
**UNSUPPORTED:** old and new quotes cannot be told apart.

### T-CONF-028 Intraday candle history for premium charts

**Documentation.** Bars of 2, 5 and 15 minutes exist (R10). For options: trades, mid, bid, ask; for indexes: trades only
(R10). History needs the same subscription as streaming; there is no delayed history (R11). For bars of one minute and more
the hard pacing limit is lifted, with a soft slow-down and possible disconnection; at most 50 open requests (R12). End-of-day
data for options is not offered (R12). Code 162 is the general error of the history service (R13); the crate says it covers
pacing and missing data alike (C4), so its text must be recorded. For 420 the page points to pacing violations (R13). The
step table allows 2-minute bars for up to 2 days in one request (R12); longer requests were seen answered (W1).

**Runs:** RUN-21F, 21G.

| Must be observed | How |
|---|---|
| Candles of each frame's own basis over 10 sessions | 2, 5 and 15 minutes: bars received against bars expected, per session; mid for options, trades for the underlyings |
| Ten sessions of 2-minute history for one option contract | Same count; first bar time; five requests against one |
| Pacing measured | RUN-21G: time to fill one instrument's largest window, answers per minute, any slow-down, any pacing message |

**Figure, fixed before the run:** one instrument's largest window is filled within **30 minutes**, the interval of the
engine's own top-up (18, `md.history.topup_interval_min`). **LIMITED:** it takes longer, fewer sessions come than asked, or a
frame is missing; the policy names the window that fits into 30 minutes, from the count reached by then. **UNSUPPORTED:** no
intraday bars of the mid for options.

### T-CONF-029 Historical option data served

**Documentation.** "Expired options" are named among the data that is not available (R12). Code 166 reports an expired
contract (R13). A contract can be asked for with its expired flag only for futures (R18).

**Run:** RUN-21F step 5. **Must be observed (information for research only):** the code for each class, or the bars that
came. No rule depends on it. **LIMITED:** only for some days after expiry. **UNSUPPORTED:** refused, as documented.

## 6. Rows that no run in M1b can show

| Row | Why | Milestone |
|---|---|---|
| 021 … 028 | Only if the paper user has no live data (§3, point 2) | The milestone the owner names with the subscription; M2 needs them |
| 021, the look of a missing entitlement | Only if every kind is entitled | M2 |
| 027, codes 1101 and 1102 | No run cuts the gateway's link while it holds quotes | M2 |

## 7. Contradictions with the specification, for the owner

Nothing here is decided. "Reported" means the crate's author or documentation says so and IBKR's text was not found. The
numbers are those of the first version; what was no contradiction moved to §8.

| # | What the documentation says | Place |
|---|---|---|
| Y1 | **Tick-by-tick is no way out for option times.** Row 022's note allows for it. The older reference offers it for options only for the past, and with one time in whole seconds for both sides (R6) | 31 §5 row 022 |
| Y2 | **No times for quotes and Greeks.** The specification wants a time of the source for each side and for Greeks. No page that was read names one (R4, R5). For Greeks the fallback of "our time of receipt" is written only for quotes | 11 §3a; REQ-MD-014; 26 §2b row 023 |
| Y6 | **Five or ten sessions.** Settled: since ADR-0040 the frozen 26 §2b asks for 10 sessions of every frame, and this file runs 10 | 26 §2b row 028; CR-30 |
| Y9 | **Ten sessions do not come in one request.** By the step table (R12) one contract needs five requests, one instrument's largest window 1,210 and all three 3,630. The seeding and top-up rules name a number of parallel requests and an interval, and no number of requests per contract | 11 §4; 18 `md.history.max_parallel`, `md.history.topup_interval_min`; REQ-MD-020, REQ-MD-023 |
| Y10 | **One budget for data and orders.** Reported: the message limit is about the data lines divided by two, for all clients of one gateway together (C2). The specification says 50 a second per connection. History requests then use the same budget as orders | 31 §4 row 020; REQ-A-031; X13 of `execution-ibkr.md` |

## 8. Findings for the adapter

Useful, and in no conflict with the specification, which already says it or allows it.

| # | Finding | Was |
|---|---|---|
| D1 | The venue gives no epoch and no sequence number. The adapter makes both, as 11 §3a has it | Y3 |
| D2 | The default window needs 250 lines and the default user has 100 (R1). 31 row 025 narrows the window by config; the shipped default of the setting then has to be lowered, or lines bought | Y4 |
| D3 | Option quotes are samples every 100 ms (R2), not every change. A missing sample cannot be seen in the stream | Y5 |
| D4 | Reported: bid and ask of an index come as −1 with size 0, and Greeks not available as −1 or −2 (W1). They are "not available", never a price or a value | Y7 |
| D5 | There is no history for expired options (R12), as 31 row 029 says. Research needs our own recording or another source | Y8 |
| D6 | SPY options trade until 16:15 (W3). The expected number of bars follows the trading hours of the class and day | new |
