# ADR-0044 — Stop, start again, and safety controls

**Status:** Accepted — owner decisions D-46 (RV-19), D-50 (CR-46), D-52 (CR-115) and D-54 (all other
rows). **The owner renewed the freeze with this record on 2026-12-24** (decision D-66).
**Writes the text of:** CR-46, CR-98, CR-99, CR-100, CR-102 (only the meaning of "flat"), CR-103, CR-104,
CR-106, CR-115 (the words that waited for "flat"), CR-155 (one sentence), CR-166, CR-190 (only the words),
CR-195 and RV-19.
**Changes the wording of three requirements:** REQ-API-007, REQ-REL-005 and REQ-UI-003. None is added or
retired.
**Amends:** ADR-0030 (the safety state during a stop, two new causes), ADR-0037 (section B, CR-46),
ADR-0038 (section B, CR-115; reading D17 on `mode.rth_restart_blackout`; its two notes on the state of
the ModeController) and ADR-0041 (the list of records `emergency.log` admits).
**Keeps unchanged:** every rule of ADR-0041 on exits and protection, the sell bounds, the HALTED latch and
its Resume, REQ-REL-004, and Go Live.

## Context

The frozen text had one row for a stop: any mode, Shutdown command, SHUTTING_DOWN. It did not say what
happens to a working entry order, to an exit that runs, or to a journal that cannot commit. An entry order
left working can fill while nothing runs, and a rung of the stop ladder left resting has nothing behind it.

CR-98 set the time limit of a stop to the longest stop ladder that 18 allows. Since ADR-0041 the ladder
repeats in rounds, so no such figure exists. The limit is now one fixed value that decides only when the
owner is asked.

## Decision

1. **One planned stop (CR-98).** Shutdown, Quit and the first half of Restart are one sequence, in 08
   §Platform mode. New exposure is refused, every entry order that can still fill is cancelled until it is
   dead, and cancels, protection and exits go on. The process ends when everything the stop waits for has
   finished. After 30 seconds the owner is asked instead: "Quit anyway" or "Keep running". Without an answer
   the app stays, and the exits go on. Quit is the tray, the app's own menu and Cmd+Q.
2. **What the confirmed list has named is accepted; what arises later is asked.** An order that the list
   showed as UNKNOWN, a broker that is down and a position without cover are not waited for. A position or a
   larger quantity that the list did not hold needs the owner's word, and when only that is missing the
   owner is asked at once. An exit that runs, a leg exposure, protection that is being placed and a
   comparison with the broker are always waited for.
3. **Restart is that stop and a new start of the whole app (CR-99),** done by the shell. The new process
   waits for the lock for at most 30 seconds. No lighter way to restart exists.
4. **The confirmation (CR-100)** has one shape, in 19 §4: the engine's list and a token for one use, bound
   to the list and never to a price; a list that only got shorter needs no new confirmation. One code,
   `STOP_NEEDS_CONFIRMATION`, replaces `RTH_RESTART_BLOCKED` and also covers a quit outside the session
   window. The list also says "awaiting settlement" and "fees not final" (CR-190). A lot that waits for
   settlement asks, as every position does (REQ-REL-004), but is not called unprotected; fees do not ask.
5. **No setting turns the confirmation off (CR-104).** `mode.rth_restart_blackout` is removed from 18.
6. **The mark and two alerts (CR-106).** The last record of a planned stop is `ModeChanged(PLANNED_STOP)`,
   in the journal or in `emergency.log`; until it is durable, decisions go on. A stop with something open
   raises `engine.stopped_with_exposure` before the end. A start that does not find the mark journals this
   as its first own record and raises `engine.unplanned_stop`, at the latest before it writes its own mark.
7. **The kill switch engages at once and asks before its release (CR-103, CR-46).** It is in the top bar of
   every page. The message that positions stay open, with Flatten All beside it, comes after engaging.
8. **Paper without a paper account (CR-166).** When first run ends so, paper Dry Run is set ON and the paper
   manual route SIM. Neither can be turned back while no paper account is READY.
9. **"Flat" is defined once (CR-102, CR-115),** in 18 §Activation. "No exposure" of the class `NEXT_FLAT`
   means it, in the scope of the field: its venue, its instrument, or the platform. On the safe side it is
   narrower than CR-102 in two points. A venue that is not linked or not enabled is out of scope only when
   the journal holds nothing open there. Simulated positions count, except where the scope is an
   environment, a linked venue or a linked account.
10. **A nearly full disk is a cause with a code (CR-195):** `DISK_SPACE_LOW`, platform scope, entries only.
    `disk_free_mb` has one tier. Its warning also goes to Telegram.
11. **Two causes are narrower (RV-19, CR-155).** An unqualified quote always refuses the entry, but makes the
    platform DEGRADED only for a contract with exposure or a pending entry. A broker that is not linked or
    not enabled raises no block, unless the journal holds something open there.
12. **The state of the ModeController has a table,** `mode_state` (10 §3a), so `QUERY mode.get` can read a
    projection (REQ-API-003). The query and the topic `mode` also carry the manual route.

## Which row answers which case

| Case during a stop | Row of 08 |
|---|---|
| An entry fills while its cancel is pending | T-FSM-035 for the order and T-FSM-043 for its protection; the platform mode does not change |
| That entry left a position the confirmed list did not hold | T-FSM-319, as soon as nothing else is unfinished |
| The ladder is between two rounds, or HELD, when 30 s pass | T-FSM-319 |
| An exit is decided while the mark is being written | T-FSM-318: the process does not end, and a new mark follows the exit |
| The journal cannot commit, the mark included, or another HALT invariant fires | T-FSM-324 |
| The kill switch is engaged | No change of mode: it is stored, and T-FSM-095 reads it after "Keep running" |
| "Keep running" after the entries were cancelled | T-FSM-321 with a latch, T-FSM-322 without one, T-FSM-323 when the state was never loaded |
| Quit while HALTED, BOOTING, REPLAYING or RECONCILING | T-FSM-100 |
| Quit while the app is locked | No change of mode: the password first, then the confirmation |
| A second Shutdown, Quit or Restart | No change of mode: the first one goes on |
| The new process of a Restart finds the lock held | T-FSM-325, and T-FSM-326 after 30 s |

T-FSM-318 and T-FSM-320 are the two ways a planned stop ends the process. T-FSM-327 to T-FSM-329 are not used.

## A. Text changed by this record

| Place | Change |
|---|---|
| 01 | REQ-API-007 (the engine's current list; no setting), REQ-REL-005 (paper without a paper account), REQ-UI-003 (every page, the kill switch) |
| 04 §7 | The row on a nearly full disk names the code and `emergency.log` |
| 05 §5 | Entries for `STOP_NEEDS_CONFIRMATION`, `CONFIRMATION_REQUIRED`, `PLATFORM_STOPPING`, `DISK_SPACE_LOW`, `VENUE_NOT_READY`; `RTH_RESTART_BLOCKED` is gone |
| 08 §Platform mode | T-FSM-091 and T-FSM-100 reworded; T-FSM-318 to T-FSM-326 new; "What the planned stop waits for"; six rows of events that change nothing |
| 10 §2, §3a | The mark, admitted to `emergency.log`; the finding of an unplanned stop; the table `mode_state` |
| 16 §4, §4a, §7 | Kill switch; paper without a paper account; SHUTTING_DOWN is DEGRADED; two causes; two narrower causes |
| 17 §3, §8 | Two alerts with their canonical keys; low disk space also by Telegram |
| 18 | Flat; the notes of the two paper fields; one field removed |
| 19 | §2: `system.restart`, `system.shutdown`, `system.answer_stop` (T-API-169), `mode.get`, `topic.mode`; §3: codes; §4: "Stop, restart and kill switch"; §5: `mode` |
| 20 | `disk_free_mb` has the tier SCOPE (all entries) |
| 25 §1, §5, §10 | Quit and Restart cite the planned stop; an update writes the mark; the two alerts |
| 26 | Scenarios 40 and 45 reworded, 99 to 102 new; T-APIREQ-007, T-REL-004, T-REL-005 and T-UI-003 new; T-SAF-001 and T-SAF-003 extended |

## B. Accepted, text not written here

Until a row's text is written and frozen, the frozen specification stands.

| Row | What waits |
|---|---|
| CR-102, second half | The environment switch, and the way out past a venue that cannot be reached. The way out for a broker that is unlinked while something is open there is settled before `venues.unlink` is built (M2) |
| CR-105 | An end that the shell cannot hold back: logging out, shutting down. Until then it is an unplanned stop, and the next start reports it. Quit from the Dock is an owner's quit under REQ-REL-004; M1 measures whether the shell can hold it back, and where it cannot, it counts as such an end |
| CR-193 | The restore. Until then a start on a restored file finds no mark and reports an unplanned stop |
| CR-190, the measurement | Task M1b-20 |

## C. Readings

| # | Question | Reading and reason |
|---|---|---|
| R1 | Everything finishes after the owner was asked. Does the app then quit by itself? | No. Only the owner's answer ends the stop, so an answer never meets an app that has just gone. The window says that everything has finished |
| R2 | CR-98 says that an UNKNOWN order and a broker that is down are "named at once and not waited for" | It holds for what the confirmed list names. What arises later the owner has not read, so it counts as unfinished: a new position or a larger quantity is asked as soon as nothing else is unfinished, everything else at the limit |
| R3 | CR-98 makes SHUTTING_DOWN a source of T-FSM-096, which leads to HALTED | A row of its own (T-FSM-324): the latch is set and the stop goes on. The mode HALTED would lose the owner's stop |
| R4 | Does a halt that is new during the stop let the app quit without a question? | No. Records that wait in memory would be lost with the process |
| R5 | Where "Keep running" leads | To RECONCILING once the state is loaded, so that a running exit is not interrupted. To BOOTING only when nothing was loaded, where no exit can run |
| R6 | Does a stop that names a simulated position need the confirmation? | Yes. REQ-REL-004 says "any position", and a simulated target ends with the engine |
| R7 | Quit before an owner exists | No question: nothing can be open, and no password could be asked. "No owner" comes from the journal and never from the keychain (CR-149) |
| R8 | A new event type for the mark or for the finding | None. `ModeChanged` already carries every change of the ModeController |
| R9 | "Turning it back" in CR-166 when the paper account is lost later | Only turning is refused. A route that is ACCOUNT stays so, and its orders are refused, never sent elsewhere (REQ-A-019) |
| R10 | When "the start has finished" (settled when the four records were joined) | One definition, in 04 §6. It waits for no quote and for no broker that cannot be reached. Two rows of 08 follow from it. A latch from before a restart leads to HALTED when the start has finished (T-FSM-230); it waited for the boot gate, which never passes without a broker, so nobody could release it. A Resume before the platform was READY once leads to RECONCILING and does not pass the boot gate by (T-FSM-097) |
| R11 | Two frozen texts disagreed on releasing the kill switch in HALTED (08, 16 §7) | Refused: 16 §7 is the one place that says what a state permits, and this answer means less exposure. The table there now also has rows for the planned stop, the sign-in, an acknowledgement and the LOAD of a session |
| R12 | Quit where no engine runs | It ends the process at once: nothing can be asked, and the page has said what to check at the broker |
| R13 | The journal is down at the planned stop, and the alert about what stayed open lives in memory only | The mark carries what stayed open, and the next start raises the alert from it (10 §2) |

## Consequences

- A stop with nothing open and outside the session window ends at once and asks nothing.
- An exit in rounds can keep the app open for as long as the owner does not answer. That is intended.
- After "Quit anyway" a working order of an exit stays at the broker with nothing behind it. The alert says
  so, and the next start takes the position up again.
- A `NEXT_FLAT` field of an instrument or of the platform also waits for an open simulated position, so
  scenario 80 and T-CFG-004 run in M1 without a linked account.
- A broker that is unlinked while the journal holds something open there keeps the platform DEGRADED and not
  flat until those records are closed. The way out is in part B, CR-102.
- A forgotten password, a dead window or an old process that does not end leaves the owner the system's own
  way to end a process. The next start reports it as an unplanned stop.
- A build from before this record wrote no mark. The first start after it reports an unplanned stop once.
- **M0 code that changes in M1.** In `desktop` the tray's Quit ends the process directly, without a
  confirmation and without a planned stop, and the app has no menu entry of its own for Quit. In `runtime`
  the shutdown waits without a limit for the last commit, so "Quit anyway" could not end a process whose
  writer hangs. In `storage` the instance lock never waits and leaves a raise request at once, which the new
  process of a Restart must not do. The mock and its generated manifest still know
  `mode.rth_restart_blackout`; they go with their screens (ADR-0028).

## Alternatives rejected

- **Quit when the limit passes.** It gives up a running exit without anybody deciding it.
- **Make the limit a setting.** It decides only when a question appears.
- **Restart the engine inside the process.** A second, lighter way to start would need its own tests and
  its own trust.
- **A question before the kill switch engages** (CR-46 as first accepted). It delays the safe direction.

## Verification

Planned: scenarios 99 to 102 of 26, one test for each new row of 08, T-SAF-001 and T-SAF-003 for the
states and causes, and T-APIREQ-007, T-REL-004, T-REL-005 and T-UI-003. Nothing has run: this record
changes text only.
