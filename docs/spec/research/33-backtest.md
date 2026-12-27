# 33 — Backtest and simulation

There is one engine. A backtest, a replay, a Dry Run trade and a simulated manual order all run
the same evaluator, RiskAuthority, AccountAuthority and protection code as live trading. What
differs is only the two adapters at the edge: where quotes come from, and who fills the order
(REQ-RSH-001, REQ-RSH-003, ADR-0027).

| Mode | Market data | Execution | Clock |
|---|---|---|---|
| Live | Provider feed (11) | Broker | Real |
| Paper | Provider feed | IBKR paper account | Real |
| Dry Run | Provider feed; before M2 there is none, and `adapters::replay` takes its place (§4) | SimBroker | Real; with the replay feed its virtual clock |
| Replay (session player, Preview) | `adapters::replay` | SimBroker | Virtual; the pace of the session player is in §5 |
| Backtest | `adapters::replay` | SimBroker | Virtual, as fast as possible |

There is no second implementation of a rule, in any language (REQ-UI-056).

## 1. Determinism

Time comes from the input (REQ-A-012). The replay adapter emits each quote with its recorded
timestamp, and timer events are generated from the same virtual clock. Identifiers come from a
seeded id source (05 §1). The same session, config version, fill-model settings and seed give
byte-identical journals. The seed of a run is written with its results (§6). One recorded session produces the
same decisions, trades and P&L through backtest, replay and Dry Run when the three are given the same
equity and no wealth plan lowers a size or refuses an entry (REQ-RSH-003, T-TEST-014). A Dry Run entry
is judged with its plan and a backtest is not (30 §3a), so the comparison leaves the values of the plan
step out.

## 2. The one fill model (REQ-RSH-001)

`adapters::sim` holds the only fill model. It decides on quotes, never on bars.

| Case | Rule |
|---|---|
| Quote not execution-qualified (REQ-MD-015) | No fill |
| Marketable buy | Fills at the ask plus `sim.slippage_ticks` |
| Marketable sell, stop-ladder market order | Fills at the bid minus `sim.slippage_ticks` |
| Resting buy limit | Fills when the ask is at or below the limit, at the limit |
| Resting sell limit (target, protective sell) | Fills when the bid is at or above the limit, at the limit |
| Size | At most the displayed size of that side per quote update; the rest stays working, so partial fills occur |
| Latency | A fill is possible only from `sim.latency_ms` after the order was sent; the default is the measured broker acknowledgement time (31) |
| Combo | Judged on the natural net price of the legs (buy legs at the ask, sell legs at the bid); fills only when it reaches the limit; all legs fill together |
| Fees | The fee schedule of the venue being simulated (`content/fees/`) |
| Cancel and replace | Take effect after `sim.latency_ms`; a fill inside that window wins, so races are exercised |
| Expiry | Cash settlement or exercise by the series rules (09) |

It never fills at the mid, never fills on a stale quote, and never fills more than was shown.
`sim.slippage_ticks` and `sim.latency_ms` are config (18); a study states the values it used and
may raise them, never lower them below the measured ones (32 §5).

## 3. Replay feed

`storage` reads the recorder's files (10 §9), and `adapters::replay` plays them, and the small sessions in
`testdata/sessions/`, through the same `MarketFeed` trait as a live provider. The MarketHub builds
bars and indicators from them exactly as it does live; nothing is precomputed. Vendor data sets
are converted once into the recorder's format by a registered converter, so the engine sees one
format.

**Earlier bars in a replay (ADR-0049).** A replay starts with no bar of its own. It gives each set of bars at its
place in the file (10 §9), so no rule sees a bar before the engine that made the recording had it. A request for
history is complete when two things together cover its span: complete sets that stand before that place, each no
further than its own receipt (ADR-0051), and the time
since the recording of the series began in which the feed was connected and not stale (11 §3), because the engine under
test has had the messages of that time. When the recording begins in the middle of a disturbance, that time begins where the
quote check first counts the feed as connected (ADR-0052). A new epoch ends such a time, also without a word that the connection was
lost, and it never answers a request for `MARK` bars, since no message carries a mark (ADR-0051). Until then the request stays open. It fails when the replay reaches a failure of
that series, and at once when no later set of the series stands in the file. These bars are what that engine was given,
and nothing is computed for the replay.

**What else a replay does (ADR-0049).** It gives every series of the file from the place where its recording begins,
whether the engine under test has subscribed it or not, and that engine keeps what it is given. So a strike that it
looks at later than the recorded engine did has its quotes and its bars already. A request for the chain is answered
with the last one before that place. At a `GAP` it forgets everything that it was given but the finished bars, and until
the whole state is written again the feed counts as not connected. The replay declares the capabilities that the
recorded feed declared.

**The sample day (ADR-0045).** The app ships one synthetic session of SPX and VIX in `content/sessions/`,
a plain text file with a version. A rule with a written seed made it; it holds no value of any provider.
- It carries the earlier bars that the shipped templates need to warm up, and it is dated on a session
  day of a calendar that ships.
- It is written so that, with the shipped settings and a capital that reaches one contract, the day shows at
  least one trade from entry to receipt and one entry refused with its reason. If a later build finds
  otherwise, the file is changed, never a rule or a setting.
- With a smaller capital the automated entries end as `SIZE_BELOW_ONE_CONTRACT`. That is the rule working;
  each Decision shows the budget, the loss of one contract and the capital that would have reached it, and
  the page points to it (30 §3).
- When it is loaded it is written once into the recorder's format, in the scratch folder of the run (§5).
- For Preview it counts as a stored session (12 §9.5), so a fresh install can try out and apply a template.
  Preview writes it into a temporary folder of its own and removes that folder when it ends.
- It is labelled SYNTHETIC wherever it, a trade of it or a figure of it is shown. It shows how the app
  works and says nothing about how a strategy performs.

## 4. Runner

The runner is part of `runtime`. It builds the engine from the same components as the app (the
evaluator, the RiskAuthority, the AccountAuthority, the journal writer), with the replay feed,
the SimBroker, a virtual clock and a seeded id source in place of the live ones. No component
has a second implementation. `research` holds the statistics, the reports and the study workflow
that read what a run wrote; it starts no engine (04 §3). The headless binary runs a study:

```
intellect backtest --study H-001 --variant v3 --from 2027-01-04 --to 2027-03-31
```

- It refuses a study that is not registered with a split and pass criteria (T-RSH-004).
- A 0DTE session starts flat and ends flat or expired, so sessions are independent units. To keep them
  so, a backtest reads no wealth plan and is sized by the risk settings alone, and its Decisions say so
  (REQ-WM-015, 32 §5, ADR-0042).
- It runs single-threaded and deterministic. Parallel sessions are an optimisation to add only
  when run time is measured to matter.
- It writes into the study folder (32 §6) and nowhere else; it never touches the owner's
  `intellect.db`.

The UI can start a run, list runs and read a report through the operations of 19.

**What M1 builds of it, and what T-TEST-014 compares there (ADR-0046).** M1 builds the wiring above in
`runtime`: the engine started headless on one thread, with the replay feed, the SimBroker and the virtual
clock. It has no study command, no study folder and no registry check; M3 adds them on top. The three
paths of T-TEST-014 in M1 read the same session file with the same seed:

| Path | How the engine is wired |
|---|---|
| Backtest | The wiring above: headless, one thread, as fast as possible |
| Replay | The session player (§5) |
| Dry Run | The app as the owner starts it, with its own threads and channels and Dry Run ON, fed by `adapters::replay` on its virtual clock instead of a provider, with a starting capital (§5) |

From M2 on, a Dry Run on a provider feed is compared too, by replaying the session it recorded.

## 5. Preview and the session player

Preview (REQ-STU-006) is a replay of a draft definition over recorded sessions: read-only, no
order to any venue, no message sent. The session player (REQ-UI-046) is the same replay driven
from the UI with play, pause and step. Both run on this engine; there is no stub (ADR-0028). Like a
backtest, neither reads a wealth plan, and their Decisions say so.

**Starting capital (ADR-0045).** A played session, a backtest and a study have no broker equity. Each is given
a starting capital: an input of the run that the owner types, in USD, above zero. It is recorded with the
run and shown with every result of it. There is no default, and no screen proposes a figure: the field
is empty each time, also after a Decision that named a capital. The equity of the run follows from it
(30 §3). Preview sizes nothing (19 §4) and needs none.

**The pace of the session player (ADR-0055).** PLAY runs the virtual clock at the pace of a real one. PAUSE lets it stand.
STEP gives every message of the next recorded moment, that is, every message with the next time in the file, and then the
clock stands again; what a timer owes up to that moment happens too. There is no other speed. The same stretch gives the same journal,
whether it is played or stepped through (§1). So the clock of the session also stands while the trading core still has something to do or waits for a
commit: the next message comes only when everything of the moment before is stored (ADR-0057).

**Playing a session in the app (ADR-0045).**

1. **Entering.** Loading a session needs every linked account flat (18 §Activation) and a platform that is
   not HALTED. Both are judged again when the old process is about to end. If a linked account is not flat
   then, for example after "Quit anyway", or the platform is HALTED, the new process starts normally instead
   and says why the session was not loaded (`not_loaded` of the topic `player`, 19 §4). It does the same when the owner's data cannot be
   copied or read (point 2), or would first have to be brought to the schema of this build, or when the folder of the run
   cannot be made, or when any other cause keeps the run from beginning (`SESSION_NOT_LOADED`, ADR-0056). While a session is loaded no other one can be:
   the owner leaves first, because the accounts and the safety state are read only by a normal start (ADR-0055). LOAD is a Restart (08 §Platform mode): the shell gives the new
   process the session, the starting capital and the choice of point 3, which are stored nowhere. The new process holds the lock on
   the data folder, connects no broker, and asks for the sign-in like every start. While a broker is linked,
   the banner of REQ-UI-005 adds on every page: "Your broker is not watched."
2. **Records.** The journal of the run is a new scratch database in a new folder among the temporary files
   of the operating system, and the `emergency.log` and the `market.db` of the run lie beside it. The owner's
   `market.db` is not written and the recorder is off, so no invented bar ever feeds a live indicator. The
   owner's `intellect.db` is only read, once and before the run begins, and the owner's `emergency.log` is not touched. Nothing of
   the run enters either of them or a backup. The folder is removed on leaving, and at the next start of
   the app when it was left behind.
   - **How it is read (ADR-0055).** The new process holds the lock on the data folder. It copies `intellect.db`, with its `-wal`
     and `-shm` when they are there, into the folder of the run and opens only the copy as a database, never one of the owner's own files.
     It does none of the steps of a normal start that write into them. The folder of the run is for its owner alone,
     and the copy is removed as soon as the settings, the definitions and the install id are read, before the run begins.
   - **What the run is (ADR-0055).** `run.json` beside the scratch database holds the session with its checksum, the starting
     capital, what runs, the seed and the build. It goes with the folder.
   - **The log (ADR-0055).** A run writes into the owner's `logs/`, and each of its lines carries the mark of the played session, so that none
     reads like the owner's own trading.
3. **What runs.** Every run is in the paper environment with Dry Run ON and the manual route SIM, whatever
   the copied settings say, so each order goes to the SimBroker. A recorded session runs with a copy of the owner's settings and ACTIVE definitions, and of the PAUSED scanners that these name, which stay paused (ADR-0056), in the
   scratch database. For the sample day the owner chooses when loading it: the shipped settings and
   templates, ACTIVE in the scratch database only, or that same copy of their own. The shipped ones are
   preselected, and are the only choice while no strategy of the owner is ACTIVE; the page then says that
   a strategy is applied in the Studio first. Beside the choice it says: "This day is invented. Its results
   are never evidence for a strategy. It holds SPX and VIX only." A result of a synthetic session never
   counts for the evidence of 32 or 16 §8. A definition that finds no data in the file is skipped with its
   reason, as always (12).
4. **Leaving.** "Leave" is on every page while a session is loaded, beside the banner of REQ-UI-005. It works
   at any moment, also with a simulated position open. It is a Restart into a normal start (04 §6), which
   connects the brokers. The confirmation of 19 §4 names what is open in the run as simulated. Once it is
   given the run ends at once: its clock stands still, so the stop waits for nothing of it. The locked page
   has "Leave" too: a forgotten password is then recovered after the normal start (21 §5).
5. **Closing.** Closing the window hides it, as always. Quitting ends the run like leaving. The next start is
   a normal start and never resumes a session, also after a crash.

## 6. Outputs

| Output | Content |
|---|---|
| Journal of the run | The same record types as live, in a scratch database |
| Decisions | Every signal with each gate's result, including every no-trade and its reason |
| Trades and receipts | From the same ledger code (09) |
| `results.json` | The statistics of 32 §5, the starting capital (§5), the settings, the seed, the commit hash, data checksums |
| Forward report | The same statistics computed from the owner's journal for a strategy version's Dry Run or paper trades, with the plan facts of 32 §4 (REQ-RSH-007) |

## 7. What a backtest cannot show

Every report states these limits:
- Queue position and hidden liquidity: a resting limit may not fill in the market when the model
  fills it, and the reverse.
- The recorder samples quotes at `recorder.sample_ms`; moves between samples are not seen.
- Broker rejections, halts, wide markets at the open and the close, and the owner's own market
  impact are not modelled.
- Results cover only the recorded period and its regimes.

That is why forward evidence on live data is required before approval (16 §8).

## 8. Tests

| Test | Proves |
|---|---|
| T-RSH-001 | Each row of §2: no fill on an unqualified quote, never at the mid, never more than displayed size, latency respected |
| T-RSH-002 | The recorder writes what the feed sends of the underlying, the VIX and every subscribed contract for a session, and their earlier bars. A replay of the file gives the same messages in the same order, renews the age of no side that did not change, and gives no bar before its time. The cases: a side that vanishes, two changes with one receive time, a clock that was set back, a reconnect, a request for history over a time without a connection, a restart, a strike listed during the day, an answer that comes late, one that fails, a pause of the recorder, a lost message, an answer that comes in a gap, a contract that is given up, and a series that is subscribed later than in the recording |
| T-RSH-003 | A study reproduces `results.json` exactly from its commit, checksums and settings |
| T-TEST-014 | One session: identical decisions, trades and P&L through backtest, replay and Dry Run, when the three are given the same equity and no wealth plan lowers a size or refuses an entry; the values of the plan step are left out of the comparison |
