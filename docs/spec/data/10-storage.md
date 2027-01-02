# 10 — Storage

Where everything the engine keeps is stored, who writes it and how it is rebuilt (ADR-0031). The
journal is the only truth; every other table is a projection of it (REQ-A-007).

## 1. Stores

The data directory is on the owner's machine and never in the repository (04 §10):

```
<app data>/IntellectV2/
├── instance.lock    locked by the running engine: one instance per data directory (21 §3)
├── raise.request    left by a second start; the running app raises its window and removes it
├── intellect.db     the journal and its projections
├── market.db        bar cache
├── emergency.log    risk-reducing commands when the journal cannot commit
├── recordings/      recorded sessions, one file per session date and instrument
├── backups/
└── logs/
```

`<app data>` is `~/Library/Application Support` (macOS), `%APPDATA%` (Windows),
`~/.local/share` (Linux).

| Store | Contents | Single writer | Retention |
|---|---|---|---|
| `intellect.db` | The append-only `journal` table (§2) and every projection table (§3 to §3c) | Journal writer | Forever |
| `market.db` | Option and underlying bars, history-run times, the cache of venue contract references (§8) | Market-store writer | Option bars: 10 regular-hours sessions (REQ-MD-007); underlying and VIX bars: per frame, the longest history a condition or a figure needs on it (REQ-MD-025, 11 §4). The file can be deleted and refilled from the provider at any time |
| `recordings/` | Recorded sessions of the scanned chains, the underlyings and the VIX (§9, REQ-RSH-002) | Market-store writer | No limit other than the owner's |
| `emergency.log` | The records §2 lists, written while the journal cannot commit | Emergency writer | Reset after its records are replayed into the journal |
| `backups/` | Encrypted copies of `intellect.db` (§5) | Backup task | The last 14 (`backups.keep`) |
| `logs/` | Redacted text logs (REQ-SEC-003) | Logger | Rotated |
| OS keychain | Broker tokens and keys, Telegram bot token, SMTP password, the owner's sign-in and the backup key, each under the install id (21 §2) | `keyring` | Until unlinked or replaced |

SQLite settings:

| File | Mode | `synchronous` | Meaning |
|---|---|---|---|
| `intellect.db` | WAL, `foreign_keys = ON`, `recursive_triggers = ON` and `wal_autocheckpoint = 0` on the write connection | `FULL`, with `fullfsync = ON` on macOS so every commit uses `F_FULLFSYNC` | A commit returns only when its bytes are on stable storage. No commit carries a checkpoint (§2). Without `recursive_triggers` an `INSERT OR REPLACE` removes a stored row and no append-only trigger fires (§4) |
| `market.db` | WAL | `NORMAL` | A lost tail is refilled from the provider |
| A recording file | WAL | `NORMAL` | A crash can lose the last moments of the session; at the session's end the file is checkpointed, closed and never written again |

Exactly one thread holds the write connection of each file (REQ-A-008, §6). Queries use separate
read-only connections; under WAL a reader never blocks the writer.

## 2. The journal (ADR-0031, ADR-0011)

One table in `intellect.db`. One row per domain event, in order. A row is never changed.

| Field | Type | Notes |
|---|---|---|
| `seq` | u64 | Global, gap-free |
| `event_id` | UUIDv7 | Record identity |
| `stream` | string | `acct:<venue>:<account>:<env>`, `config`, `mode`, `market`, `system` |
| `stream_seq` | u64 | Gap-free per stream |
| `type` | u16 | Event type from the registry |
| `schema_version` | u16 | Payload version; old versions remain readable forever |
| `ts_ns` | i64 | UTC wall clock |
| `mono_ns` | i64 | Monotonic clock |
| `causation_id` | UUIDv7 | Event or command that caused this one |
| `correlation_id` | UUIDv7 | Trade or decision correlation |
| `idempotency_key` | [u8; 32] | Duplicate suppression |
| `payload` | bytes | `postcard` binary encoding |
| `crc32c` | u32 | Over every preceding field |

```sql
CREATE TABLE journal (
  seq INTEGER PRIMARY KEY,                  -- assigned by the engine; each row is the last seq + 1
  event_id BLOB NOT NULL UNIQUE,
  stream TEXT NOT NULL, stream_seq INTEGER NOT NULL,
  type INTEGER NOT NULL, schema_version INTEGER NOT NULL,
  ts_ns INTEGER NOT NULL, mono_ns INTEGER NOT NULL,
  causation_id BLOB, correlation_id BLOB, idempotency_key BLOB NOT NULL,
  payload BLOB NOT NULL, crc32c INTEGER NOT NULL,
  UNIQUE (stream, stream_seq));
CREATE INDEX journal_correlation ON journal (correlation_id, seq);
CREATE INDEX journal_idempotency ON journal (idempotency_key);
CREATE TRIGGER journal_no_update BEFORE UPDATE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER journal_no_delete BEFORE DELETE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
```

One index more comes with the trading tables of §3 (ADR-0054):

```sql
-- The few records that say that the broker and the trades differ (31) or agree again (32). When the
-- broker names a contract for the first time, the last of them says if its position is reconciling.
CREATE INDEX journal_differences ON journal (seq) WHERE type IN (31, 32);
```

**Commit and durability.**

- **Sequence.** `seq` is assigned once, when a record is handed to the journal writer, in
  hand-over order. The emitter gets it back at once, so a venue command can wait for it.
- **Commit.** The writer takes every waiting record, inserts the rows, applies each record's
  projection changes (§3) and commits, all in one transaction. A waiting record starts a commit
  at once; records that arrive during a commit join the next one (ADR-0011 §4). There is no
  timer on this path. **A commit is bounded (ADR-0052):** it takes no further item once it holds 1,024 records, and what
  waits goes into the next one. Without the bound the first record of a full queue would wait
  for all the others. The last one waits as long as before, and `journal.hang_limit_ms` has to stand above that wait.
  The replay of steps 4 and 5 of the emergency log below is one commit and is not bounded.
- **One event, one item (ADR-0046).** All records that one event causes are handed over together, as one
  item with consecutive `seq`, and an item is never split between two commits, except by the failure rules
  below: they drop the record of a withdrawn command, keep the rest waiting and decide the protective order
  again through `emergency.log`. Each execution report is an event of its own. When one fill arrives in
  several pieces, the item of each piece holds the fill, its ledger lines, a `ProtectionChanged` and, when
  one can be sent now, the protective order or its change. `ProtectionChanged` names the state, the quantity
  required and the quantity working after that piece, and the reason when nothing is sent: the first
  protective order waits for its acknowledgement (08 T-FSM-259), the policy asks for nothing (USER_MANAGED),
  an exit runs and takes the quantity (08 T-FSM-241), a cause of 08 T-FSM-045 stands in the way, or a
  closing fill left nothing to change. So a crash at any point leaves no committed fill without the
  record of what protects it: a fill that waits in memory is not committed either.
- **`ProtectionChanged` names the sells that are too many (ADR-0054).** From the moment the excess rule (13 §1)
  finds too many sells for the trade or for its ExposureKey, until every sell that it ends is dead and the rest is
  within the long, the record carries the field `overlap`, in every state of protection, also while an exit runs.
  It is the reason `SELL_OVERLAP` (05 §5) with the contract, the long, and each sell that can still fill with its
  quantity. When only this field changes, that is a record too. The alerts `protection.over` and
  `protection.sell_overlap` name the sells from it (17 §3), because an alert is made from records alone. A record
  of an earlier payload version does not have the field, and it is read as empty.
- **`durable_seq`** is the highest `seq` whose transaction has committed. No venue mutation
  leaves the engine until its record is inside `durable_seq` (REQ-A-013, 04 §5). The writer
  publishes it as an answer in the trading core's queue; the core reads it there and then releases
  the command, once.
- **What others see.** Queries read the projection tables, so they see committed state only.
  Alerts are created from committed records (REQ-ALR-001).
- **Checkpoint.** SQLite's automatic checkpoint is off on the write connection, because it runs
  inside a commit and makes that one commit much slower. The journal writer runs the checkpoint
  itself, in `PASSIVE` mode, after a commit, and only when no record waits and more frames
  than a threshold are not yet checkpointed. `PASSIVE` never waits for a reader: while a long
  reader (the backup copy, an integrity check) holds an older snapshot it moves what it can, and
  the rest follows at a later idle moment. A checkpoint that fails or cannot finish is not a
  journal failure: no commit depends on it; it is logged and tried again. The threshold comes
  from the M0 measurement, which also shows whether the file needs a hard bound. Nothing more
  is built before that (§2a, ADR-0031).
  **When the writer opens the file it empties the log once (ADR-0057),** at a start and at a Resume that opens a new writer.
  Otherwise the pieces behind a damaged place would keep the mark of the log, and the next start after a crash would halt again
  for the same damage. While a reader holds the log, the writer waits a few seconds at most and then goes on.
- **Crash.** SQLite rolls back a transaction that did not finish. A record is either in the
  journal together with its projection rows, or absent. Nothing is truncated by hand.
- **An error does not prove absence (ADR-0040).** A commit can return an error after SQLite has
  written it, for example when only the last sync fails. Until the owner's Resume or a restart its
  records count as not durable: no command is released on them and no value of them is in force. The
  replay after the Resume, or the next start, shows whether they are stored. A screen or an alert that reports such a failure says "not confirmed",
  never "not saved".
- **Failure.** A commit that returns an error raises HALT `journal_append_failures`: the
  platform is HALTED and latched (REQ-SAF-002, 16 §7). For HALT the condition is healthy again when the
  writer is idle and Doctor's disk check passes (ADR-0041). The proof is the commit in REPLAYING after
  the Resume: when that one fails too, the platform halts again (08 T-FSM-096).
- **Hang (ADR-0041).** A commit whose oldest record has waited longer than `journal.hang_limit_ms`
  counts as a failed append, and the same HALT follows. The watchdog measures it, on a thread of
  its own (04 §7a). For HALT the condition is healthy again when the commit has returned.

**When a commit fails or hangs (ADR-0041).** One rule serves both. The trading core does this, in one
step, when it reads the answer or the watchdog's event:

1. **It withdraws every command whose record is not durable.** A withdrawn command is never
   released, also not when the commit completes later. A withdrawn **create** ends NOT_SENT. After
   a withdrawn **cancel** or **change** the order keeps its state, still counts everywhere and
   keeps its reservation (08 §Order). Its record may still become durable, and nothing in the journal
   says that it was withdrawn. The tables therefore show the order as pending. That is no evidence of a
   cancel: the engine looks the order up once, as soon as the venue can answer, and journals the answer
   as its state (T-FSM-252). After a restart the order sync settles it (T-FSM-251). The time a cancel
   may stay unanswered (T-FSM-248) runs from its release, never from its record. A withdrawn entry carries the reason
   `HALTED_RESUME_REQUIRED`, and every other withdrawn command `NO_DURABLE_RECORD` (ADR-0057).
2. **It latches HALTED** (16 §7).
3. **It decides again what reduces risk,** with new identifiers, through `emergency.log`. Entries
   are not decided again.
4. **It hands the journal writer nothing more** until the owner's Resume or a restart. The core keeps
   every record until it has seen it durable. A record of the failed commit that is not a command
   therefore waits too, in memory with the later ones, in the order made and with its own `event_id`.
   The record of a withdrawn command is dropped.
   **The record of an owner command that can add exposure, or that posts to wealth, does not wait:** a
   config apply, rollback or import, a Studio apply or resume, a strategy approval, a Go Live, Dry Run
   off, a change of environment or manual route, a kill-switch release, a wealth command. The owner was
   told "not confirmed", so the core drops it. The replay looks up its `event_id`. Only when the journal
   already holds it does it take effect, and an outcome that names the command says so.

Until the Resume every admitted command goes through `emergency.log`, also when the commit has
returned meanwhile.

**Emergency log (ADR-0031 §6, ADR-0011 §7, ADR-0041).** `emergency.log` is a plain file of 16 MB,
preallocated at first run and again after each replay. Each record is the journal's fields
`postcard`-encoded, framed by a length and a `crc32c`. The **emergency writer**, a thread of its
own, writes it, so a hung journal writer does not block it.

1. It is used only while the journal cannot commit, and for the latch of a stalled trading core (04
   §7a), and only for these records:

   | Record | Why it is admitted |
   |---|---|
   | The cancel of an entry order, or by the owner of a found buy whose purpose is unknown (13 §1, ADR-0058), also as the wish alone (08 "A wanted cancel", ADR-0057) | Less exposure (REQ-SAF-004). Without the wish an UNKNOWN entry could go on after a restart and fill |
   | A protective or exit sell within the attributable long quantity | The same |
   | A buy that closes an attributable short spread leg, or the short that a late sell left (13 §5c, ADR-0053) | The same |
   | The cancel or the change of a sell the engine sent, when it serves an exit already decided | Without it no exit can start while the target rests: the ladder clears first (13 §5) |
   | The cancel of a sell the engine sent that is above the long, in an exit or outside one, and of one that came back after its end (08 T-FSM-312, T-FSM-367) | The excess rule (13 §1): such a sell can only make the owner short |
   | The cancel or the change of a protective sell whose quantity no longer fits the open quantity | Without it a part of the position stays uncovered, or the sell is above the long |
   | A lower price of a protective sell, decided by `SOFT_STOP`, `TIME_STOP_PROFIT_LOCK`, `EXTENSION_LOSS` or `MAX_HOLD`: its change, or its cancel where the venue ends the old order before the new one (13 §3, ADR-0058) | The order fills more easily. A higher price, and every other new target price, waits for the journal |
   | The owner's cancel of a sell the engine sent (13 §5c) | The owner's word on an order that rests. For a sell the engine placed for itself the record also carries the policy USER_MANAGED |
   | The cancel or the change of a buy that closes a short spread leg, in a buyback already decided | The buyback clears first too (14 §7) |
   | The cancel of the owner's buy that closes the short a late sell left (13 §5c, ADR-0053) | Without it the buy could open a long |
   | The refusal record of a withdrawn create | It proves that no venue command was released. It is written before the record of the order that replaces the withdrawn one |
   | The HALTED latch | 16 §7 |
   | `ModeChanged` that engages the kill switch (ADR-0057) | Less exposure. It counts at once, also without a record. Without this row a restart after a failed journal would forget it. A release is not admitted |
   | The mark of the planned stop | Without it the next start would report a crash (below) |
   | `OrderCreated` of an order with the engine's own mark that was found at the broker while the journal cannot commit, so that only memory has its record (13 §1). Only in the append of its cancel, and before it. For a sell: when that cancel serves an exit already decided, or when the excess rule ends the sell because it is above the long (13 §1). For a sell and a buy: when the owner cancels it (16 §7). The engine cancels no found buy by itself (13 §1, ADR-0058) | Without it that cancel names an order that no table has. The exit would wait for the Resume, or a sell that can make the owner short would go on working until then, or the owner could not cancel a buy that can still fill. It sends nothing: the order is at the broker already |
   | `TradePlanned` of a trade that only memory knows and whose contracts are held already: one that continues an ended trade (08 T-FSM-139, T-FSM-313), or an EXTERNAL one (REQ-A-023); for the found order of the row above also when nothing is held (ADR-0058). Only in the append of the sell, the buy, the found order (the row above, ADR-0058) or the owner's word (the next two rows) that needs it, and before it (ADR-0057) | Without it that record names a trade that no table has, and the next start could replay nothing of the file. It opens no position and approves no entry |
   | `AllocationChanged` by which the owner takes a position over, USER_MANAGED (ADR-0057) | The engine sells less by itself. Without it a restart would sell what the owner has taken over. A hand-back, and every other policy, is not admitted |
   | `ProtectionChanged` by which a flatten of the owner begins to stand, and the one by which a flatten that the journal or this file holds stands no more (ADR-0057) | Less exposure. Without the first a restart forgets the flatten; without the second it takes up one that is over, and sells what was bought since |

   **A cancel that can only be wished (ADR-0060).** A row above that admits the cancel of a sell admits it also as the wish alone,
   when the state of the sell does not let the cancel go yet, such as an unsettled change (08 "A wanted cancel"). Without it a
   restart before the Resume forgets the wish, and the sell works on after an exit or the owner wanted it ended.

   The latch and the refusal records of one failure go in one append, the latch first. So a crash can
   lose the refusal records, which leaves their orders UNKNOWN, but it cannot keep them and lose the
   latch. **Until an append with the latch was answered "yes", every append begins with it (ADR-0057).** Otherwise a sell could stand in
   the file without the latch.

   **The trade of an order (ADR-0057).** When the trade continues one that no table has either, that one stands before it, the oldest first. The
   record keeps its `event_id` and goes along again until an append with it was answered "yes"; the replay skips the second copy.
   - **Which trade gets a fill.** After a restart such a trade holds nothing yet; its fill comes from the execution history (step 5). The
     `TradePlanned` of a continued trade also names the execution that opened it. After a replay an execution goes to the trade that its order
     names. One of an order of an earlier trade of the chain goes to the last trade of the chain whose opening execution is not later than it. That
     holds also when the tables do not show yet that the earlier trade has ended.
   - **An EXTERNAL one.** The import takes this trade and opens no second one. It takes what the broker holds now, plus what the sells
     of this trade have filled.

   **The kill switch and the owner's word (ADR-0057).** The owner's word is a takeover, and the beginning and the end of a flatten. These records
   stand in the file in the order in which they came, before the cancels and the orders that follow from them. Each counts at once.
   - **When they are appended.** At once, also when no order follows, and they go along until an append with them was answered "yes". One whose
     record stood in the failed commit goes into the first append, after the latch, with its own `event_id`.
   - **Nothing is judged from missing fills.** After a start nothing is judged from an empty ledger before the order sync and the execution
     history have answered and the position asked for since then agrees: no end of a flatten, no end of a trade and no sell above the long.
   - **The replay takes from them only the owner's word,** not their quantities and prices: these can rest on fills that only memory knew, and
     the tables get them with the fills. When the trade has no allocation in the tables yet, the first of these records makes it, as an order does.
   - **The later word wins.** A takeover, also in the form of the owner's cancel of a sell that the engine placed (13 §5c point 7), ends a
     flatten before it, also when the file has no other record of that end; a flatten after a takeover
     stands. A flatten of an earlier session is dropped (08 T-FSM-298).
   - **A start that finds a takeover in the file** raises the alert of a takeover for that position again (13 §5c), because it was in memory only.
   - **A hand-back while the journal is dead** counts in memory, and its answer says that it is not confirmed. A restart before the Resume
     forgets it: the position is the owner's again, and that alert says so.
   - **Known limit:** when the end of a flatten could not be stored at all and the entry has filled further since, a restart takes the flatten up again.

2. The record is appended and synced, with the same full sync as the journal, before its command
   is released. If the append or the sync fails, nothing is sent; protective orders already resting
   at the broker stay in place and the owner is alerted.
3. **The trading core never waits for this file.** The answer comes back as an event. Without an
   answer within `journal.hang_limit_ms` the append counts as failed: the command is withdrawn, no
   further record is handed over until the writer answers, and what follows is in 08 (T-FSM-258
   for protection, T-FSM-278 for the ladder).
4. The records go into the journal at the next start, or at the owner's Resume, before anything
   else is journaled: in file order, with new `seq` and `stream_seq` values that follow the last row
   the journal really holds, their original `event_id`, timestamps and idempotency key, and their
   projection changes. **A record can be in the journal already:** a repeated replay brings it again,
   and a commit can be stored although it returned an error. The writer therefore looks up each
   `event_id` inside the same transaction. A record that is there is skipped with its projection
   changes, counts as durable with the `seq` it has, and takes effect no second time; a latch that a
   later Resume has released is not set again. Only the others are inserted, so one duplicate never
   fails the whole commit. `UNIQUE (event_id)` stays the last guard. The file is reset only after that
   commit, and nothing waits for the reset. A record whose CRC fails ends the replay there; its command
   was never sent (rule 2), and the cut is logged and alerted. Whole records can still stand behind the damage. So a file that was cut is
   put aside under a name of its own before a new one is laid out, and the alert names it (ADR-0057). A refusal record
   whose order never reached the journal changes no row. **The release of a reservation is not in the file.** So after a replay an order can
   be NOT_SENT while its reservation is still held, and it would block entries without a reason that anybody sees. The start releases it with a record of its own,
   but only with the refusal record of that order, which proves that nothing was sent (ADR-0057). A Resume finds the latch of a stalled core
   there too, so it goes the same way and resets the file (T-FSM-299).
   **A record that contradicts the tables (ADR-0057),** for example an order whose trade no table has and the file does not name: the whole
   commit fails, and nothing of the file is left out by itself. The file stays as it is. The engine answers, is HALTED with
   `journal_append_failures`, and the cause names the record. At a start that is a start that failed before its state was
   loaded, with everything that 04 §6 says of it: no stop is judged, and the owner has to watch the positions at the broker.
   At a Resume the platform is HALTED again (08 T-FSM-096). What leads out of it is not written yet (ADR-0057, group C).
5. Venue events that arrive while the journal is down cannot be journaled at once. They wait in
   memory with the records of step 4 above. **At a Resume** the writer commits them together with the
   records of the file, in the order in which all of them were made, and the Resume record last. One step of the core gives all its records one
   time. When the times are equal, what was kept in memory goes before what only the file has; the refusal of an order follows its create all the same (ADR-0057). **After
   a restart** they are lost, and the engine recovers them from the broker: the UNKNOWN protocol for
   orders and the execution history for fills (08 §Order, REQ-ACC-008).

**What the file does not cover.** It is on the same volume, and so on the same disk, as
`intellect.db`. It covers a full disk, a database fault and a journal writer that hangs. It does not
cover the loss of the volume, and it does not cover **a disk that stands still**: that stops both
writers. Then nothing is sent, neither a stop nor a protective sell. What rests at the broker keeps
working, and the owner gets CRITICAL by the ways that need no disk (17 §1).

**The mark of the planned stop (ADR-0044).** `ModeChanged(PLANNED_STOP)` is the last record a run writes
before it ends (08 §Platform mode). It goes to the journal, or to `emergency.log` while the journal cannot
commit. A run that ends before step 1 of its start is done (04 §6) writes no mark, so it hides nothing.
The mark carries what was open at the end, with the fields `positions` and `orders` of 19 §4. When it comes
out of `emergency.log`, the alert `engine.stopped_with_exposure` of that end was held in memory only (17 §1).
The start that replays such a mark therefore raises the alert from it when the mark names something.

Each process looks once, as soon as it has replayed `emergency.log`, whether the last record of the journal
is the mark. If it is not, the run before did not end by a planned stop. This finding is the first record of
its own that the start journals: `ModeChanged(UNPLANNED_STOP_FOUND)`, with the time of that last record.
`ModeChanged(LOG_SET_ASIDE)` comes right after it when a log could not be read whole (§4, ADR-0056).
The version of this build, the configuration version with the cause `UPDATE` when one is needed, and then
`ConfigFieldsActivated` follow it (04 §6 step 1).
`engine.unplanned_stop` is raised when the protection sweep has ended or as soon as a venue cannot be
reached, at the latest before this run writes its mark (17 §3). A finding that a run could not report any
more is reported by the next start, with the earlier time. The first start on an empty data directory has no
run before it and finds nothing.

**Retention.** The journal is kept forever. Nothing is compacted or moved out of the file in
V2.0, so the file only grows. No figure is assumed: its growth per session is measured in M0
(§2a) and Doctor shows it (§5).

Event families (types): `TradePlanned` (carries the VIX at entry and the trade's wealth plan, §3),
`OrderCreated` (carries the native identity, the venue contract reference of every contract the order
names, the time in force (13 §5a), the trade's wealth plan and the risk reservation, 30 §5; and, from version 2 of its payload, yes or no
for an exit that went without the list of orders, 08 §Venue connection, where absent means that nobody recorded it, and not "no", ADR-0057),
`OrderSubmitted`, `OrderAcked`, `OrderRejected` (carries the reason code with its evidence, and the
venue's text, §3), `OrderUnknown`,
`OrderNotSent` (the refusal record: the order, the reason, and that no venue command was released,
08 T-FSM-233), `OrderNotAccepted`, `OrderOwnerAcknowledged`, `OrderResolvedOffPlatform`,
`LateFillWatchReleased`, `VenueOrdersCompared` (the venue's order ids that a comparison of 05 §1a saw and the journal did not know), `OrderCancelRequested` (says whether it is the wish alone or the cancel decided,
08 §Order), `OrderCancelled`, `OrderReplaceRequested` (carries the
raised reservation of a change that adds exposure, 30 §5), `OrderReplaced`, `OrderExpired`,
`ExecutionConfirmed`, `CommissionReported`,
`ExecutionCorrected`, `LedgerEntryPosted`, `ProtectionChanged`, `ShieldStateChanged`,
`TradeStateChanged`, `AllocationChanged`, `BrokerPositionObserved`, `RiskReservationReleased`,
`ReceiptIssued` (one per receipt revision, 09 §4), `WealthPosted` (carries its plan, venue,
environment and account, 15 §2), `DecisionRecorded`,
`ReconcileMismatch`, `ReconcileResolved`, `ConfigVersionApplied`, `ConfigFieldsActivated` (a
waiting value of the configuration took effect, §3a), the definition lifecycle
events of §3b, `StrategyLiveApproved`, its withdrawal and its end (16 §8, ADR-0056), `ModeChanged` (includes the
HALTED latch, the owner's Resume, REQ-SAF-002, and the mark of the planned stop), `VenueStateChanged`, `FeedQualityChanged`,
`TradeWindowCaptured` (§3c), `AlertIntentCreated`, `AlertDelivery`, and the install events of §3a.
The in-app alerts (17 §1a, ADR-0047) add `AlertClosed` (the cause is gone) and `AlertAcknowledged`; their
`AlertIntentCreated` is written when an alert opens and each time it is raised again, and carries the whole
row of `alert_inbox` (§3).

**A Decision also records how the chosen strike stood at the signal:** the values of EMA 8, 21 and 50
and of SMA 18, the states MOM, ACCEL and ZERO of Moxy (11 §5), how many of the last Heikin-Ashi bars were green
and of how many, and the number of its bars, as the snapshot of the signal held them. The Trade Story
page shows them (REQ-UI-035) and they judge nothing. A value that the snapshot did not hold is recorded as
missing (ADR-0050). "The last" Heikin-Ashi bars are at least six, and more when a condition of the plan compares more (ADR-0057).

**The ConfigReceipt has no record of its own.** It is written inside the `DecisionRecorded` record
of the trade's entry decision, so the decision and the configuration it was judged under commit
together or not at all (REQ-CFG-009). Its resolved values are the values in force at that
decision, not the body of the version it names, and it names the fields that were waiting then
(18 §Activation). A later adjustment (REQ-CFG-010) is carried by the record of
the action that made it and is added to the trade's `adjustments_json` (§3); the resolved and
observed values are never changed.

## 2a. Measurement and fallbacks (ADR-0031 §7)

Before the first trading milestone (27) the durable commit is measured on macOS, Windows and
Linux for one day of the reference load, and the histograms are stored (REQ-PERF-009). The 35 ms
hand-off targets stay (REQ-PERF-001, REQ-PERF-002). The same M0 run records, on a journal of
that day's size, the journal's growth per session, the size and the duration of a backup (§5),
and the cost of `quick_check` and `integrity_check` (§4). It reports the duration of each
checkpoint, the longest time a record waited behind one and the largest size the write-ahead
file reached, and from them the checkpoint threshold of §2. Until then
no figure is assumed. Before recorded sessions exist (M2) the day is a declared synthetic one,
with stand-in projection rows so that a commit carries a realistic write; the run is repeated in
M2 at recorded rates. The backup figure of M0 is the consistent copy of the file; compression
and encryption are chosen by an ADR when the backup feature is built (ADR-0036).

If the commit misses them, the fallbacks are these, in this order. The owner decides on the
stored histograms. Neither is built ahead of the measurement.

1. **Projections after the commit, in a second file.** The `journal` table stays in
   `intellect.db`. A projector applies committed records to the second file and writes its
   position in the same transaction as the rows.
2. **The segment log of ADR-0004** for the journal.

Either one needs an ADR that amends ADR-0031. It would change §1, §2 and §6 of this file; the
table definitions of §3 to §3c stay.

## 3. `intellect.db`: trading tables

Rules for every table in §3, §3a, §3b and §3c:

- **Each is a projection.** The journal writer changes it only inside the transaction that
  inserts the journal record causing the change (ADR-0031 §3). No other code writes these
  tables, so they cannot disagree with the journal.
- **The projection step is pure.** It reads the record and existing rows only: no clock, no I/O,
  no random value. Replaying the journal into an empty file gives byte-identical tables
  (REQ-A-007, T-A-007).
- **A broker fact is always stored.** An execution, a position or an order id that a venue
  reports is journaled and projected as it arrived. The tables that hold broker facts
  (`executions`, `broker_positions`, `native_host_ids`) have no foreign key, and no `CHECK` or
  `UNIQUE` on a value the venue supplies. Their primary keys are the keys the engine already
  matches on: a repeated ExecKey is discarded before it is written (REQ-ACC-001), a newer
  position replaces the row of its ExposureKey, and a further host id takes the next `seq`. So
  no venue message can fail a commit.
- **An unmatched fact is EXTERNAL, never an error.** A fact that matches no known order or trade
  is stored with its attribution empty. It is handled as EXTERNAL/UNRESOLVED (REQ-A-023), and
  new entries on its ExposureKey are blocked until it is resolved (09 §6). The engine opens the
  EXTERNAL trade and allocation in the same commit; the fact's row does not depend on them. Two
  facts open no EXTERNAL trade, because their quantity is in the books already (ADR-0052, 09 §3): a correction that
  contradicts the execution it corrects, and an execution of a known order whose money cannot be booked. A
  host id that the venue reports for two orders is stored on both and then matches neither.
- **Constraints are assertions on the engine's own output only.** Every foreign key, `CHECK` and
  `UNIQUE` that remains is on a row the engine itself builds, and the trading core emits records
  in an order that satisfies them: a trade before its orders, an allocation before its lots, an
  order before its reservation. One that fails means the engine built a record wrongly. It aborts
  the commit and is handled as a journal failure (§2).
- **Columns.** `INTEGER` price and money columns are micro-dollars. `TEXT` price, money and
  percent columns are exact decimal strings, the form the UI contract uses. No column is a float
  (REQ-A-016). Ledger money carries `currency`, which is `USD` (09 §2a).
- **Money fits 64 bits.** SQLite stores a signed 64-bit integer, which holds about 9.2 trillion
  dollars in micro-dollars. The engine may calculate in a wider integer, and it checks every
  micro-dollar value against that range before it emits the record. A value that does not fit is
  refused as a defect, with its evidence (REQ-A-018). It is never truncated, wrapped or stored as
  text.

```sql
CREATE TABLE trades (
  trade_id TEXT PRIMARY KEY, book TEXT NOT NULL CHECK (book IN ('LIVE','PAPER','DRY')),
  venue TEXT NOT NULL, environment TEXT NOT NULL CHECK (environment IN ('paper','live')),
  account TEXT NOT NULL, continuation_of TEXT REFERENCES trades, origin TEXT NOT NULL, policy TEXT NOT NULL,
  strategy_id TEXT, strategy_version INTEGER, scanner_id TEXT, scanner_version INTEGER, plan_epoch INTEGER,
  decision_id TEXT, instrument TEXT NOT NULL, structure TEXT NOT NULL,
  state TEXT NOT NULL, shield TEXT, target_pct TEXT, config_version INTEGER NOT NULL,
  vix_at_entry TEXT,                       -- the VIX index at the entry decision, an exact decimal, copied from TradePlanned; NULL when the VIX had no live value then, or when the engine decided no entry (EXTERNAL)
  wealth_plan TEXT,                        -- the plan id fixed at entry (15 §4), copied from TradePlanned and never changed; NULL when the ticket chose none, or on a trade the engine did not open
  abandon_reason TEXT,                     -- the reason code why the entry was never sent; NULL in every other state, and when it was sent and ended without a fill: then its order says how
  abandon_evidence_json TEXT,              -- the evidence of that reason code (05 §5); NULL when abandon_reason is NULL
  adjustments_json TEXT,                   -- as in config_receipts, for a trade without a decision: it has no row there. NULL when nothing was adjusted, and on every trade with a decision
  opened_ts INTEGER, closed_ts INTEGER, receipt_id TEXT, last_seq INTEGER NOT NULL);

CREATE TABLE orders (
  order_id TEXT PRIMARY KEY, trade_id TEXT NOT NULL REFERENCES trades,
  exposure_key TEXT, allocation_id TEXT REFERENCES allocations,   -- both NULL on a native combo order: it acts on every leg of its spread (spread_legs)
  role TEXT NOT NULL CHECK (role IN ('ENTRY','PROTECT','EXIT','LEG','UNKNOWN')),   -- UNKNOWN: an imported order whose purpose nobody knows (ADR-0057)
  side TEXT NOT NULL, type TEXT NOT NULL, qty INTEGER NOT NULL, limit_px TEXT,
  state TEXT NOT NULL, filled_qty INTEGER NOT NULL DEFAULT 0,
  avg_px TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL,
  reject_reason TEXT,                      -- the engine's reason code for the rejection (05 §5); NULL on an order the venue did not reject
  reject_evidence_json TEXT,               -- the evidence of that reason code (05 §5), from which its text is built; NULL when reject_reason is NULL
  reject_venue_text TEXT,                  -- the venue's own words, as they arrived in OrderRejected; NULL when the venue sent none. A broker fact: no check
  wealth_plan TEXT,                        -- the trade's wealth plan, copied from OrderCreated: the plan this order's reservation counts for (30 §5); NULL when the trade has none
  mark TEXT,                               -- the reason of 13 §2 for which the order exists, as the last change of it says; NULL on an entry and on an order whose purpose nobody knows
  not_sent_reason TEXT,                    -- the reason code why the order was never released; NULL when it was
  not_sent_evidence_json TEXT,             -- the evidence of that reason code (05 §5); NULL when not_sent_reason is NULL
  unknown_cause TEXT,                      -- why nobody knew what became of the order, the last time that this was so (08 §Order); NULL when it never was
  reject_class TEXT,                       -- TEMPORARY, PERMANENT or UNCLASSIFIED (13 §3a); NULL when reject_reason is NULL
  cancel_code TEXT,                        -- the venue's code for the end of the order, as it arrived in OrderCancelled. A broker fact: no check
  cancel_text TEXT,                        -- the venue's own words for it. A broker fact: no check
  owner_reference TEXT,                    -- the broker's reference that the owner gave when the order was settled there (OrderResolvedOffPlatform)
  owner_note TEXT,                         -- the owner's note on it
  acked_ts INTEGER,                        -- the time of the first OrderAcked of the order (ADR-0057); NULL when the venue never acknowledged it
  CHECK ((exposure_key IS NULL) = (allocation_id IS NULL)));

-- The venue contract reference each order was sent with (VenueContractRef, 05 §1), copied from its
-- OrderCreated record: one row for a single-leg order, one per leg for a combo. This is the proof
-- of what was sent. contract_refs in market.db (§8) is only a cache of the current mapping.
CREATE TABLE order_contract_refs (
  order_id TEXT NOT NULL REFERENCES orders, contract_id TEXT NOT NULL,
  native_id TEXT NOT NULL, mapping_version INTEGER NOT NULL,
  series_version INTEGER,                  -- the version of the option series the order was built with (OrderContract, 05 §1)
  PRIMARY KEY (order_id, contract_id));

-- NativeOrderIdentity (05 §1a), the part the engine allocates before submit. Journaled inside the
-- order's durable record; never derived by truncating order_id. Its constraints assert the
-- engine's own allocation.
CREATE TABLE native_order_ids (
  order_id TEXT PRIMARY KEY REFERENCES orders,
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  connection TEXT NOT NULL,                 -- IBKR clientId; tastytrade: the API session
  native_order_id TEXT,                     -- IBKR int orderId from the journaled pool; NULL where the venue needs none (tastytrade)
  client_ref TEXT,                          -- IBKR orderRef token, unique per (venue, environment, account)
  UNIQUE (venue, environment, account, connection, native_order_id),
  UNIQUE (venue, environment, account, client_ref));

-- NativeOrderIdentity, the part the venue reports: its stable ids for the order, oldest first
-- (05 §1a native_host_ids). IBKR: one permId. tastytrade: its order id, then one more for every
-- replace. A broker fact: no foreign key, and no UNIQUE on the id.
CREATE TABLE native_host_ids (
  order_id TEXT NOT NULL, seq INTEGER NOT NULL,     -- seq 1 is the first id reported; the newest that can still work is the primary lookup key (05 §1a)
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_host_id TEXT NOT NULL, reported_ts_ns INTEGER NOT NULL,
  PRIMARY KEY (order_id, seq));                     -- seq is assigned by the engine, in journal order
CREATE INDEX native_host_ids_lookup ON native_host_ids (venue, environment, account, native_host_id);

-- ExecKey (05 §1): native execution IDs are unique only within one broker account (R02).
-- A broker fact: no foreign key. The primary key is the key the engine deduplicates on before it
-- writes the record (REQ-ACC-001), so a repeated report never reaches this table. One exception
-- (ADR-0054): an execution that was recorded without an order comes a second time with its order (08
-- T-FSM-243). That record completes the row, whose two times stay those of the first one. A row that has
-- its order takes no second record.
CREATE TABLE executions (
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_exec_id TEXT NOT NULL, correction_seq INTEGER NOT NULL DEFAULT 1,
  corrects_seq INTEGER,                     -- correction lineage: the correction_seq it replaces
  order_id TEXT,                            -- NULL: the execution matched no order the engine knows
  trade_id TEXT,                            -- the owning trade, or the EXTERNAL trade opened for it (REQ-A-023)
  native_contract TEXT NOT NULL,            -- the venue's own contract reference, as reported
  contract_id TEXT,                         -- NULL: the reference maps to no ContractId (delivered stock, 09 §5a)
  side TEXT NOT NULL, qty INTEGER NOT NULL,
  px TEXT,                                  -- NULL only for an outcome at expiry whose settlement price is not known yet (09 §5a)
  ts_ns INTEGER NOT NULL, venue_ts_ns INTEGER,
  expiry_outcome TEXT,                      -- WORTHLESS, CASH_SETTLED, EXERCISED or ASSIGNED (09 §5a); NULL on an execution that is no outcome at expiry
  settlement_px TEXT,                       -- the settlement price of the underlying: that of the ledger entry, before it that of the report; NULL while neither has one
  settlement_source TEXT,                   -- BROKER_REPORT or OFFICIAL_CLOSE (09 §5a); NULL while the source is not known
  PRIMARY KEY (venue, environment, account, native_exec_id, correction_seq));

CREATE TABLE lots (
  lot_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  trade_id TEXT NOT NULL,
  contract_id TEXT,                        -- NULL for a delivered stock lot (09 §5a); its key is the allocation's exposure_key
  open_exec_key TEXT NOT NULL,             -- ExecKey serialized; checked when the record is applied
  qty_open INTEGER NOT NULL,
  qty_remaining INTEGER NOT NULL,
  cost_px TEXT,                            -- NULL while the money of its execution cannot be booked (09 §3)
  opened_ts INTEGER NOT NULL);

-- Level 1: what the broker holds, per account and contract (aggregate, broker truth). A broker
-- fact: no foreign key. A position no trade owns is stored like any other.
CREATE TABLE broker_positions (
  exposure_key TEXT PRIMARY KEY,           -- venue:environment:account:ContractId (05 §1)
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_contract TEXT NOT NULL,           -- the venue's own contract reference, as reported
  contract_id TEXT,                        -- NULL: the reference maps to no ContractId (delivered stock, 09 §5a)
  broker_qty INTEGER NOT NULL, broker_avg_cost TEXT,
  after_exec_seq INTEGER,                   -- journal seq of the last execution on the key when observed (REQ-PRT-017); NULL: no execution yet (ADR-0053)
  observed_ts INTEGER NOT NULL,
  source TEXT NOT NULL CHECK (source IN ('QUERY','STREAM')),   -- the adapter's own label, not a venue value
  reconciling INTEGER NOT NULL DEFAULT 0);

-- Level 2: each trade's (or spread leg's) share of an ExposureKey (Intellect truth).
CREATE TABLE allocations (
  allocation_id TEXT PRIMARY KEY, exposure_key TEXT NOT NULL, trade_id TEXT NOT NULL REFERENCES trades,
  leg_id TEXT, structure TEXT NOT NULL, policy TEXT NOT NULL,
  open_qty INTEGER NOT NULL,             -- Σ lots.qty_remaining, signed; already net of exits
  avg_cost TEXT, protection_state TEXT NOT NULL,
  required_qty INTEGER NOT NULL,         -- = open_qty for a protected long allocation, else 0
  working_qty INTEGER NOT NULL,          -- Σ remaining qty of this allocation's live protective orders
  executable_sell_qty INTEGER NOT NULL,  -- Σ remaining over DISTINCT native sells that can still fill (ADR-0012 §1)
  target_px TEXT,                        -- the price that the target sell has to have now; NULL when none is wanted or none can be worked out
  target_mark TEXT,                      -- what decided that price (13 §2); NULL when target_px is NULL
  stop_exit TEXT,                        -- the rule whose exit stands (13 §5c): HARD_STOP, MAX_HOLD, STALE_SELL_RESCUE or LIQUIDATION_WINDOW; NULL when none does
  flatten_stands INTEGER NOT NULL DEFAULT 0,   -- 1 while the owner's flatten stands
  limit_exit_px TEXT,                    -- the price of the owner's limit exit while it stands; NULL when none does
  wait_reason TEXT,                      -- the reason code of what stands in the way of a protective order (08 T-FSM-045); NULL when nothing does
  wait_evidence_json TEXT,               -- the evidence of that reason code (05 §5); NULL when wait_reason is NULL
  failed_order_id TEXT,                  -- in SLOW_RETRY and CANNOT_PLACE the order that failed: rejected or ended by the venue, or not sent; its row says why. NULL in every other state
  next_try_ts INTEGER,                   -- in SLOW_RETRY the time of the next try, NULL while none is set (ADR-0057); NULL in every other state
  UNIQUE (exposure_key, trade_id, leg_id));

-- Quantity and risk held by live orders, so capacity and risk cannot be double-spent.
-- risk_amount is the order's risk reservation (REQ-RSK-005, 30 §5).
CREATE TABLE exposure_reservations (
  reservation_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  order_id TEXT NOT NULL REFERENCES orders, kind TEXT NOT NULL
    CHECK (kind IN ('ENTRY_BUY','PROTECT_SELL','EXIT_SELL','EXIT_BUY','LEG','UNKNOWN')),   -- EXIT_BUY: an exit whose side is buy, such as the owner's buy that closes a short (13 §5c, ADR-0060)
  qty INTEGER NOT NULL, risk_amount INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('HELD','RELEASED')));

CREATE TABLE ledger_entries (
  entry_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, book TEXT NOT NULL,
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  currency TEXT NOT NULL DEFAULT 'USD' CHECK (currency = 'USD'),
  ts_ns INTEGER NOT NULL, kind TEXT NOT NULL, trade_id TEXT,
  exec_key TEXT);                          -- ExecKey serialized (05 §1). Set on every fill, fee, fee-estimate, correction and
                                           -- settlement entry (09 §2a); NULL only on a deposit or a withdrawal

CREATE TABLE ledger_lines (
  entry_id TEXT NOT NULL REFERENCES ledger_entries, line_no INTEGER NOT NULL,
  account_code TEXT NOT NULL, debit INTEGER NOT NULL DEFAULT 0, credit INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (entry_id, line_no), CHECK (debit >= 0 AND credit >= 0 AND (debit = 0 OR credit = 0)));

-- One row per revision; a row is never updated (REQ-ACC-005, 09 §4). Revision 0 is PROVISIONAL,
-- 1 is FINAL (or VOID), 2 and above are REVISED. A trade's current receipt is its highest revision.
CREATE TABLE receipts (
  receipt_id TEXT NOT NULL, revision INTEGER NOT NULL, trade_id TEXT NOT NULL,
  status TEXT NOT NULL, gross TEXT NOT NULL, fees TEXT NOT NULL,
  fees_estimated TEXT NOT NULL,            -- the part of fees that is an estimate after the fee timeout (09 §5); '0' when none
  net TEXT NOT NULL,
  currency TEXT NOT NULL DEFAULT 'USD' CHECK (currency = 'USD'),
  return_metric TEXT NOT NULL CHECK (return_metric IN ('RETURN_ON_PREMIUM','RETURN_ON_RISK')),
  return_pct TEXT, return_denominator TEXT NOT NULL, credit_captured_pct TEXT, hold_s INTEGER, payload BLOB NOT NULL,
  PRIMARY KEY (receipt_id, revision),
  CHECK ((revision = 0 AND status = 'PROVISIONAL') OR (revision = 1 AND status IN ('FINAL','VOID'))
      OR (revision >= 2 AND status = 'REVISED')));

-- One row per spread plan (14 §2, 08 §Spread plan, REQ-SPR-002). A spread is one trade, so its id
-- is the trade_id. Built from TradePlanned, TradeStateChanged and the leg executions.
CREATE TABLE spreads (
  trade_id TEXT PRIMARY KEY REFERENCES trades,
  structure TEXT NOT NULL CHECK (structure IN ('CREDIT_SPREAD','DEBIT_SPREAD','IRON_CONDOR','STRADDLE','STRANGLE')),
  state TEXT NOT NULL,                     -- the spread plan state; trades.state of a spread trade holds the same value
  qty INTEGER NOT NULL,                    -- spread units
  width TEXT, multiplier INTEGER NOT NULL, -- width is NULL for a straddle or strangle
  max_loss INTEGER NOT NULL,               -- micro-dollars: planned from the order's net price, then fixed from the entry executions (09 §3)
  net_entry_px TEXT, net_exit_px TEXT,     -- net price per unit, signed as net_px in 14 §2; NULL until the legs have filled
  last_seq INTEGER NOT NULL);
-- One row per leg. The leg's quantity, lots and P&L are on its allocation, where every other
-- position is (§7). The net prices above are for display; P&L comes only from the leg executions
-- (REQ-SPR-006).
CREATE TABLE spread_legs (
  trade_id TEXT NOT NULL REFERENCES spreads, leg_id TEXT NOT NULL,
  allocation_id TEXT NOT NULL UNIQUE REFERENCES allocations,
  contract_id TEXT NOT NULL, side TEXT NOT NULL CHECK (side IN ('BUY','SELL')), ratio INTEGER NOT NULL,
  PRIMARY KEY (trade_id, leg_id));

CREATE TABLE shield_state (
  trade_id TEXT PRIMARY KEY, shield TEXT NOT NULL, time_stop_done_ts INTEGER, branch TEXT,
  profit_locked_ts INTEGER, soft_stop_done_ts INTEGER, extension_done_ts INTEGER,
  excursion_max TEXT, excursion_min TEXT);

-- gates_json holds the plan step too (30 §3a): plan, environment, week in use, milestone, stage capital,
-- what of it was in use, both quantities and which one decided, or the cause of an unknown stage, or
-- "plan not connected" or "no plan read".
CREATE TABLE decisions (
  decision_id TEXT PRIMARY KEY, ts_ns INTEGER NOT NULL, source TEXT NOT NULL,
  strategy_id TEXT, strategy_version INTEGER, scanner_id TEXT, scanner_version INTEGER, plan_epoch INTEGER,
  instrument TEXT NOT NULL,                -- also when no contract was chosen: decisions.list filters by it (19 §4, ADR-0053)
  contract_id TEXT, outcome TEXT NOT NULL, reason_code TEXT,
  gates_json TEXT NOT NULL, trace_json TEXT NOT NULL, book TEXT NOT NULL,
  strike_json TEXT);                       -- how the chosen strike stood at the signal (§2); NULL: no strike was chosen

-- Never a credit. By itself the engine posts only the net result of a closed trade of the environment's
-- accounts and its later corrections; opening balance, deposits, withdrawals and adjustments are owner
-- commands (REQ-WM-003, 15 §2). A book is one plan in one environment. A paper book is practice and is
-- never called real money.
CREATE TABLE wealth_postings (
  posting_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, plan_id TEXT NOT NULL,
  venue TEXT NOT NULL, environment TEXT NOT NULL CHECK (environment IN ('paper','live')),
  account TEXT NOT NULL,                                       -- with venue and environment: the account of the trade, or the one the owner's command names
  kind TEXT NOT NULL, amount INTEGER NOT NULL,
  currency TEXT NOT NULL DEFAULT 'USD' CHECK (currency = 'USD'),
  ref_trade_id TEXT, ts_ns INTEGER NOT NULL,
  structure TEXT CHECK (structure IN ('SINGLE','SPREAD')),   -- of the trade (REQ-WM-008); NULL only on an owner posting, which has no trade
  lane TEXT,                                                   -- the trade's strategy lane, or 'MANUAL' for a trade the owner entered (REQ-WM-008); NULL only on an owner posting
  CHECK (kind <> 'WITHDRAWAL' OR amount < 0),
  CHECK (kind <> 'TRADE_PNL' OR (ref_trade_id IS NOT NULL AND structure IS NOT NULL)));

-- Truth of what the config said when the trade was decided (REQ-CFG-009, REQ-CFG-010).
CREATE TABLE config_receipts (
  trade_id TEXT PRIMARY KEY REFERENCES trades, decision_id TEXT NOT NULL,
  config_version INTEGER NOT NULL, config_hash TEXT NOT NULL,
  resolved_json TEXT NOT NULL,      -- every setting that mattered, with the value in force at the entry decision and its source
  waiting_json TEXT NOT NULL,       -- [field id]: the fields whose value in config_version was still waiting then (18 §Activation)
  observed_json TEXT NOT NULL,      -- what each gate compared against it
  adjustments_json TEXT NOT NULL);  -- [{field, configured, applied, reason_code}]

-- The raw bars a trade study needs, kept so the study opens after market.db has dropped the bars (REQ-UI-054, §3c).
CREATE TABLE trade_windows (
  trade_id TEXT PRIMARY KEY REFERENCES trades, taken_ns INTEGER NOT NULL,
  instrument_bars BLOB NOT NULL,    -- 15 m raw bars of the instrument, in the form of §3c
  option_bars BLOB NOT NULL);       -- 2 m raw bars of the option contract, in the form of §3c

-- The alerts in the app, one row per alert and not per repeat (17 §1a). Built in M1. Never deleted.
CREATE TABLE alert_inbox (
  alert_id TEXT PRIMARY KEY,
  key TEXT NOT NULL,                -- the canonical key of 17 §8
  cause TEXT NOT NULL, scope TEXT NOT NULL,  -- with `key` they say when an alert is raised again and when it is another one
  severity TEXT NOT NULL, text TEXT NOT NULL,
  first_ts INTEGER NOT NULL, last_ts INTEGER NOT NULL, times INTEGER NOT NULL,
  last_event_id TEXT NOT NULL,      -- the event that raised it last
  closed_ts INTEGER, acknowledged_ts INTEGER);

-- The messages for Telegram and email. Built in M6.
CREATE TABLE alert_outbox (
  alert_id TEXT PRIMARY KEY, event_id TEXT NOT NULL, severity TEXT NOT NULL, lane TEXT NOT NULL,
  channel TEXT NOT NULL,
  recipient TEXT NOT NULL,          -- 'owner' for the owner's own destination, else the enrolled recipient (17 §4); part of the dedupe key
  template_id TEXT NOT NULL, template_version INTEGER NOT NULL,
  status TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT,
  provider_ref TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL);
```

`plan_epoch` on `trades` and `decisions` names the evaluation plan in force (§3b). It is
attribution only; nothing compares epochs (ADR-0033 §3).

**VIX at entry (ADR-0040).** The AccountAuthority writes the VIX index value of the entry decision
into `TradePlanned`, and the projection copies it to `trades.vix_at_entry`. The value is taken
only when the feed quality of the VIX is LIVE at that moment (REQ-MD-002); otherwise the field is
empty. It is never filled in later, never zero, and shown as "—" when it is empty. It is
attribution for the results by VIX bucket (28 §5) and an input to nothing.

**The venue's reject text (ADR-0040).** `OrderRejected` carries the engine's reason code with its
evidence, and the venue's own text, unchanged. The projection stores all three on the order. The text decides nothing:
the adapter takes the reason code from the venue's code and reads nothing from the text. Where the
text leaves the app, in an alert, a log or a support bundle, account numbers in it are masked and
secrets redacted as anywhere else (17 §5, REQ-SEC-003).

**From a fill to its protection (ADR-0057).** `orders.acked_ts` is the time of the first `OrderAcked` of the order. It is written
once: no later `OrderAcked`, such as the one of a change that was refused, moves it. The two figures of 28 that say how long it took from an
entry fill to the acknowledged protective sell need it. It is information and judges nothing.

**An order whose purpose nobody knows (ADR-0057).** An order with the engine's own mark and no record is imported (13 §1). Its purpose is none
of those that `role` of `orders` and `OrderCreated` know today, so both get one more value for "unknown". A page shows it in words, never as an
entry or an exit. M1-35 adds it with a migration, and writes it into the table above in the same change.

**The excursion of a trade (ADR-0057).** Each record of the shield says whether its two figures hold every price since the first fill.
`shield_state` has no column for that. A page that shows the excursion takes that word from the record, and says so when prices are missing.

**The price of the instrument at a fill (ADR-0058).** The record of a fill, `ExecutionConfirmed`, gets one more field: the last price of the instrument
that the trading core held when the report of the fill came, with that price's own time. It is missing when the feed of the instrument was
not LIVE then, and when the fill came from the broker's history. A record of an earlier payload version does not have it, and it is read as missing. It judges
nothing. No table holds it: the study of the trade reads the record. The field stands here in words, and the task that builds it
writes it into the code. Until then the page shows "—".

**Whether a broker refused the sign-in (ADR-0058).** `VenueStateChanged` to DISCONNECTED says whether the venue refused the sign-in (08 T-FSM-078). The list of
events shows that word beside the venue and the state (19 §4).

**The broker's account summary has no history (ADR-0040).** The engine keeps only the latest
summary of each account, with its time (30 §3). No table holds earlier ones, so no screen shows a
history of the account's value. The trade-results curve is built from the ledger instead
(`QUERY portfolio.growth`, 19 §4).

**What `exposure_reservations.qty` counts (ADR-0055).** It is what the account counts for the order (08 §Order), and the
account counts from the order's records alone. So the projection takes the largest quantity that these records have
named since the last one that settled the order's quantity, and not that of the newest record: a `counted_qty` of `OrderUnknown`
stands until then, also when an `OrderAcked` or a fill after it names less. An `OrderReplaced` settles the quantity, and so
does an `OrderAcked` that says that a smaller total has filled. A change counts from its `OrderReplaceRequested` on, when it
is the larger one, until it is confirmed or an `OrderAcked` says that it was refused or that none is open. An order that has
ended counts nothing, an open change included. When its end was wrong, it counts again as 08 says (T-FSM-255, T-FSM-312,
T-FSM-362, T-FSM-367), whatever a record had settled at that end: an order of 10 that ended with a total of 8 counts 10 again when it
comes back. For an order that was made larger at the broker after it had filled, that is the quantity in the
terms of its new `OrderAcked`: the one that the venue shows (ADR-0056). Only a page reads this table; the engine rebuilds its risk from the journal (30 §5).

There is no checkpoint table: a record and its rows commit together.

## 3a. `intellect.db`: configuration and install tables

These hold what the earlier design kept in separate configuration and application files. Each
is a projection like the rest: its event carries everything the row needs, so a rebuild from the
journal restores it. Columns are fixed in the first `main` migration (§10) by the spec that owns
the content.

| Table | Holds | Built from | Content defined in |
|---|---|---|---|
| `config_versions` | Every applied configuration version: number, hash, the whole body, cause, time. Never updated (REQ-CFG-003). The cause is `DEFAULTS` for version 1, which the engine writes at its first start (19 §4), `OWNER_EDIT` for an applied draft, `ROLLBACK`, `IMPORT` for the applied draft of an import, and `UPDATE` for the version the engine makes at a start when the latest one does not fit its build, whose change lines carry the reason (18 §A new build and the stored values, ADR-0047) | `ConfigVersionApplied` | 18 |
| `config_effective` | One row per field whose applied value is not yet in force: the value in force, the value waiting, the version that holds it and what it waits for. Empty when nothing waits (defined below) | `ConfigVersionApplied`, `ConfigFieldsActivated` | 18 §Activation |
| `config_audit` | Per change of a version: field, old value, new value, time, reason, what the new value waits for (nothing, `NEXT_FLAT` or `RESTART`), and whether the old value was itself still waiting | `ConfigVersionApplied` | 18 |
| `mode_state` | One row: the environment, Dry Run and the manual route of each environment, the kill switch, and the HALTED latch with every cause since the last Resume, each with its time, in their order (08 §Platform mode, ADR-0054). `QUERY mode.get` reads it (REQ-API-003) | `ModeChanged` | 16 §1 |
| `strategy_live_approvals` | Per strategy version: approval, withdrawal, or its end by another scanner version (ADR-0056), the study and reports it names, time. Append-only (REQ-RSH-006) | `StrategyLiveApproved`, its withdrawal and its end | 16 §8 |
| `owner_profile` | One row, or none before the owner is created (21 §5): the install id, when the owner was created, when the password, the recovery code and TOTP were last changed (for TOTP empty until it is switched on for the first time, ADR-0053), whether the first run has ended, and whether the set-up list is still shown. No hash and no secret, and not whether TOTP is on: that is in the owner's item of the OS keychain alone (21 §5, REQ-SEC-001) | `OwnerProfileChanged`. It records what changed and whether the recovery code was used for it, never a hash or a secret, so no old hash stays in the journal or in a backup | 21, 25 §2 |
| `linked_venues` | Per linked account: venue, environment, account, label, link state. No secret | `VenueLinked`, `VenueUnlinked` | 21, 31 |
| `update_state` | Installed version, a staged update and its verification result | `UpdateStateChanged` | 25 |
| `backups` | One row per backup: file name, time, the last journal `seq` it holds, size, checksum, cause | `BackupCompleted` | §5 |

The instrument registry is the configuration section `instruments` (11 §1): it is part of each
`config_versions` body and has no table of its own. Its starting values, the option-series
registry, the calendars, the fee schedules and the wealth plans are data files under `content/`
(REQ-SEC-004); they are not stored in a database.

**The latest version and its waiting fields (18 §Activation, ADR-0038).** There is one version
number for the whole configuration, and no number per section. The latest version is the highest
number in `config_versions`. Its values are in force, with two exceptions. A field that has a
row in the table below uses that row's `in_force` value. And the state the ModeController holds
(16 §1: the environment, Dry Run per environment, the manual route per environment) is not read
from a version: for those fields the value in force is the ModeController's state, because the
engine forces two of them at every start (16 §4a) and the mode commands change them without
making a version (18 §Activation).

```sql
-- One row per field whose applied value is not yet in force. No row: the field's value in the
-- latest version is in force, except for the state the ModeController holds (above).
-- The table is empty when nothing waits.
CREATE TABLE config_effective (
  field TEXT PRIMARY KEY,           -- the field id of the manifest, its items filled in (instrument.SPX.strike_window)
  in_force TEXT NOT NULL,           -- the value the engine uses, written as in a change line
  waiting TEXT NOT NULL,            -- the value that waits: the field's value in the latest version
  version INTEGER NOT NULL,         -- the version that set the waiting value (config_versions)
  waits_for TEXT NOT NULL CHECK (waits_for IN ('NEXT_FLAT','RESTART')));
```

Two records write it, and a rebuild replays them in journal order to the same rows (REQ-A-007):

1. **`ConfigVersionApplied`.** Each change line of the record carries the field, the old value,
   the new value, the reason, what the new value waits for (nothing, `NEXT_FLAT` or `RESTART`)
   and whether the old value was itself still waiting, that is, never took effect. A line whose
   new value waits writes the field's row: the new value as `waiting`, this version as
   `version`, and what it waits for as `waits_for`. A row the field already had keeps its
   `in_force` value; when the field had no row, `in_force` is the line's old value. A line whose
   new value does not wait deletes the field's row, if it has one. The ConfigAuthority decides
   what a value waits for when it applies the version; the projection reads it from the record
   and never from the manifest.
2. **`ConfigFieldsActivated`** (stream `config`). It lists each field whose waiting value took
   effect at that moment, with the version that holds the value. The row of each listed field
   is deleted. The engine makes this record itself, so its idempotency key is a content hash
   (05 §1): the SHA-256 of the listed fields with their versions, the fields in the order of
   their field ids. The byte form is fixed with the event's registry entry, in M1. A waiting
   value takes effect at most once, so no two records share a key.

## 3b. Scanner and strategy definitions (REQ-STU-001, REQ-STU-010, REQ-STU-011, ADR-0020, ADR-0033)

ConfigAuthority decides every lifecycle change. Each change is one journal record (stream
`config`): `DefinitionCreated`, `DefinitionDraftSaved`, `DefinitionDraftDiscarded`, `DefinitionRenamed`,
`DefinitionApplied`, `DefinitionPaused`, `DefinitionResumed`, `DefinitionArchived`, `DefinitionRestored`,
`DefinitionRefused`, `PlanActivated`. `DefinitionDraftSaved` and `DefinitionApplied` carry the
body, so every version can be rebuilt from the journal. The journal writer applies the record to
these tables in the same transaction. `DefinitionDraftDiscarded` (ADR-0053) names the draft's version. It deletes no
row: the applied version is the current one again, also after the tables are rebuilt.

```sql
-- One row per id, for ever. A row is never deleted; an id is never reused (REQ-STU-001).
CREATE TABLE definitions (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('SCANNER','STRATEGY')),
  origin TEXT NOT NULL CHECK (origin IN ('USER','TEMPLATE','IMPORT')),
  name TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('DRAFT','ACTIVE','PAUSED','ARCHIVED')),
  pause_reason TEXT,
  current_version INTEGER NOT NULL, applied_version INTEGER,   -- applied_version stays set once ever applied
  created_ts INTEGER NOT NULL, state_ts INTEGER NOT NULL, state_seq INTEGER NOT NULL,
  archived_ts INTEGER);
-- Immutable definition bodies, one per version. Never updated, never deleted (REQ-STU-011).
CREATE TABLE definition_versions (
  id TEXT NOT NULL REFERENCES definitions, version INTEGER NOT NULL,
  body_json TEXT NOT NULL, body_hash TEXT NOT NULL, catalogue_version INTEGER NOT NULL,
  cause TEXT NOT NULL CHECK (cause IN ('OWNER_EDIT','ROLLBACK','RESTORE','IMPORT','TEMPLATE')),
  derived_from INTEGER, caused_by_command TEXT,    -- set on every system-made version
  config_version INTEGER, plan_epoch INTEGER, author TEXT NOT NULL, ts_ns INTEGER NOT NULL,
  PRIMARY KEY (id, version));
-- What each version points at. Rows are immutable and are kept for every version ever written,
-- including versions whose target has since been archived.
CREATE TABLE definition_refs (
  referrer_id TEXT NOT NULL, referrer_version INTEGER NOT NULL,
  target_kind TEXT NOT NULL CHECK (target_kind IN ('SCANNER','ALERT_ROUTE','INSTRUMENT')),
  target_id TEXT NOT NULL,
  PRIMARY KEY (referrer_id, referrer_version, target_kind, target_id));
CREATE INDEX definition_refs_target ON definition_refs (target_kind, target_id);
-- Applied plans, so a restart rebuilds exactly the plan that was effective. Every epoch is kept.
CREATE TABLE evaluation_plans (
  plan_epoch INTEGER PRIMARY KEY, config_version INTEGER NOT NULL,
  plan_hash TEXT NOT NULL, caused_by_command TEXT, ts_ns INTEGER NOT NULL);
CREATE TABLE plan_members (
  plan_epoch INTEGER NOT NULL REFERENCES evaluation_plans,
  id TEXT NOT NULL REFERENCES definitions, version INTEGER NOT NULL, paused INTEGER NOT NULL,
  PRIMARY KEY (plan_epoch, id));
```

**Rules.**

- **Four states** (ADR-0033): DRAFT, ACTIVE, PAUSED, ARCHIVED. Delete in the UI means archive.
  Restore makes a new DRAFT version (`cause = RESTORE`) that must pass validation and apply again
  (REQ-STU-010).
- **Nothing is removed.** No row of these five tables is ever deleted. An archived definition
  keeps its row, every version and every reference, so a trade, a decision or a receipt can
  always show the version it used (REQ-STU-011).
- **Versions are immutable.** An `UPDATE` or `DELETE` of `definition_versions`,
  `definition_refs`, `evaluation_plans` or `plan_members` raises `ABORT`. A `DELETE` of
  `definitions` raises `ABORT`.
- `definitions.id` is never reused: creation checks the table.
- **Archiving a scanner** is refused, with the list, while the applied version of an ACTIVE or
  PAUSED strategy references it in `definition_refs` (REQ-STU-008).
- Dependency inspection reads `definition_refs` and the trading tables of §3 only
  (REQ-STU-012).
- **Runtime state is not stored.** Evaluation jobs, market-data subscriptions and cooldowns are
  derived from the active plan at every swap; nothing is registered per definition, so nothing
  can be left behind (REQ-STU-008).
- **Boot check.** Every `definitions.state` is compared with the last lifecycle event of its id
  in the journal. The journal wins: the row is corrected and the difference raises
  `studio_resurrected_definition` (REQ-STU-010, T-STU-027). Every `body_hash` is recomputed. In an update this comes before
  the tables are compared (08 §Update by hand, ADR-0056). A body that this build cannot read is set aside (12 §9.1, ADR-0056).

## 3c. Trade study windows (REQ-UI-054)

A study is **computed when it is opened** and stores nothing of its own: the Hull and moving
averages, Heikin-Ashi candles and every drawn shape are calculated from raw bars in
milliseconds each time. Raw bars come from `market.db` while it still holds them (§8).

`market.db` is a cache and is not part of the journal, so the bars that must outlive it travel
through the journal. When a trade is CLOSED_FINAL and the bars after its last fill are there, or the
session is over (ADR-0057), the MarketHub emits one
`TradeWindowCaptured` record (stream `market`) that carries **only the raw bars of the study
window**: 30 option bars and 14 instrument bars before the first fill, 20 and 8 after the last,
with volume. Until then the contract stays subscribed, after those of priority 2 (11 §3). When the session is over, what is there of the
bars after the last fill is stored. When the bars before the first fill are not there then, nothing is stored, the log says so, and the study says
that the bars are not kept. A trade that began so soon after the open that the market had fewer bars before its first fill than the window asks for is no such case: it is
stored with the bars that there were. "The session is over" means the end of the regular hours of the last session that had begun at the last fill; so a fill
with a time just behind the close waits for no other day (ADR-0058). A start does the same for each final trade without a window that ended since this was built. Its projection is the `trade_windows` row: one row, never updated. M1-57 builds this (ADR-0057); a trade that
ended before that has no window.

**How the bars are written (ADR-0054).** Each of the two rows of bars has one unit for its prices: the largest that
all of them are whole multiples of. A tick would not do, because the middle of a bid and an ask can lie between two
ticks. The first bar stands in full, and each later one as its difference from the bar before it, in numbers that
take a byte or two. The bars come back exactly as they were, and nothing is compressed beside that. With invented
bars a full window takes about 750 bytes. It stands in the journal and in the table, so a trade needs about
1.5 KB and a thousand trades about 1.5 MB. The size with real bars is measured in the milestone that builds the
study (27).

A trade older than `market.db`'s retention reads its window from `trade_windows`; a trade with
neither shows "the bars are no longer kept" and nothing is invented.

## 4. Integrity rules

A check in this table never drops the record of a venue fact. A check on a fact raises its
invariant (20) and scopes the key; the fact stays in the journal. Only a record the engine
itself built wrongly stops a commit, and that is a HALT.

| Rule | Mechanism | Requirement |
|---|---|---|
| Journal is append-only | `BEFORE UPDATE` and `BEFORE DELETE` triggers on `journal` raise `ABORT`. With `recursive_triggers = ON` (§1) they also stop an insert that would replace a row; this holds for every table below that has such triggers | REQ-A-007 |
| Ledger is append-only | `BEFORE UPDATE` and `BEFORE DELETE` triggers on `ledger_entries`, `ledger_lines`, `wealth_postings`, `receipts` raise `ABORT`. A receipt therefore changes only by a new revision row: PROVISIONAL to FINAL is revision 0 to revision 1 (09 §4) | REQ-ACC-010, REQ-ACC-005 |
| Entry balances | The AccountAuthority computes Σ debit and Σ credit before it emits the record; an unbalanced entry is never emitted and raises HALT `ledger_unbalanced_entries`. The quantity of its execution counts all the same (09 §3). The condition is healthy again once the entry is refused, because the ledger holds only entries that balance; the latch stays until the owner's Resume (ADR-0052). The journal writer repeats the check inside the transaction; a mismatch there aborts the commit (§2). The entry it refused is not replayed at the Resume; its execution counts as in 09 §3 | REQ-ACC-002 |
| One wealth posting per event | `UNIQUE(event_id)` on `wealth_postings` | REQ-WM-006 |
| Exactly-once projection | A journal row and its projection rows commit in one transaction; `UNIQUE (event_id)` on `journal` rejects a second copy | REQ-A-007 |
| Boot integrity | `PRAGMA integrity_check` on `intellect.db`, the `seq` gap check and a CRC check of the journal rows written since the newest backup. A failure is HALT `database_integrity`. A `market.db` that fails its check is set aside and refilled from the provider | T-FSM-092 |
| The log is read whole (ADR-0056) | At a start the log of `intellect.db` is compared with what SQLite reads of it ("A damaged log", below). A log that holds more is put aside before anything is written, and CRITICAL `journal.log_set_aside` says so | 26 scenario 116 |
| A key cannot be looked up (ADR-0040) | When the journal row of a command's key cannot be read (REQ-A-017), HALT `database_integrity` follows in every case and the command is not run. One exception: when the lookup itself fails, so that nobody knows whether the key was processed, a risk-reducing command (REQ-SAF-004) is judged as new, and its own bound, the attributable quantity, keeps a second run from closing more than is held. When a row with the key is found and is damaged, the command was processed before and is not run again; the answer says "not confirmed", and a new exit with a new key is judged as usual | T-A-017 |
| Integrity while running | `PRAGMA quick_check` on `intellect.db` every hour, and the full `PRAGMA integrity_check` before every backup (§5). Both run on a connection of their own that refuses every change of a table or a row (`query_only`), so the journal writer keeps committing. It is not a connection that opened the file read-only: there SQLite does not test the `CHECK` constraints. A failure is HALT `database_integrity`. The full check is not run hourly because its cost grows with the file; both costs are measured in M0 (§2a) | T-FSM-092 |
| Definition lifecycle matches the journal | The boot check of §3b; no id appears twice | REQ-STU-010, T-STU-027 |
| Historical versions never change | Triggers abort an `UPDATE` or `DELETE` of versions, refs and plans; the boot check recomputes every `body_hash` | REQ-STU-001, REQ-STU-011 |
| Rebuildability | `xtask rebuild-projections` copies the `journal` table into a new file, replays it through the same projection code and compares a hash of every table with the live file | T-A-007 |
| Allocations sum to the ledger | Per ExposureKey, Σ `allocations.open_qty` = ledger quantity; checked in every transaction that changes either. A difference raises `allocation_ledger_mismatch` (20) | REQ-A-024 |
| Broker vs allocations | Reconciliation compares `broker_positions.broker_qty` with Σ `allocations.open_qty` (including the EXTERNAL allocation); a difference sets `reconciling` | REQ-ACC-007 |
| Environment isolation | Every financial key (AccountRef, ExposureKey, ExecKey, native identities, reservations) contains venue, environment and account; a row of one environment can never join, match or deduplicate a row of the other | REQ-A-029 |
| No opposing allocations | Opposite-sign allocations on one ExposureKey are refused before the order exists (`OPPOSING_ALLOCATION_ON_CONTRACT`) | REQ-A-025 |
| No oversell | `executable_sell_qty` ≤ `open_qty` per allocation, and Σ over an ExposureKey ≤ broker long qty | REQ-PRT-015 |

**A damaged log (ADR-0056).** The newest records lie in `intellect.db-wal` until SQLite moves them into the database. When a
part of this file is damaged, SQLite reads it up to that part and drops the rest without an error, and the next write
overwrites it. So at a start, before SQLite opens the database:
- **What is compared.** The part of the log that SQLite accepts, with the whole file. The log holds more when a piece of the
  same log follows behind the place where SQLite stops, or when its head cannot be read. What an earlier log has left at
  the end of the file is no piece of it. The piece at which SQLite stops counts too when it carries the mark of this log. Damage to
  that mark in the last commit cannot be told from the end of the log; the comparison with the broker is then the only net.
- **A head of the round before (ADR-0057)** counts as damaged too. The disk can lose the write of a new head and keep the pieces behind
  it. They carry the mark that comes right after the one in the head.
- **What follows.** The log is copied to a file of its own beside the database, `intellect-log_set-aside_` with the time of its
  last write, in UTC, so that the next start knows a log it has already put aside (ADR-0057), and
  synced. It is written under a name of its own and gets this name only when it is whole and synced. A part that is found at a
  start is deleted. Then the start goes on. It is not refused, because a power cut in the middle of a commit can leave the same
  picture with no confirmed record lost, and a stop needs a running engine. A log that cannot be read at all is a failed start
  instead, HALTED with `database_integrity` (04 §6, ADR-0057). When the copy cannot be written, the start goes
  on as well, and the alert says that the rest of the log is lost. When the process is then killed before the record below, nothing
  is left that tells of it.
- **What is said.** `ModeChanged(LOG_SET_ASIDE)` with the name of the file is journaled in step 1 of the start (04 §6), once
  for each such file that no record names yet, and once at this start when the file could not be put aside; the record then says so in
  place of the name. A file that was not written whole is deleted. CRITICAL `journal.log_set_aside` follows from it (17 §3).
- **What comes before an entry (the owner decides).** The same record sets the HALTED latch with the cause `database_integrity`
  (16 §7). The start goes on, stops and exits run, and no entry is taken before the owner presses Resume. The comparison with the
  broker, as at every start (04 §6), finds the orders and positions whose records are gone. A kill switch, a halt or a lowered
  limit it cannot find. So the alert names them, and only the owner can judge it.
- The app never reads a file that was put aside whole again, and never deletes it.

## 5. Backups

- A backup is one consistent copy of `intellect.db`, taken with SQLite's own backup in one read
  transaction, so the journal writer keeps committing. It is compressed, encrypted and written to
  `backups/`.
- The full `PRAGMA integrity_check` runs first (§4). If it fails, no backup is written and the
  earlier backups are kept.
- One backup a day (`backups.daily_time`, read in `owner.timezone`), keeping the last 14
  (REQ-REL-008).
- An extra backup before every update and every migration (REQ-REL-012).
- **The copy before a migration, until backups are built (ADR-0045).** Backups are built in M2 (27). Until
  then the backup that a migration needs is one plain copy of `intellect.db` in `backups/`, made as the
  first point says, synced, and passed by `PRAGMA integrity_check`. It is plain because the
  file it copies lies plain in the same folder and holds no secret (21 §2). The two newest such copies
  are kept. They do not count in `backups.keep`, and the owner cannot choose one to restore.
- **A copy or backup made for a migration is never removed before a build that started after it has
  journaled its version** (04 §6 step 1), whatever the count of kept ones says. Its name says which schema
  it holds and which build made it.
- Encryption key held in the OS keychain.
- `market.db` is not backed up; it is refilled. Recording files are not part of these backups
  and the app never copies them: each is complete once its session ends (§9), and copying them
  is the owner's task. Losing one loses research data, never a trade, a receipt or a decision.
- **Size.** Every backup is a full copy of a file that only grows (§2), so 14 of them take about
  14 times its compressed size. No figure is assumed: the journal's growth per session and the
  size and duration of a backup are measured in M0 (§2a). Doctor shows the sizes of
  `intellect.db`, `backups/` and `recordings/` beside the free disk space, and its disk-space
  check gives the warning (REQ-REL-009).
- Restore is one action (the restore-backup command, 19): stop entries, replace `intellect.db`
  with the copy, run the boot checks (§4), reconcile venues, return to READY. What happened at the
  broker after the backup was taken is recovered by reconciliation and the execution history
  (09 §6).

## 6. Single-writer map

| File | Writer thread | Writers forbidden |
|---|---|---|
| `intellect.db` | journal writer | everything else; the authorities and Notify hand it records |
| `emergency.log` | emergency writer (§2, ADR-0041) | everything else. The replay reads the file and commits through the journal writer; the emergency writer resets it after that commit |
| `market.db` | market-store writer | everything else |
| `recordings/` files | market-store writer (the recorder runs on it) | everything else |
| `backups/` files | backup task; it reads `intellect.db` through a read-only connection | everything else |

## 7. Position model (REQ-A-024, review B06)

Changed 2026-11-13. A broker reports one aggregate position per account and contract;
Intellect manages trades. The earlier single `positions` row per ExposureKey could not hold two
trades on the same contract, or a single-leg trade and a spread leg, without losing which trade
owned what.

| Case | Broker positions | Allocations | Behaviour |
|---|---|---|---|
| Two automated trades, same contract, different targets | 1 row, qty 7 | T1 open 5, T2 open 2 | Two protective sells (5 and 2), each at its own trade's target; each closes on its own lots |
| Manual average while an automated sell works | 1 row, qty 8 | T1 (SYSTEM) 5, T2 (USER_MANAGED) 3 | T1's sell covers 5 only; T2 gets nothing automatic (REQ-PRT-013) |
| Spread short leg on a contract held long by a single-leg trade | — | — | Refused before sending (`OPPOSING_ALLOCATION_ON_CONTRACT`); the broker would net the two |
| Spread long leg and single-leg long, same contract | 1 row, qty 6 | S1 leg 1, T1 open 5 | Single-leg protection covers 5; the spread desk owns its 1 (REQ-SPR-008) |
| External fill found after reconnect | 1 row, qty 6 | T1 open 5 | Execution history explains it → posted to the owning trade; otherwise no import, because a trade holds the contract: RECONCILING, alerted, and the owner decides (09 §6, ADR-0057) |

Required tests: T-A-042 … T-A-046 (one per row).

**The owner sells at the broker while two trades are open on the contract (ADR-0041).** No record says
which trade was sold. The long of the ExposureKey falls with the execution, the key is RECONCILING, and no
allocation is reduced until the owner says which trade it was, with `positions.assign_execution` (19 §4).
Its record is `AllocationChanged`, and it changes the allocation only. When only one allocation is left
open the sale is its own; when everything is sold, both are closed (13 §1, scenario 93 of 26).

## 8. `market.db`: the bar cache

Written only by the market-store writer, from what the MarketHub hands it (REQ-A-003). Nothing
in this file is truth: losing it costs a refill, never a trade, a receipt or a decision.

```sql
-- One row per bar. A series is one contract (or underlying), one timeframe, one price basis and
-- one provider; bars of two bases or two providers are never merged (REQ-MD-004, REQ-MD-006, 11 §4).
CREATE TABLE bars (
  series_key TEXT NOT NULL,          -- ContractId for an option, InstrumentId for an underlying
  timeframe_s INTEGER NOT NULL,      -- 60, 120, 300, 600, 900, 1800, 3600, 86400
  price_basis TEXT NOT NULL CHECK (price_basis IN ('MID','TRADE','MARK')),
  provider TEXT NOT NULL CHECK (provider IN ('tastytrade','ibkr','synthetic')),
                                     -- synthetic: only in the scratch file of a run (33 §5)
  bar_ts_ns INTEGER NOT NULL,        -- the bar's open time
  open INTEGER NOT NULL, high INTEGER NOT NULL, low INTEGER NOT NULL, close INTEGER NOT NULL,
  volume INTEGER,
  origin INTEGER NOT NULL CHECK (origin IN (1,2,3)),   -- 1 snapshot, 2 vendor_hist, 3 live
  partial INTEGER NOT NULL DEFAULT 0 CHECK (partial IN (0,1)),
  PRIMARY KEY (series_key, timeframe_s, price_basis, provider, bar_ts_ns)) WITHOUT ROWID;

-- When each history run completed (REQ-MD-020). If the file is lost, the next start sees no run
-- and fills at once (REQ-MD-019).
CREATE TABLE history_runs (
  run_id INTEGER PRIMARY KEY, instrument TEXT NOT NULL, cause TEXT NOT NULL,
  provider TEXT NOT NULL, started_ts_ns INTEGER NOT NULL, completed_ts_ns INTEGER,
  contracts_planned INTEGER NOT NULL, contracts_complete INTEGER NOT NULL);

-- Cache of each venue's current native reference for a contract (05 §1). It is never the proof of
-- what was sent: the reference an order used is journaled in that order's OrderCreated record and
-- kept in order_contract_refs in intellect.db (§3). Deleting this table loses nothing.
CREATE TABLE contract_refs (
  venue TEXT NOT NULL, contract_id TEXT NOT NULL, native_id TEXT NOT NULL,
  mapping_version INTEGER NOT NULL, first_seen_ts_ns INTEGER NOT NULL, last_seen_ts_ns INTEGER NOT NULL,
  PRIMARY KEY (venue, contract_id, mapping_version));
```

- A bar replaces the stored bar of the same key only when its origin rank is equal or higher
  (REQ-MD-006).
- Retention is applied by the market-store writer. Option bars older than
  `market.option_bar_sessions` regular-hours sessions (10) are deleted (REQ-MD-007). Underlying and
  VIX bars are deleted per time frame, and only when they are older than the retention of their
  frame, which the engine computes from the condition catalogue and the figures listed in 11 §4
  (REQ-MD-025).
- A contract's history state is never stored. It is recomputed from `bars` (REQ-MD-018,
  REQ-MD-019).
- The bar cache is separate from the recordings of §9. A bar deleted here is not deleted there.

## 9. Recording files (REQ-RSH-002, REQ-MD-024, ADR-0027)

One SQLite file per session date and instrument: `recordings/<YYYYMMDD>/<INSTRUMENT>.db`, for
example `recordings/20270104/SPX.db`. The SPX file holds what the feed sent of SPX and of every
subscribed SPXW contract; the VIX has its own file. What is recorded and why is in
11 §4b; the provider terms that allow it are in 31.

```sql
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
  -- schema version, session date, instrument, provider (`synthetic` for an invented day), the 31 entry
  -- that allows the recording (none for an invented day), what the feed declared that it can supply,
  -- sampling rule, app version, samples lost
CREATE TABLE series (series_id INTEGER PRIMARY KEY, series_key TEXT NOT NULL UNIQUE);
  -- ContractId, or InstrumentId for the underlying and the VIX
CREATE TABLE feed_events (                                 -- the connection of the feed
  msg_no INTEGER PRIMARY KEY, recv_ts_ns INTEGER NOT NULL, feed_epoch INTEGER NOT NULL,
  event TEXT NOT NULL CHECK (event IN ('CONNECTED','DISCONNECTED','ALIVE','GAP')));    -- GAP: see below
CREATE TABLE chains (                                      -- what the provider lists for the session date
  msg_no INTEGER PRIMARY KEY, recv_ts_ns INTEGER NOT NULL, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE chain_contracts (
  msg_no INTEGER NOT NULL REFERENCES chains, series_id INTEGER NOT NULL REFERENCES series,
  PRIMARY KEY (msg_no, series_id)) WITHOUT ROWID;
CREATE TABLE quotes (                                      -- one row for each side that the message changed
  msg_no INTEGER NOT NULL, side TEXT NOT NULL CHECK (side IN ('BID','ASK')),
  series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  price INTEGER, size INTEGER,                             -- in micro-dollars; no price: nobody quotes the side
  source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER,    -- the provider's time (REQ-MD-014)
  PRIMARY KEY (msg_no, side)) WITHOUT ROWID;
CREATE TABLE last_prices (                                 -- the last trade, or the value of an index
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  price INTEGER NOT NULL, size INTEGER, day_volume INTEGER,         -- an index has neither size nor volume
  source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE greeks (                                      -- option contracts only
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  delta INTEGER, gamma INTEGER, theta INTEGER, vega INTEGER, iv INTEGER,   -- provider values × 1,000,000
  source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE open_interest (                               -- by itself: it never renews the age of the Greeks
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  open_interest INTEGER NOT NULL, source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE bar_sets (                                    -- earlier bars, and bars that the provider sends
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  timeframe_s INTEGER NOT NULL, price_basis TEXT NOT NULL CHECK (price_basis IN ('MID','TRADE','MARK')),
  provider TEXT NOT NULL CHECK (provider IN ('tastytrade','ibkr','synthetic')),
  from_ts_ns INTEGER NOT NULL, to_ts_ns INTEGER NOT NULL,           -- the span that the set is for
  complete INTEGER NOT NULL CHECK (complete IN (0,1)),              -- 1: all of the span is answered
  problem TEXT CHECK (problem IS NULL OR complete = 0),    -- the request failed, in the provider's words
  feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE bars (
  msg_no INTEGER NOT NULL REFERENCES bar_sets, bar_ts_ns INTEGER NOT NULL,       -- the bar's open time
  open INTEGER NOT NULL, high INTEGER NOT NULL, low INTEGER NOT NULL, close INTEGER NOT NULL,
  volume INTEGER, origin INTEGER NOT NULL CHECK (origin IN (1,2,3)),             -- as in §8
  partial INTEGER NOT NULL DEFAULT 0 CHECK (partial IN (0,1)),
  PRIMARY KEY (msg_no, bar_ts_ns)) WITHOUT ROWID;
```

Greeks, implied volatility and open interest are stored exactly as the provider sent them (never
recomputed), because strike selection reads them; a replay then sees the same inputs as the live
session did (11 §4b).

- **The place of a message (ADR-0049).** `msg_no` counts the messages of a session over all its files, and a
  replay reads them in this order. After a restart the count and the epochs go on, so nothing from before it
  looks current. An event of the connection concerns every instrument: it stands in each file, with the
  same number.
- **A quote (ADR-0049)** has a row for a side only when the message changed that side or took it away. The
  other side keeps its time and its epoch, as in the live engine (11 §3a). When the engine ends the
  subscription of a contract (11 §3), both sides are written as taken away.
- **What may be left out (ADR-0049).** The sampling rule may leave out a value only when the file gets a newer
  value of the same thing within the sampling interval: of the same side of the same quote, of the same last
  price, of the same Greeks, of the same unfinished bar. So the last value before a rest and the last state of
  each bar always stand there. Nothing else is left out.
- **The whole state (ADR-0049).** A file begins with what the engine then holds: the state of the connection,
  the listed contracts, and the quotes, last prices, Greeks and open interest, each with its own times. It
  begins when its date becomes the session date (11 §3), or later at the start of the engine.
- **A gap (ADR-0049).** The event `GAP` says that messages are missing from there until the whole state is written
  again. The recorder writes it when it is switched off, when it loses a message, and when it opens the file
  after a restart. When it goes on it writes the whole state, and then the bars by the next rule. What it lost
  is counted.
- **The bars (ADR-0049).** At every place outside a gap, a reader of the file holds the bars that the engine held
  there. So the recorder writes, when the recording of a series begins and again after each gap, every bar that the
  engine then holds and the file does not give, the unfinished one too: a complete set for each stretch of time in
  which the engine knows of no missing bar, from the oldest day that it keeps (§8) on, and each failure that came in
  the gap. A set that a provider sends later is written when it comes: an answer with the span that was asked for,
  any other bar with its own, and a request that failed as a set without bars. A bar that the engine builds from the
  rows of the file is not written: the replay builds it again.
- **A day with holes (ADR-0051).** As long as the sampling rule leaves nothing out, a reader refuses a day in which a
  number is missing, or the file of an instrument that the feed declared, and names it. A message that the recorder
  lost has no number: it stands as a `GAP`.
- Rows are only added. After the session the file is closed and never written again.
- The sampling rate and the expected file size are set from a measurement in the first live-data
  milestone (27, ADR-0027 §3); until then no figure is assumed.
- A file is written only when the provider's terms are recorded as verified in 31. Without that
  record nothing is written (REQ-MD-024).
- The files have no retention limit other than the owner's. They are the research dataset
  (32, 33) and stay outside the repository.
- They are not in the encrypted backups (§5). Keeping a copy is the owner's task; Doctor shows
  how much disk they use.

## 10. Migrations

- Forward only (REQ-REL-012). Numbered SQL files, one folder per kind of file:
  `crates/storage/migrations/main/NNNN_name.sql` for `intellect.db`,
  `crates/storage/migrations/market/NNNN_name.sql` for `market.db`,
  `crates/storage/migrations/recording/NNNN_name.sql` for recording files.
- A migration of `intellect.db` runs only after a successful backup (§5, REQ-REL-012). All migrations of
  one start are one transaction. The steps, and what happens when one fails, are in 08 §Update by hand.
- **Putting the copy back.** The database is closed so that no `-wal` or `-shm` file is left beside it. A
  second copy of the backup is written into the data directory and synced, and one rename puts it in the
  place of `intellect.db`. So the name never points at half a file, and the backup itself stays, also when
  the step fails. The second copy passes the same check as the backup (§5) before the rename.
- **When the copy may go back (ADR-0053).** Only when the journal in `intellect.db` can be read and ends at the last record of the
  copy: the same `seq` with the same `event_id`. Otherwise the file holds records that the copy lacks, or nobody can
  say that it does not. Then nothing is replaced, and 08 T-FSM-360 follows. The rule holds for the updater of M7 as
  well: its copy never goes back over newer records (ADR-0054). What it does then is written with the updater.
- Every build journals its version at its first start on a database (`UpdateStateChanged`), once the
  checks of 08 §Update by hand have passed and at its place in the order of 04 §6 step 1. The column
  of `update_state` that holds it is never renamed or removed, so an earlier build can read which build a
  newer database needs.
- An `intellect.db` whose schema version this build does not know, because a newer build made it, is
  refused before any migration. No schema and no row is changed, the engine does not start on it, and
  the start screen names the version the file needs, or says "a newer build" when it cannot read it
  (ADR-0040, ADR-0045). A `market.db` of a newer build is set aside and refilled (§4). A recording file of
  a newer build is not read, and the screen names it.
- A column that a later migration adds stands last in the file, and in §3 where it is read best. When only a
  payload can fill it, the migration reads the journal with the code of the projection, in the same transaction.
- The columns of `journal` do not change. An event's payload changes through its
  `schema_version`, and every old version stays readable.
- After a migration of a projection table, a rebuild from the journal on the new schema must
  give the same rows as the migrated table. CI checks this on the fixture journal (REQ-A-007,
  T-A-007).
- `market.db` may be dropped and created again instead of migrated.
- A new recording file is created at the newest `recording` version and names it in `meta`. A
  closed recording file is not rewritten; the replay reader reads every released version.
