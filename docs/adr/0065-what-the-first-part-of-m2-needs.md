# ADR-0065 — What the first part of M2 needs: linking IBKR for prices, the second code, and the data rules
**Status:** Proposed, not frozen. Draft of 2026-12-31. It holds the three records A1, D and F1 on which the first part of
the M2 task list rests (`docs/proposals/2026-12-31-m2-task-list.md` §7.2; ADR-0062 decision 3). It counts only when a model
that did not write it has approved it and the owner has renewed the freeze with it. Until then the frozen specification
stands, and no code or test relies on it (ADR-0037 §B, D-64).
**What changes for you:** you link the IBKR paper account on one card, for prices only, and the card says how far each try
got and why it stopped. A live account cannot be linked in M2. Before the first link you can switch on a second code at
the sign-in: you type its secret into an authenticator app on your phone. In M2 IBKR gives every price and every past bar.
Nothing is recorded until IBKR's terms are recorded as allowing it, and until the first day on IBKR has been measured the
recorder leaves nothing out. You answered four of the five questions, and where the runs of M1b happen, on 2026-12-31;
the freeze word stays yours (§Questions for the owner).
**Writes the text of:** CR-48, CR-49, CR-50, CR-51, CR-53, CR-102 (the way past a broker that cannot be reached, for a paper
account), CR-116 (but for a live account), CR-140 (its point 1), CR-160, CR-162, CR-163, CR-165, CR-169 (but for a live
account), CR-170 (but for a live account), CR-171 (its point 2), and point 3 of ADR-0045 (the two crates of TOTP).
**Changes what an order means:** no; the first part builds no order path. **Changes who decides:** no. **Changes
durability:** no. **Changes the wording of one requirement:** REQ-UI-041. None is added or retired.
**Adds:** reason codes, by name and meaning (05 §5: the task that builds each refusal writes its entry); three settings
with open figures; one field of an event (`by_owner` in `VenueStateChanged`); two crates (`hmac`, `sha1`); one licence
exception (`time-tz`). **Changes three defaults:** `routing.data_venue` and `routing.execution_venue` become unset,
`recorder.sample_ms` becomes 0.
**Amends:** ADR-0021 (point 1, the routes on a new install), ADR-0045 (point 3, its crates are named), ADR-0049 (point 2,
until the measurement nothing is left out). **Keeps unchanged:** REQ-MD-023 and REQ-MD-024, ADR-0058 (one alert for a
broker that is not READY), every order, protection and ledger rule, and the gates of ADR-0062.
## Context
ADR-0062 lets the first part of M2 start before M1b is done: the IBKR prices, the history keeper, the recorder, the link
for prices and the second code. The task list ties each of its tasks to a record that must be written and frozen first:
A1 (linking IBKR for prices), D (the second code) and F1 (data). The rows they hold were accepted by D-50 and D-54 with
their text not written. Several rest on runs of M1b that have no result on 2026-12-31: RUN-16A ran only to step 5, and
RUN-16B and RUN-21A to RUN-21H have not run. Each point below is written so that it holds without those results, and it
names the run that sets what it leaves open (§Runs that set what this record leaves open). No figure is guessed.
## A1. Linking IBKR for prices
1. **The first part links for prices only.** In part 1 `adapters/ibkr` implements no execution venue (M2-01). The link
   asks for no order, execution or position, and sends no order request; the stand-in gateway fails the test when it
   receives one (M2-10). The venue connection of 08 runs CONNECTING, AUTHENTICATED, then the account check of point 3,
   then READY for prices. SYNCING and PROTECTION_SWEEP (T-FSM-079 to T-FSM-081) begin with part 2, when the venue can hold
   orders. For the gate of T-FSM-095 a venue linked for prices only is past SYNCING once it is READY. In part 1 the
   journal can hold no order, position or late-fill watch at IBKR.
2. **The port (CR-49).** The engine connects to `venue.ibkr.host` on the port that 18 holds for the account type the
   owner chose, `venue.ibkr.port_paper` in M2. "Finding it" in REQ-UI-041 means exactly that: no other port is scanned
   or tried. The owner types a port only when he changed it in IB Gateway. The account type is never inferred from the
   port. The help text of the card names IB Gateway, not TWS.
3. **The account check at every connect (CR-48, CR-169).** Before any other request the adapter reads the accounts that
   the gateway names in its greeting.
   - **The first link.** The greeting names exactly one account, and the engine links it as a paper account, the only
     type M2 offers (`linked_venues`, 10 §3a). One IBKR account is linked at a time (CR-169, option (a)). A greeting
     with two or more accounts is refused with `VENUE_ACCOUNT_MISMATCH`, and nothing is linked.
   - **Every later connect.** The greeting names the linked account and no other. Anything else ends the attempt with
     `VENUE_ACCOUNT_MISMATCH`: nothing more is asked, the connection is closed, the venue does not become READY, and
     the CRITICAL alert `venue.disconnected` names the cause.
   - **What the gateway reports about paper or live.** Where the gateway reports the account type itself, the adapter
     compares that report with the linked type too, and a difference is the same refusal. RUN-16A step 1 (T-CONF-015)
     shows whether such a report exists and where. Without one the check is the account alone. The type is never
     inferred from the port or from the letters of the account (05 §1: nothing is derived by matching text).
   - The same check runs after every reconnect and after every change of host, port or client number (point 9).
4. **A live account is refused in M2.** (a) `venues.link` with the type live is refused with
   `LIVE_ACCOUNT_NOT_AVAILABLE`; the card offers no Real money choice in M2 and says that live comes in a later
   milestone (27 §3). (b) A settings draft that sets `venue.ibkr.environment` to live fails with
   `CONFIG_VALIDATION_FAILED`, naming the field. (c) A gateway that names another account, or reports live, is refused
   by point 3. (d) The architecture test of M2-01 fails when the type live is planted. No live port is opened in M2.
5. **The four stages (CR-162).** Each attempt reports the stage it reached. A failure carries its code, a plain sentence,
   the next step, and the gateway's own code and words when it sent any.

   | Stage | It passes when | A failure and its code |
   |---|---|---|
   | Reach | The socket on host and port opens, and the gateway's greeting gives its server version | Nothing listens there, the system refuses, or the greeting breaks off: `VENUE_UNREACHABLE` |
   | Authenticate | The greeting names the accounts and the next order number. IB Gateway has no sign-in of its API: the owner signs in in the gateway itself (D-60) | The gateway says that the client number is in use: `VENUE_CLIENT_ID_IN_USE`. It asks for its paper notice to be accepted: `VENUE_PAPER_NOTICE_OPEN`. It ends the attempt for another reason: `VENUE_CONNECT_REFUSED`, with its words |
   | Entitlements | For each item the gateway gives live data: the SPX value, the VIX value, SPXW options, SPY and its options, QQQ and its options | No right to the item: `MARKET_DATA_NOT_ENTITLED`. Delayed data: `MARKET_DATA_DELAYED`. Both name the item. Neither ends the link: the instrument is not ready, and the Dashboard names the item |
   | Accounts found | Point 3 holds | `VENUE_ACCOUNT_MISMATCH`, `LIVE_ACCOUNT_NOT_AVAILABLE` |

   Which messages of the gateway tell each case is set by RUN-16A (reach, authenticate, accounts found) and RUN-21A
   (entitlements). Until a case has its result in 31, it is mapped only where IBKR's official documentation names its
   code; any other answer ends the attempt at that stage with `VENUE_CONNECT_REFUSED` and the gateway's own words. No
   failure is provoked on a live host.
6. **Delayed data never counts as live (CR-162).** A feed that the gateway marks delayed or frozen is never LIVE (08
   §Feed quality). Entries on that instrument are refused with `MARKET_DATA_DELAYED`, and a delayed bid is never a fresh
   bid for the hard stop (13 §4). Exits are never blocked by it (REQ-SAF-004). The adapter never asks for delayed data in
   place of live data. Doctor's row on delayed data is FAIL for the price broker (25 §9).
7. **After a failed attempt (CR-163).** T-FSM-076 has two events: the owner's Connect and the start of 04 §6. Tries that
   repeat belong to DOWN (T-FSM-083, waits of 1 s, 2 s, 4 s and so on up to 30 s). At IB Gateway no answer counts as a
   refused sign-in until T-CONF-015 has a result for it (RUN-16A): every failure of the stages reach and authenticate goes
   to DOWN and is tried again, `VENUE_CLIENT_ID_IN_USE` included. Two answers are not tried again, because only the owner
   can change them: `VENUE_ACCOUNT_MISMATCH` and `LIVE_ACCOUNT_NOT_AVAILABLE`. The venue then stays DISCONNECTED with the
   cause kept in `linked_venues`; a start does not repeat the attempt but raises the alert again, and the owner's Connect
   tries again. A failure inside the Connect dialog raises no alert. The alert is `venue.disconnected` (ADR-0058).
8. **The keep-alive (CR-50).** 18 gains three settings, each "open (§Open figures)", HOT:
   `venue.ibkr.heartbeat_interval_ms`, `venue.ibkr.heartbeat_late_ms` and `venue.ibkr.heartbeat_down_ms`. Every interval
   the adapter asks the gateway for its current time, a request that needs no subscription and changes nothing. No answer
   within the late figure: DEGRADED, entries blocked (T-FSM-082). No answer within the down figure: the link counts as
   lost, the socket is closed, a new client object is made, and DOWN begins (T-FSM-083). An answer after DEGRADED gives
   READY again (T-FSM-084). The figures come from RUN-16A step 7, and the decision record of M1b's results (M1b-37)
   writes them into 18. Until they stand there, M2-04 does not build this part (18 §Open figures).
9. **Broker fields without a restart (CR-116).** `venue.{venue}.enabled`, `venue.ibkr.host`, `venue.ibkr.port_paper`,
   `venue.ibkr.port_live` and `venue.ibkr.client_id_base` leave the class RESTART.
   - A change of host or port applies at once while the venue is not connected, whatever the journal holds. On a
     connected venue it waits until the venue is flat (18 §Activation).
   - A change of the client number waits until the venue is flat. While the venue is not connected it applies at once
     when the journal holds no working order, no order UNKNOWN and no late-fill watch there; otherwise it is refused
     with `VENUE_IN_USE`, and the sentence tells the owner to free the old number.
   - A newly enabled venue connects at once. After any of these changes the account check of point 3 comes first.
   - The other RESTART rows of 18 keep their class. In M2 no live account can join (point 4), so the start-safe rule of
     CR-116 for a live account waits (§B).
   - What IB Gateway does on such a reconnect is shown by RUN-16A step 8 and RUN-21E. Until then a reconnect is a new
     connection with a new epoch (M2-08).
10. **Disconnect and Remove (CR-170), for a paper account.** Disconnect closes the session, keeps the link, and lasts
    until the owner presses Connect, also across a restart: `VenueStateChanged` to DISCONNECTED gets the field
    `by_owner`, `linked_venues` keeps it, and a start does not connect that venue. Remove this broker ends the link with
    `VenueUnlinked` and keeps every record; IBKR has no keychain item to delete, because no IBKR sign-in is stored (21 §2).
    Both are refused with `VENUE_IN_USE`, naming what holds the broker, unless the account is flat and no route names
    the broker. The owner can set a route back to unset (`routing.data_venue` is NEXT_FLAT, 18). A disconnected broker is
    left out of the gate of T-FSM-095 (30 §5) and, while the journal holds nothing there, out of the scope of flat.
    `venue.{venue}.enabled` is true from the link to the removal; Disconnect does not change it.
11. **The way past a broker that cannot be reached (CR-102, CR-170), for a paper account.** When the broker is DOWN or
    DISCONNECTED, refuses the attempt, or no longer names the account, the owner may confirm past it for the disconnect,
    the removal and the unsetting of its routes. The confirmation names the venue, when it was last READY (a time with
    its zone) and what the journal holds there. When the journal holds a position, an order not proven dead or a
    late-fill watch there, this is allowed for a paper account only: the records stay open and are reconciled when the
    broker returns, and the confirmation itself releases nothing. In part 1 the journal holds nothing at IBKR, so the
    confirmation names nothing.
12. **What the card names before the first try (CR-140 point 1, CR-160).** The IBKR card lists what IB Gateway needs
    before the attempt, in the owner's words from the evidence notes of M1b-05 and RUN-16A: the gateway installed and
    signed in to the paper account by the owner, its API open to this computer only, the port, the paper notice
    accepted, the data subscriptions, and the time of the daily restart. A step that no evidence note holds yet is not on
    the card. No IBKR user name or password is asked for or stored: 21 §2 drops "with credentials".
13. **The gateway's read-only setting (CR-160).** In part 1 the setting changes nothing, because a link for prices reads
    no order. When RUN-16B shows a sign by which a client learns that the setting is on, the card shows it, with how to
    switch it off. From part 2 on: while the gateway is known to be read-only, the venue is not READY for orders and the
    card says how to end it. If RUN-16B shows no such sign, an empty IBKR order list proves nothing: a journaled order
    stays UNKNOWN (REQ-A-026), and where protection is unknown nothing is placed (REQ-PRT-005). Actions that reduce risk
    stay allowed (REQ-SAF-004).
14. **The internet is down (CR-171 point 2).** No new safety state and no probe of the internet. When every linked venue
    is DOWN and every feed is STALE or DOWN, the engine gives one sentence for the top bar: no broker and no data can be
    reached, stops cannot act, and only a target already resting at the broker still works. What the gateway shows when
    its own link is down while ours stands comes from RUN-16A step 7a. Until then that case is seen only as a feed that
    goes STALE (08 §Feed quality) and through the keep-alive of point 8.
15. **When a certification lapses (CR-51).** A cell of 31 counts for the adapter code it ran under and for the broker
    interface it ran against. For IBKR these are the content hash of the files of `crates/adapters/src/ibkr`, the version
    of `ibapi` in `Cargo.lock`, and the server version that the gateway gives in its greeting. The build carries the first
    two, and the evidence of each cell names all three (the runner of M2-20 writes them). When the running build or the
    gateway differs from a cell's evidence, that cell has lapsed: a new entry that depends on it is refused with
    `CAPABILITY_LAPSED`, naming the cell, and the card and the Dashboard name it. A lapsed cell never blocks an action
    that reduces risk or protects an open position (REQ-SAF-004), and it never ends the link for prices. It counts again
    when it has been run under the new code or version and written into 31 (31 §2).
16. **The routes on a new install (CR-53, CR-165).** `routing.data_venue` and `routing.execution_venue` have no shipped
    default: on a new install both are unset. This changes point 1 of ADR-0021. An install that holds a route keeps it.
    When a broker becomes READY, the engine offers it for each unset route, for prices only when REQ-MD-004 allows it,
    and sets nothing without the owner's click. In part 1 only the price route can be offered. While the order route is
    unset, an entry that needs a broker is refused with `NO_ORDER_ROUTE` and is never sent elsewhere (REQ-A-019). Connect
    and the first run end with the engine's list of what is missing. In part 1 it names the price broker; the order
    broker, the account, the environment and the paper switches join it with part 2 (CR-47, CR-86, CR-166).
17. **The licences in the tree of `ibapi`.** As the spike locks it (`ibapi` 6.2.0; licences read from crates.io on
    2026-12-31), every crate that `ibapi` brings and the workspace does not hold yet is MIT, Apache-2.0 or both, except
    `time-tz` 2.0.0, which is BSD-3-Clause. No ISC licence is in that tree. M2-01 allows BSD-3-Clause for `time-tz` alone,
    as `deny.toml` allows it for `subtle`, with a line that says why. Any other licence that `cargo deny` reports when
    `ibapi` enters stops the task until a record names it. No type of `ibapi`, `time` or `time-tz` leaves `adapters/ibkr`:
    the adapter turns each gateway time into the engine's nanoseconds with the zone the gateway names (05 §3a), and each
    gateway number by point 4 of F1. This point holds only if the owner keeps `ibapi` after RUN-21 (D-06, M1b-36); with a
    small client of our own (31 §7) the exception is not needed.
## D. The second code
1. **Two crates (ADR-0045 point 3).** The second code is TOTP of RFC 6238 with HMAC-SHA-1, a step of 30 seconds and six
   digits, the values that authenticator apps assume. It uses `hmac` and `sha1` of RustCrypto, both MIT OR Apache-2.0 and
   both in `Cargo.lock` already through other crates. 02 gains one row for them, and the architecture test allows them
   only in the module of `runtime` that checks the code. The base32 text of the secret (RFC 4648) is written in that
   module, not taken from a crate.
2. **The secret and how it is shown.** The secret is 20 bytes (160 bits, RFC 4226 §4) from the operating system's random
   source (`getrandom`, 02). The first call of `owner.set_totp` answers it as `{"secret"}` (19 §4): 32 characters of
   base32 without padding, which the page shows in eight groups of four, with the name to give it in the app,
   "Intellect V2", and the kind "time based". There is no QR code, because it would need a third crate. The owner types
   the secret into his authenticator app.
   - The engine holds it in memory only, until a second call with a valid code switches TOTP on and writes it into the
     owner's item (21 §5), until another first call replaces it, or until the session ends. Then it is gone.
   - After switching on, it is never shown again. A new phone means switching off and on, which makes a new secret.
   - It stands in no file, log, journal record, alert or support bundle, and the page never copies it to the clipboard.
3. **The clock tolerance.** A code is accepted when it belongs to the step of the engine's clock (UTC, from the injected
   clock, 04 §4), or to the step just before or just after it. RFC 6238 §5.2 recommends at most one step back for delay;
   one step forward covers a phone whose clock is a little ahead. No setting changes this.
   - **A code counts once.** The engine keeps in memory the step of the last code it accepted, and refuses a code of that
     step or of an earlier one, also when it is right. After a restart of the app that memory is empty, so a code used
     just before could count once more within its 90 seconds; the password is needed beside it.
   - A wrong code counts with the wrong entries of 21 §5 and gets `SIGN_IN_REFUSED`, which never says which part was
     wrong. So the page cannot say that the clock of the computer is off; the recovery code is the way back (REQ-SEC-001).
4. **When it is built.** M2-17 and M2-23 build it, and M2-17 is merged before the link of M2-18, so that the second code
   can be switched on before the first broker is linked (25 §2). The owner chooses whether to use it.
## F1. Data
1. **IBKR gives the prices of M2 and owns the history (CR-53).** In M2 the only price broker is IBKR: 27 §3 keeps
   tastytrade out of M2, so 27 needs no earlier milestone for tastytrade's data part. When `routing.data_venue` is IBKR,
   IBKR's feed gives the quotes, the Greeks, the index values and every past bar, and the history keeper (11 §4a) asks
   IBKR for every fill. With no DXLink stream linked, IBKR is not a fallback: the screens name IBKR as the source and
   show no fallback mark. REQ-MD-023 keeps its words for the day a DXLink stream is linked (M5). Each series is IBKR's own
   (`provider` in its key, 11 §4) and is never joined to the bars of another provider. M1b-37 writes the owner's choice
   after RUN-21 (§Questions for the owner, 3); it is not shipped as a default (A1 point 16).
2. **What the recorder may leave out.** Until PAPER-1 has been read, the recorder leaves nothing out:
   `recorder.sample_ms` gets the bounds "0 or more" and the shipped value 0, and 0 means that every message is written.
   M2-25 sets the shipped value from the day of PAPER-1, and only to an interval with which the replay of that day's file
   builds every option bar that the live engine built, bar for bar, and decides what Dry Run decided (ADR-0049,
   REQ-RSH-002, T-TEST-014). If no interval passes, the value stays 0. The size of a day's file is measured on the same
   day and written beside the value. A value that the owner set stays his. The rest of ADR-0049 point 2 stands.
3. **Earlier years of the calendars (REQ-MD-025).** The two calendars of `content/calendars` reach back so far that every
   session that the retention of the underlying and VIX bars needs (11 §4) has its row, counted back from 2027-01-04,
   the first trading day on which M2 can reach IBKR.
   - M2-07 computes that first date from the catalogue and from the table of figures of 11 §4, as the retention itself
     is computed. This record gives no figure.
   - Each added year takes its holidays and early closes from the exchange's own published list, each entry with its
     page, the day it was read and its status, as the files hold them today. A change is a new version of the file.
   - A year for which no list is found is not added. Nothing is filled in from bars: a calendar is never derived from
     what a provider sends. A daily bar that IBKR sends for a date that the calendar holds as no session is not stored,
     and is counted; a session without a bar is a gap, and is named.
   - Where the retention of a frame would reach before the calendar's first day, the frame holds fewer bars, and a
     condition that needs more is SKIP, as for any short history (12 §9.2, ADR-0053).
4. **A value with more than six decimals (05 §2).** There is one rule, in one place (`adapters/ibkr/numbers`, M2-05). The
   adapter does no arithmetic on a float. It writes each number of the gateway in the shortest decimal form that reads
   back as the same value, and reads that text into whole millionths. The values that the gateway uses for "no value"
   stay "not available" and never become a price, a size or zero; M2-05 takes them from IBKR's documentation and from the
   evidence of RUN-21B.
   - A price, an index value or a price of a bar with more than six decimals is not taken over. It is "not available"
     for that message, it is counted for its contract and shown with the figures of the feed's quality (08 §Feed
     quality), and the recorder writes it as the engine took it, so that a replay sees what the live engine saw. It is
     never rounded, because a rounded price is a price that nobody quoted.
   - Greeks and implied volatility keep their rule: each is rounded once to a millionth when it comes in (11 §6).
   - A value of an order, an execution, a fee or the account is a broker fact and is stored as it arrived (10 §3). How
     such a value with more decimals enters the ledger is written in record B, before part 2.
## B. Accepted, text not written here
Until a row's text is written and frozen, the frozen specification stands.
| Row | What waits | For |
|---|---|---|
| CR-86, and the live parts of CR-102, CR-116, CR-169 and CR-170 | The switch of the environment; the start-safe state of a live account that joins while the engine runs; the move from paper to live on the IBKR card; the way past an unreachable broker with live records; the rewording of REQ-UI-041 on account types | The first list that links a live account, as the owner agreed on 2026-12-31 (question 4). M2 links none |
| CR-170, the risk of records left open | How the risk of records kept open past an unreachable broker counts afterwards (REQ-RSK-005, 30 §5) | Record A2, part 2. In part 1 no such record can exist |
| CR-171 point 1 | The permanent line names the loss of the internet connection | Record E, with CR-40 |
| CR-140 point 2 | The table "What you need" in 25 | Before a build leaves the owner's hands |
| CR-47 | Which account trades | Record A2 |
## Runs that set what this record leaves open
| What | Run | Until its result is in 31 |
|---|---|---|
| The three figures of the keep-alive | RUN-16A step 7 | M2-04 builds no keep-alive (18 §Open figures) |
| Whether the gateway reports paper or live, and the codes of reach and authenticate | RUN-16A step 1 (T-CONF-015) | The account check is by account alone; an unmapped answer is `VENUE_CONNECT_REFUSED` |
| How missing rights and delayed data show | RUN-21A | Mapped from the documentation only |
| The markers of "no value" | RUN-21B | From the documentation only |
| What the read-only setting shows | RUN-16B | Without a sign, an empty order list proves nothing (part 2) |
| The gateway without its own link | RUN-16A step 7a | Seen as a feed going STALE and through the keep-alive |
| A reconnect after a change of host or port, and the daily restart | RUN-16A step 8, RUN-21E | A new connection with a new epoch |
| `recorder.sample_ms` and the size of a day's file | PAPER-1 (M2-25) | 0: nothing is left out |
| The first day of the calendars | Computed in M2-07 | — |
| The price broker of M2, and `ibapi` or a client of our own | M1b-36 after RUN-21, written by M1b-37 | Both routes unset |
## Questions for the owner
Only the owner can answer these. He answered questions 1 to 4 and question 6 in the chat with Kiro, the orchestrator, on
2026-12-31; his words are quoted as he wrote them. Question 5 is open.
1. **May IBKR's quotes and bars be stored** for your own research and replay (31 §6, first IBKR row; M1b-32 to M1b-34)?
   The evidence is a pointer to IBKR's terms, their date and a one-line paraphrase in `testdata/conformance/licences.md`.
   With no, the recorder writes nothing, and the ten recorded sessions of M2's exit cannot be met as 27 is written.
   **Answered by the owner, 2026-12-31:** "yes  iconfirm". This is the owner's statement that IBKR's terms allow it. The
   row of 31 needs IBKR's own document as its evidence (31 §6): the document is still to be attached. Until its entry is
   in `licences.md` and the answer is merged into 31, the row stays NOT_VERIFIED and the recorder writes nothing.
2. **Which market-data subscriptions does the account hold, and are they enabled for the API** (31 §6, second IBKR row)?
   On 2026-12-31 you wrote that the data subscriptions exist, that V1 has used them for about a year, and that you will
   stop V1. That statement is noted. The row needs the document with its date and the names of the packages, and no
   account number.
   **Answered by the owner, 2026-12-31:** "spx es nq spy qqq all package". ES and NQ are futures, outside the closed scope
   of ADR-0023; they are not used. Whether the packages include OPRA's options and Cboe's index data for SPX and the VIX,
   and whether they are enabled for the API, is not assumed: RUN-21A, the check of each entitlement, shows it. The row
   stays NOT_VERIFIED until that result and the document are recorded (31 §6).
3. **IBKR as the price broker of M2, and `ibapi` kept or not** (D-06, ADR-0062 decision 3, M1b-36), after RUN-21.
   **Answered by the owner, 2026-12-31:** "3 yes". IBKR is M2's price source and `ibapi` is kept, provided that RUN-21
   passes. M1b-37 writes the choice after RUN-21; until then both routes stay unset (§Runs that set what this record
   leaves open).
4. **Do the rows that need a live account move to the first list that links one** (CR-86 and the live parts of CR-102,
   CR-116, CR-169 and CR-170; §B), as D-64 moved other rows?
   **Answered by the owner, 2026-12-31:** "4 yes". The rows of §B move to the first list that links a live account.
5. **The freeze word** for this record, after a model that did not write it has approved it. **Open.** Until it is given
   this record stays Proposed, and `CLAUDE.md` §2 is unchanged.
6. **Where the runs of M1b happen.** The spike's programs were written for macOS: they call tools of macOS and keep the
   account numbers in the Mac's keychain.
   **Answered by the owner, 2026-12-31** (his point 5, which answers this question): "linux but later we need to test in
   mac and windows". The runs of M1b happen on Linux, on the owner's computer. The spike is therefore made to run on Linux,
   and its programs are reviewed again before the next run. A later requirement: the broker runs are made on macOS and on
   Windows before the first release that ships to each. This moves no milestone and changes no task list.
## Considered and not taken
- **A QR code for the TOTP secret.** It is easier to scan, but it needs a third crate or a library of the UI, and both
  need a record. The owner can ask for it at the freeze.
- **Rounding a price with more than six decimals.** It would store a price that nobody quoted, and a replay could not
  tell it from a real one.
- **Sampling from the first day at the figure that 18 held (1000 ms).** ADR-0049 says that a sampling rule can change an
  option bar; without the measurement of PAPER-1 nobody knows whether it does.
- **Inferring paper or live from the port or from the letters of the account.** 05 §1 forbids it, and a mistake there
  would put a live account under paper rules.
- **Writing the live rows now.** M2 cannot link a live account, so no test of M2 could prove them.
- **Taking the calendar from IBKR's daily bars.** A missing bar and a holiday would look the same.
## Consequences
- **Which task builds which point.** M2-01: A1 points 4 and 17. M2-04: points 3, 5, 7 and 8. M2-05: F1 point 4. M2-07:
  F1 point 3. M2-08: point 6. M2-10: point 1. M2-12: F1 point 1. M2-15, M2-16 and M2-25: F1 point 2. M2-17 and M2-23: D.
  M2-18: points 2, 5, 7, 9, 10 and 11. M2-19: point 16 and F1 point 1. M2-20: point 15. M2-22: points 5, 12, 13 and 16.
  M2-24: points 5, 6 and 14.
- **An update of IB Gateway can lapse every IBKR cell** when it changes the server version. New entries on IBKR prices
  are then refused until the rows are run again. The card says so; nothing that reduces risk is blocked.
- **The first part still waits** for what ADR-0062 decision 3 names: M1 done, the M1b results for its rows written into
  31, the two IBKR licence rows answered, the choice of the price broker and the client library, and this record frozen.
- **The second part** needs records A2, B, C, E and F2, written and frozen.
## Where the text goes at the freeze
| Place | Change |
|---|---|
| 01 | REQ-UI-041, as below |
| 02 | One row: `hmac` and `sha1` for TOTP, in one module of `runtime` (D point 1) |
| 05 §5 | The names and meanings of `VENUE_UNREACHABLE`, `VENUE_CLIENT_ID_IN_USE`, `VENUE_PAPER_NOTICE_OPEN`, `VENUE_CONNECT_REFUSED`, `VENUE_ACCOUNT_MISMATCH`, `LIVE_ACCOUNT_NOT_AVAILABLE`, `MARKET_DATA_NOT_ENTITLED`, `MARKET_DATA_DELAYED`, `VENUE_IN_USE`, `CAPABILITY_LAPSED` and `NO_ORDER_ROUTE`; the task that builds each refusal writes its entry |
| 05 §2 | The sentence on a venue value with more decimals points to F1 point 4 |
| 08 §Venue connection | Point 1 (the link for prices), point 7 (two events of T-FSM-076), point 8 (the keep-alive in T-FSM-082 and T-FSM-083) |
| 10 §3a | `linked_venues` keeps the cause of a failed attempt and a Disconnect of the owner; `VenueStateChanged` gets `by_owner` |
| 11 §1, §4, §4a, §4b | IBKR as the provider of M2 and no fallback mark; the calendars; the recorder leaves nothing out until PAPER-1 |
| 18 | The three keep-alive settings in §Open figures; five broker fields leave RESTART; both routes unset; `recorder.sample_ms` 0 or more, shipped 0 |
| 19 §2, §3, §4 | `venues.link`, `venues.unlink`, `venues.connect` and `venues.disconnect` as points 3, 9, 10 and 11 say; the codes; the stage of an attempt in the payload of `venues.connect` |
| 21 §2 | "IB Gateway settings with credentials" becomes "IB Gateway settings"; no IBKR sign-in is stored |
| 21 §5 | The secret, how it is shown, and the clock tolerance (D points 2 and 3) |
| 31 §2 | When a cell lapses (point 15) |
| 17 §3 | `venue.disconnected` also names an account that does not match (point 3) |
| 18, row `venue.{venue}.environment` | Bounds, IBKR: "paper or live; in M2 only paper, a draft with live fails (ADR-0065 A1 point 4b)" |
| `deny.toml` | Written by M2-01: BSD-3-Clause for `time-tz` alone |

**REQ-UI-041, the changed sentences.** *Old:* "asking only what that broker needs (IBKR: a port choice that defaults to
finding it; tastytrade: the sign-in its API requires)". *New:* "asking only what that broker needs (IBKR: the port of the
account type chosen, which the owner changes only when he changed it in IB Gateway; tastytrade: the sign-in its API
requires)". *Old:* "The engine SHALL refuse a disconnect while a trade is open or working at that broker, a paper account
with trades on record becoming live, and a route to a broker that is not connected, each in words." *New:* "The engine
SHALL refuse a disconnect or a removal of a broker unless its account is flat and no route names it, a paper account with
trades on record becoming live, and a route to a broker that is not connected, each in words; past a broker that cannot
be reached the owner may confirm as 19 §2 says (ADR-0065)."
## Verification
The record is a document. `node scripts/check-spec.mjs` checks its form and its references. Each point is proven by the
test that its task names in the task list (§6 there), once the record is frozen.
