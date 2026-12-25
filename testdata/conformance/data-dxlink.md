# DXLink market data (tastytrade): documentation notes and run sheets

Task M1b-12 of `docs/proposals/2026-12-23-m1b-task-list.md`. Rows T-CONF-021 … 030 of 31 §5, column
DXLink. Written on 2026-12-24 by Claude Opus 5.6.

**Nothing was run and no broker or data host was contacted.** Each row has a documentation note and a
run sheet, or the reason why no run can show it. No cell is proposed. The run is M1b-29.

## 1. Must be settled before the first run

| # | Point | Who or what settles it |
|---|---|---|
| 1 | **How many data sessions the owner's other programs hold** at the same time, if they use the same credentials. The published limit is 5 at once per set of credentials [D2]. The spike needs at most 2 (§3.3), so the others may hold at most 3 | Owner, in M1b-03 |
| 2 | **Whether a new quote token ends an earlier one.** Not found. The token is "unique to the customer" [D7], so a token another program uses could be affected. The first request is therefore made only in the hours the owner allows (B15) | API support in writing, or step 1 of run A in such an hour |
| 3 | **What a "set of credentials" is**: the customer, the grant or the token. Not found | API support in writing |
| 4 | **The read-only grant** (B5). The documentation settles it: the quote-token request needs the scope `read` [D6]. Step 1 of run A confirms it; if it fails, the run stops | M1b-07, run A |
| 5 | **The unit of `fromTime`** for candles. tastytrade says seconds [D9]; DXLink's own examples are in milliseconds [D10] | Run C, step 1 |
| 6 | **The storing question** (31 §6, tastytrade DXLink) is NOT_VERIFIED. So every value is dropped before the disk (B10) | Owner, M1b-33 |
| 7 | **What the capture filter must also remove:** the quote token in `AUTH`, and `userId` in `AUTH_STATE` [D9] | M1b-14, M1b-15 |
| 8 | **A run of about 26 hours** with this Mac awake and plugged in (run D) | Owner, for the day chosen |
| 9 | **The date of run C.** A holiday inside the last two weeks puts ten sessions beyond the documented depth (T-CONF-028). Run C is on the same day as run B | Owner, for the day chosen |
| 10 | **The figures marked "chosen"** in §4 and §5. They decide a cell and are in no source, so they are fixed before the run | Owner, on reading this sheet |

## 2. Sources

All read on **2026-12-24**. A key such as [D2] in this file means that address and that date.

| Key | Address |
|---|---|
| D1 | https://developer.tastytrade.com/docs/guides/stream-market-data |
| D2 | https://developer.tastytrade.com/docs/guides/rate-limits-and-backoff |
| D3 | https://developer.tastytrade.com/docs/concepts/streaming |
| D4 | https://developer.tastytrade.com/docs/concepts/market-data |
| D5 | https://developer.tastytrade.com/docs/authentication/oauth2 |
| D6 | https://developer.tastytrade.com/reference/accounts-and-customers/getApiQuoteTokens |
| D7 | https://developer.tastytrade.com/openapi/accounts-and-customers.yaml |
| D8 | https://developer.tastytrade.com/openapi/instruments.yaml |
| D9 | https://developer.tastytrade.com/asyncapi/tastytrade-streaming.asyncapi.yaml |
| D10 | https://raw.githubusercontent.com/dxFeed/dxLink/main/dxlink-specification/asyncapi.yml |
| D11 | https://docs.dxfeed.com/dxfeed/api/com/dxfeed/event/market/Quote.html |
| D12 | https://docs.dxfeed.com/dxfeed/api/com/dxfeed/event/option/Greeks.html |
| D13 | https://docs.dxfeed.com/dxfeed/api/com/dxfeed/event/candle/Candle.html |
| D14 | https://docs.dxfeed.com/dxfeed/api/com/dxfeed/event/candle/CandleSymbol.html |
| D15 | https://docs.dxfeed.com/dxfeed/api/com/dxfeed/event/candle/CandlePrice.html |
| D16 | https://docs.dxfeed.com/dxfeed/api/com/dxfeed/event/IndexedEvent.html |
| D17 | https://kb.dxfeed.com/en/data-services/aggregated-services/candle-types.html |
| D18 | https://kb.dxfeed.com/en/faq.html |
| D19 | https://kb.dxfeed.com/en/data-model/market-events/model-of-event-publishing.html |
| D20 | https://dxfeed.com/market-data/indices/cboe-global-indices-feed/ |
| D21 | https://dxfeed.com/new-implied-volatility-and-greeks-calculation-update/ |

**How they were read.** D7, D8, D9, D13, D17 and D18 were read as raw text. The other pages were read
through a tool that answers questions about a page.

**What they cover.** D10 to D21 are dxFeed's own pages. tastytrade sends the reader to dxFeed for
fields, candles and the protocol [D9]. Whether every dxFeed figure holds for the feed that tastytrade
passes on is not said by either. **Could not be read:** a dxFeed page on how to request candles
(https://kb.dxfeed.com/en/data-services/charting-aggregations-service/how-to-request-candles.html
answers "Page Not Found").

## 3. Common setup of all runs

### 3.1 Account, sign-in, requests

- **Account kind:** the owner's live tastytrade account, for data only (B5, B17). A program of its own,
  with no order request and no account-changing request in its code.
- **Sign-in:** the grant with the scope `read` only. The refresh also asks for `read` only. Changes need
  the scope `trade` [D5], so the venue itself refuses an order.
- **All requests the program knows:** `POST /oauth/token`; `GET /api-quote-tokens`;
  `GET /option-chains/{symbol}/nested` for SPX, SPY and QQQ; `GET /instruments/equities/{symbol}` for
  SPX, SPY, QQQ and VIX. Nothing else. The stream host is the one named in `dxlink-url`.
- **One failed sign-in ends the program.** Too many of them block the internet address for about 8
  hours [D2].
- **Start:** the owner, through the launcher, only in the hours the owner allows (B15). **Each of these
  runs may share data sessions with another program of the owner's.**
- **Orders, positions, clean-up:** none. "Flat" means that every connection is closed. A run that died
  leaves a connection that the server closes when no keepalive comes for 60 seconds [D3]. By hand: end
  the program, then wait two minutes before starting again.

### 3.2 The connection

`SETUP` with both timeouts 60; `AUTH` with the quote token; `CHANNEL_REQUEST` for `FEED` with contract
`AUTO`; `FEED_SETUP`; `FEED_SUBSCRIPTION`; `KEEPALIVE` every 30 seconds [D1, D3]. One channel for live
events, one for candles.

Fields asked for. The program notes which of them `FEED_CONFIG` grants.

| Event | Fields beyond type and symbol |
|---|---|
| Quote | `sequence`, `timeNanoPart`, `bidTime`, `bidPrice`, `bidSize`, `askTime`, `askPrice`, `askSize` |
| Greeks | `eventFlags`, `index`, `time`, `sequence`, `volatility`, `delta`, `gamma`, `theta`, `rho`, `vega` |
| Trade | `time`, `sequence`, `price` |
| Summary | `openInterest` |
| Candle | `eventFlags`, `index`, `time`, `sequence`, `count`, `open`, `high`, `low`, `close`, `volume` |

tastytrade's example does not ask for `bidTime` and `askTime` [D1]; DXLink's Quote has them [D10].
Subscriptions go out in messages of at most 200, as dxFeed advises messages under 64 KB [D18].

### 3.3 Sessions held together on one set of credentials

| Holder | Data sessions at once |
|---|---|
| Spike, runs A, B and C | 1; for up to 60 seconds after a forced disconnect the server may still count the old one, so 2 |
| Spike, run D | 2 while the old and the new token overlap |
| **Spike, at most** | **2.** The program refuses to open a third |
| Everything else of the owner's | At most 3 together. The owner's figure from M1b-03. It is not known here and is not written into the repository |
| tastytrade's own platforms, if the owner has them open | Whether they count: not found |
| Published limit | 5 [D2]. Beyond a limit it "fails", it does not slow down; the message is not described [D2] |

The run starts only if the owner's figure and 2 together are at most 5.

### 3.4 Contracts and counts

The scan window is `instrument.{instrument}.strike_window`: strikes on each side of the money, shipped
20, largest 60. Expiry: today's in run B; in run C, which starts after the close, the next one, because
row 028 asks for live contracts. Class `SPXW`, `SPY`, `QQQ`. The middle strike is the one nearest to the
underlying's level at the start, held in memory only. Symbols come from the nested chain, never built by
hand [D3].

| Kind of subscription | Window 20 | Window 60 | Published cap |
|---|---|---|---|
| Contracts (strikes × 2 rights × 3 instruments) | 246 | 726 | — |
| Quote | 246 | 726 | none of its own [D2] |
| Greeks | 246 | 726 | none of its own [D2] |
| Summary, for the open interest the recorder needs (11 §4b) | 246 | 726 | none of its own [D2] |
| Underlyings and VIX, Quote and Trade | 8 | 8 | — |
| **All live kinds** | **746** | **2,186** | **25,000 per session** [D2] |
| Candle, option contracts, three time frames | 738 | 2,178 | **100** [D2] |
| Candle, SPX, SPY, QQQ and VIX, eight time frames | 32 | 32 | inside the same 100 |

- Run B holds 82 quotes more, for the check of §6, Y1: the SPX window of 20 at the next expiry. That makes
  828 and 2,268 live subscriptions.
- Whether the cap of 100 candles holds per session or per set of credentials is not said in clear words.
- Changes of subscription: at most 10,000 a minute [D2].

### 3.5 What is recorded

Message types, field names, presence, times, counts, delays; error types. **No price, size, volatility,
delta or index value** reaches the disk or the note (B10). Where a check needs values, the program
compares in memory and writes the count of "yes" and "no".

## 4. The runs

| Run | What | Rows | Length |
|---|---|---|---|
| A | First step: sign-in, quote token, one quote | 030 (start), 021 | 10 minutes |
| B | Live stream over one regular session | 021 … 027 | One regular session |
| C | History | 024 (candles), 028, 029 | About two hours, from 16:30 America/New_York (chosen), after run B |
| D | Token life | 030, 027 | 26 hours, from 12:00 America/New_York (chosen), over two regular sessions in a row |

**Run A.** 1. Sign in with scope `read`; ask for the quote token once. Refused: stop, the owner decides.
2. Record `level`, and the span from `issued-at` to `expires-at`. 3. Connect; subscribe to the quotes of
SPY and of one SPY option; count for five minutes. 4. Close.

**Run B.** All on one session.

1. Fifteen minutes before the open: connect, subscribe to SPX, then SPY, then QQQ at window 20: Quote,
   Greeks, Summary. Add the underlyings and the VIX, and the 82 quotes of the next expiry. For each of
   those 82, note per two-minute interval whether the middle of bid and ask changed. The intervals of the
   breaks in steps 4 and 5 are left out.
2. One hour after the open: widen to window 60, in the same order. Stop adding at the first refusal.
3. For one contract at the money of each instrument: a second channel with aggregation period 0, for
   30 minutes at the open, at midday and before the close. The other channel stays at 0.1 seconds, as in
   the documented example [D1].
4. At midday: cut the connection without a close. Wait 60 seconds. Connect and subscribe again.
5. Stop the keepalive once for 90 seconds; record when and how the server ends the connection.
6. After the close of the regular session: leave the stream open for 15 minutes, then close.

**Run C.** One session, candle channel only. It starts after the close, because ten **completed** sessions
asked for during a session reach back more than 14 days (T-CONF-028).

1. **Unit of `fromTime`.** One SPY option, two-minute candles, start two sessions ago, sent in
   milliseconds. The time of the oldest candle shows how it was read. If it does not match, once more in
   seconds.
2. **The cap.** Add candle subscriptions one by one up to the first refusal, or to 2,178. Record at
   which number and how it shows; what counts as silence stands in T-CONF-024. Remove all. No search
   beyond the first refusal (B8).
3. **Depth.** `price=mark`; two, five and fifteen minutes; over 5 sessions, then over 10 regular sessions
   (CR-30). Two contracts at the money of each instrument: one of the next expiry, and one of the next
   expiry whose `expiration-type` is `Regular` [D8]. If only the first lacks old candles, it may have been
   listed later.
4. **Time to fill.** One instrument, window 60: 242 contracts, 726 candle requests over three frames.
   In groups of the number found in step 2, less one. Then once with 4 at a time, the shipped
   `md.history.max_parallel`. Each request is removed when its snapshot has ended.
5. **The check for §6, Y1.** Today's two-minute mark candles of the 82 contracts that run B counted.
6. **Expired options.** A contract that expired on the session before, one of five sessions before and
   one of about 30 days before. For the first two: two-minute candles by mark and by last trade. For the
   third: by **last trade only**, two-minute and daily, since the mark history ends near 14 days [D17].

**Run D.** Its start hour puts the renewal at 11:00 and the end of the token at 12:00 of the next session,
when quotes stream. If the reply shows another `expires-at`, the start moves so that it falls between
11:00 and 14:00.

1. Connect with a new token (T1) and one quote subscription each for SPX, SPY, QQQ and the VIX. For the
   closed session also: `Trade` for SPX and the VIX, and the quote of one option of each class at the
   money, next expiry.
2. One hour before `expires-at`: ask for a token again; note whether it is the same one and what its
   `expires-at` is.
3. Open a second connection with it, subscribe to the same symbols, and only then rely on it.
4. Leave the first connection open until two hours after its token's `expires-at`: does it go on, end, or
   go silent?
5. Close both.

**For the rows of D-54,** without extra time. They decide no cell.

- **The closed session (CR-184, CR-185).** Run B shows 15 minutes on each side of the session, run D the
  evening, the night and the morning before the open. Recorded for each symbol and event type: what comes
  while the market is closed, the longest silence, whether `KEEPALIVE` goes on meanwhile, and the time of
  the first value after the open. Not shown: a weekend.
- **The clock (CR-188).** `SETUP` and `KEEPALIVE` name no time [D10], and the time of an event is not a
  source. So runs A, B and D record the `Date` header of the reply to the token request and of the reply
  that opens the stream: whether it is there, and how far it is from this Mac's clock, less half the
  answer time.

## 5. The rows

### T-CONF-021 — Real-time option quotes with sizes

**Documentation.** The stream is open to a customer who is fully onboarded; a mere registration gets
`quote_streamer.customer_not_found_error` [D3]. The reply names a `level`, for example `api` [D7]. Quote
carries bid, ask and both sizes [D10]. A number that is missing may arrive as the text `NaN` [D9]. A quiet
contract sends nothing [D1]. The contract `TICKER`, which `AUTO` picks for quotes [D10], gives the latest
value and skips those in between [D19].

**Runs A and B, steps 1 to 3.**

| 26 §2b asks | Observed |
|---|---|
| Bid, ask and both sizes for every contract of the window | Per contract: a first quote (yes or no, after how long); each of the four fields present, `NaN` or absent |
| A missing entitlement is reported, never shown as zero | `level`; any `ERROR`; contracts without a quote in 15 minutes, by count. Zero, `NaN` and absent are counted apart |

**Interval between two updates of one contract (CR-32):** the distribution over three periods of 30
minutes, at 0.1 seconds and at 0, with the period that `FEED_CONFIG` grants. "Real time" is checked by the
delay from `bidTime` or `askTime` to receipt.

**LIMITED:** some contracts of the window never quote, or sizes are missing. **UNSUPPORTED:** `level` gives
delayed data.

### T-CONF-022 — Separate bid and ask timestamps

**Documentation.** `bidTime` and `askTime` are the time of the last change of each side, in milliseconds,
but by default they are sent in whole seconds [D11]. So the last three digits may always be zero.
A side that does not change keeps its old time. Sizes have no time of their own [D10].

**Run B, step 1.** Observed: both fields granted and filled; that they differ from each other; the share of
times that are whole seconds; that a change of one side leaves the time of the other; whether a change
of size alone moves the time; source time later than receipt.

**LIMITED:** whole seconds only, or a side without a time. The policy says which time the engine uses:
source time, else receipt with `NO_SOURCE_TS` (11 §3a). **UNSUPPORTED:** no source time at all. See §6, Y2.

### T-CONF-023 — Greeks and implied volatility

**Documentation.** Greeks carry `volatility`, `delta` and their own `time` in milliseconds [D12]. How often
they are computed: not found. dxFeed holds the time to expiry still when 30 minutes are left [D21].
Historical Greeks are not offered over the API [D18].

**Run B, steps 1 and 2.** Observed, per contract: a first event and the delay; `delta` and `volatility`
present, `NaN` or absent; the event's own time and its age; the interval between two events, also in the
last 30 minutes before expiry.

**LIMITED:** more than 5 % of the contracts of the shipped window (chosen) get no event within 15 minutes
(chosen), or show more than 60 seconds between two events in the regular session (chosen: the time after
which 11 §3 calls a silent subscription DOWN). The measured interval goes to CR-56. **UNSUPPORTED:** no
delta or no time.

### T-CONF-024 — Concurrent subscriptions

**Documentation.** The figures of §3.3 and §3.4: 5 sessions, 25,000 subscriptions a session, 100 candles,
10,000 changes a minute [D2]. What the server answers beyond a cap: not found. DXLink knows the error
types `UNSUPPORTED_PROTOCOL`, `TIMEOUT`, `UNAUTHORIZED`, `INVALID_MESSAGE`, `BAD_ACTION` and `UNKNOWN`
[D10].

**Run B, steps 1 and 2; run C, step 2.** Observed, **per kind**: the number asked for, the number that
delivered, and the first refusal with its form: an error, a closed channel, a closed connection, or
silence. Live kinds stop at 2,268; candles at the first refusal or 2,178. **25,000 is not tested:** no run
looks beyond the largest window. The limit of 5 sessions is not tested, because another program of the owner's could lose its session.

**Silence** means neither an event nor an error for 60 seconds after the request (chosen). A contract may
simply have nothing to send. So before silence counts as a refusal, one subscription that delivered is
removed and the silent one is asked for again. If it delivers now, the number is the cap. If it is still
silent, the contract is noted as empty and the count goes on.

**The certified capacity** is then "at least 2,268 live subscriptions" and the candle number found.
**LIMITED:** a cap for candles far under the window. **UNSUPPORTED:** not expected.

### T-CONF-025 — Enough lines for the scan window of all three instruments

**Documentation.** By §3.4 the live kinds need 746 at the shipped window and 2,186 at the largest, against
25,000. Candles for the whole window do not fit into 100.

**Run B, steps 1 and 2; run C, step 4.** Observed: the count of the window against the capacity of T-CONF-024, for
each kind; every contract of the window alive at the same time.

**LIMITED:** candles are asked for in turns. The setting for it exists: `md.history.max_parallel`, shipped
4, at most 16 (18). The policy then names that setting. A smaller window by config is the policy if live kinds fall
short. **UNSUPPORTED:** not expected.

### T-CONF-026 — Index values for SPX and VIX

**Documentation.** An index value arrives as `Trade`; a computed bid and ask, where there is one, as `Quote`,
with sizes always `NaN` [D19]. dxFeed says most Cboe index values update every 15 seconds [D20]; a figure
for SPX or the VIX was not found. The stream symbol comes from the instrument request [D8]; what it is for an
index was not found.

**Run B, steps 1 and 6.** Observed: `streamer-symbol` and `is-index` for both; which event types arrive; `time`
present; the interval between two values and its longest gap; the delay to receipt.

**LIMITED:** the SPX value is more than 5 seconds old in more than 5 % of the regular session (5 seconds is
`market.boot_fresh_underlying_s`, the share is chosen), or it comes as `Trade` only. **UNSUPPORTED:** one of
the two does not stream. A slow value does not make the feed STALE, since a keepalive counts as data (11
§3, T-FSM-087). See §6, Y11.

### T-CONF-027 — Feed epoch and sequence on reconnect

**Documentation.** The protocol has no epoch and no sequence for the feed. `sequence` belongs to one event and
need not be unique or in order [D11, D12]. What the server keeps after a lost connection: not found;
each connection starts with `SETUP` [D9]. A new subscription to a `TICKER` contract brings the latest known
value [D19], which can be older than the break. `eventFlags` mark the start and the end of a snapshot for
candles [D16].

**Run B, steps 4 and 5; run D, step 3.** Observed: new `SETUP`, `AUTH_STATE` and `CHANNEL_OPENED`; that
nothing arrives before subscribing again; the events of the new connection whose source time is older than
the break, by count; time to the first quote; how a dead connection shows and after how long (CR-50).

**What the run can show:** the epoch is the connection, counted by the client; an old value is told apart
by its source time. **LIMITED:** the first value after a reconnect can be older than the break and carries
no mark that says so (policy: it counts by its source time). **UNSUPPORTED:** old and new values cannot be
told apart.

### T-CONF-028 — History for live contracts

**Documentation.**

| Point | What it says |
|---|---|
| Request | A `Candle` subscription; period and price in the symbol, for example `{=5m}` and `price=mark`; `fromTime` required [D9, D14] |
| Mark | "average between quote bid and ask prices" [D15]; built from quote prices [D18] |
| `count` | Number of the trade **or quote** events in the candle [D13] |
| Depth, 1 to 4 minutes | 43 days, at most 8,000 candles a request; from 5 minutes on, 90 days [D17] |
| Depth for bid, ask and mark | "approximately 14 calendar days" [D17]. This one binds here |
| No trade in an interval | No candle, "this applies to all price types", mark named among them [D18]. This does not fit the two lines on the mark above; the run decides |
| Order | Newest first [D18] |
| Regular session only | `tho=true`; alignment to the session with `a=s` [D14] |
| End of the history | `SNAPSHOT_END`, or `SNAPSHOT_SNIP` when a limit cut it [D16] |

Five sessions of two-minute candles are about 975, ten about 1,950; both are under 8,000. Asked for after
the close, the oldest of ten sessions opened at most 13 days and seven hours earlier, inside the depth. Asked
for during a session, ten completed ones reach back more than 14 days. **With one holiday among them they
do so after the close too, beyond the documented depth.**

**Run C, steps 1, 3, 4 and 5.** For 2, 5 and 15 minutes, each asked for in its own frame (REQ-MD-005).

| 26 §2b asks | Observed |
|---|---|
| Candles of each frame's own basis | The symbol the server echoes; that the times lie on the grid of the session |
| Over 10 regular-hours sessions | Oldest candle's time; candles found against intervals of the regular session, per session; the same for 5, for information |
| The pacing measured | Time from request to the end of the snapshot; time to fill one instrument's window at 60; refusals |
| Beyond the row | Step 5, for the 82 contracts of run B: two-minute intervals without a candle in which the middle price had changed, by count, and the share of contracts that have one. None: Y1 falls away. Any: Y1 is real |

Whether a mark candle lies within one tick of our own middle price (11 §4) needs recorded sessions. It is
not shown here; the first milestone that records this feed shows it.

**LIMITED:** less than 10 sessions, or holes where quotes changed; the policy is written as proposed (31 §2).
**UNSUPPORTED:** no mark candles for options.

### T-CONF-029 — History for expired options

**Documentation.** Not found. tastytrade says nothing. dxFeed says options history exists for "every option
under a specified underlying" as a product [D18], and nothing about an expired contract on this stream.

**Run C, step 6.** Observed, for each age and price type: a snapshot with candles, an empty one, an error,
or silence for five minutes (chosen). Information for research planning only; it never decides the
provider (B18). **UNSUPPORTED** holds no exit (27 §2).

### T-CONF-030 — Session token life

**Documentation.** The token is valid for 24 hours; the reply has `issued-at` and `expires-at` [D7]. Not found:
what happens to an open connection at that moment; whether a new `AUTH` is taken on an open connection;
whether a second request gives the same token; whether a new token ends the old one. The access token that asks for it
lasts 15 minutes, and the refresh token does not expire [D5].

**Run D.** Observed: the life by the reply and by the clock; the end of the connection with the old token, its
form and time; the overlap of both connections; the longest gap in the stream across the change, against
the gaps before it; one renewal at a time through the one token store.

**A gap** is a stretch of more than 5 seconds (chosen) in the regular session in which neither connection
delivers a quote of SPY or of QQQ. It is looked for from one minute before the second connection opens
until the first is closed. If such stretches also occur in the hour before the change, the measure is
that hour: a gap is then a stretch longer than its longest.

**LIMITED:** renewal works only with a second connection, which costs a second session. **UNSUPPORTED:** a
gap occurs although both connections were open as in run D. **Not run** if the Mac may not stay awake: the
row keeps that reason, and M5 tests it.

## 6. Contradictions between the documentation and the frozen specification

For the owner. Nothing is resolved here. Y1 is open until run C; Y9 is a gap in the specification.

| # | The documentation says | The specification says | Place |
|---|---|---|---|
| Y1 | **Unclear.** One page says that mark candles are built from quotes, and also that an interval without trades has no candle, which "applies to all price types" [D18] | "DXLink emits candles only on change" of the mark; a stretch without bars **while the quote changes** is a gap and is refilled. Only if the second statement holds could a strike that quotes and does not trade never be COMPLETE | 11 §4 (Gaps), 11 §4a (COMPLETE, point 3), REQ-MD-022 |
| Y2 | Quote times come in whole seconds by default, and mark the last change [D11] | Each side's age is judged against 2,000 ms, with values down to 250 ms allowed. A clock of whole seconds cannot carry that | 11 §3a, 18 `md.exec_quote_max_age_ms` |
| Y5 | Sizes have no time of their own [D10] | Separate source times for bid, ask, **sizes** and Greeks | REQ-MD-014 |
| Y6 | Caps differ by kind: 25,000 against 100 [D2] | One "measured number of concurrent subscriptions" that the engine reads | 26 §2b T-CONF-024, REQ-STU-014 |
| Y7 | Mark candles reach back about 14 calendar days [D17] | Up to 10 sessions may be set, and 26 §2b asks for ten (ADR-0040). A holiday puts that out of reach | 18 `market.option_bar_sessions`, REQ-MD-007 |
| Y8 | The stream needs a fully onboarded customer [D3]; "funded" is said of the request-based data [D4] | "DXLink needs a funded tastytrade account" | 31 §5 T-CONF-021 |
| Y9 | The time to expiry stands still for the last 30 minutes [D21] | Strike selection reads the provider's delta, without a note on that half hour | 11 §4b, 12 (delta range) |
| Y10 | Quotes skip values in between [D19] | Live bars are built "from ticks"; the high and low of a bar may miss a value | 11 §4 |
| Y11 | Most Cboe index values update every 15 seconds [D20]; the figure for SPX was not found | After a start, entries wait for an underlying fresher than 5 seconds; and when the underlying lags the chain by more than 2 seconds, the screen shows the implied value marked ⚠. At 15 seconds SPX would miss both for most of the time | REQ-MD-011, 11 §3 (REQ-MD-013), 18 `market.boot_fresh_underlying_s` |

One contract has two native symbols at tastytrade, one for orders and one for this stream. That is X3 of
`execution-tastytrade.md`; the refresh token is X4 there.

**Settled by the documentation:** the open question of B5 and of M1b-07. A read-only grant is enough
for the quote token [D6]. Run A confirms it.

**The venue's pages against dxFeed's:** `fromTime` in seconds [D9] or in milliseconds [D10].
