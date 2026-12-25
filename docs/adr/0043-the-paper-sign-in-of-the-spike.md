# ADR-0043 — The capability spike uses the owner's existing IBKR paper sign-in

**Status:** DRAFT. The direction is the owner's decision D-60 (2026-12-24). The text is not frozen:
until the owner renews the freeze with this record, reading B15 of ADR-0039 stands as it is, and no
run of the spike contacts IBKR.
**Review:** read twice by a model that did not write it; the corrections of the second reading are in its
words and have not been read again.
**Changes no requirement.**
**Amends, for the IBKR paper sign-in, its gateway and that gateway's port only:** ADR-0039 (reading B15);
the approved M1b list, §6 rule 4 and rule 6 as points 3 and 4 say, the tasks M1b-03, M1b-05 and M1b-14 (its
guard), and as point 7 says the order of M1b-16 to M1b-20 and the sentence of §8 that an order run needs a full
trading day; rule 11 of `CLAUDE.md`, which names this exception.
**Keeps unchanged:** B6 (the owner starts every run that can send an order), B14 (keychain items), B15
for tastytrade and for everything of V1 that is not named here, and every other rule of the M1b list.

## Context
B15 gives the spike a sign-in, a gateway and a port of its own. For IBKR that needs a second user with a
paper account of its own. Whether IBKR gives a second user of an individual account one was not found in
the documentation that could be read on 2026-12-24.

The reasons for B15 were put to the owner again: one trading session for each user name, orders and
positions in the account that the spike did not open, and no time gained by hurrying. The owner decided that V2
comes first, that the spike uses the existing paper sign-in, and that nothing else uses it during a run.

## Decision

1. **The sign-in.** For IBKR, the runs of the spike use the owner's existing paper user, through the
   gateway the owner has open. The owner names its port in the guard settings file, outside the
   repository. Only that port is allowed; every other port the file lists stays refused. No other user,
   and never a live account: at every connect, a reconnect included, a program ends before any other
   request unless the gateway reports exactly one account and it is the noted paper account.
2. **Nothing else uses it during a run.** The owner sees to that before a run. No agent and no program of
   the spike stops, starts or signals another program.
3. **The guard asks the operating system** whether a connection to the gateway's port exists that does
   not belong to the run's own process. It asks before the run connects, before every order that opens
   something, and at least once every two seconds during the run. If there is one, or if the answer
   cannot be had, the run does not start. During a run it opens nothing more, cancels its own working
   orders, closes what it opened, positions held for the expiry row excepted, and ends. Only the
   established connections of other clients count, not the gateway's own end. The guard looks at the
   connections of that port and at nothing else of another program. It does not see another gateway, another computer or a phone signed
   in with the same user; point 2 covers those, and a run ends when IBKR reports that it lost its session.
4. **What the spike did not open is named in no request of the spike that changes anything.** Orders and
   positions that were there before the run are listed first and last. They are never cancelled, changed
   or closed, and no request that cancels all orders is ever sent. The spike opens no contract that stands
   in the first list, as a position or with a working order, because IBKR reports one position for each contract.
   "Ends flat" (rule 6 of the list) means: what the spike opened is closed. A close is never larger than
   the spike's own remaining quantity, nor larger than the account's position less what the first list
   shows. For what an earlier run opened, the first list is the one made before that run.
   **Positions held for the expiry row** (M1b-20) are excepted from "ends flat", as rule 6 has it. Point 2
   then holds until they are closed. None is opened if the first list shows that underlying or an option
   on it, because an exercise could not be told apart. What their expiry delivers counts as the
   spike's own, also without an execution: the account's position in that underlying less what the first
   list shows, and never more than the figure of the run sheet.
5. **Client numbers.** The guard refuses every client number the settings file lists, and the number 0.
6. **The gateway's settings.** Where a run sheet asks for another read-only setting (rule 7 of the
   list), the owner changes it for the run and puts it back after it. Only the
   owner or the gateway's own daily restart restarts the gateway. A run that uses such a restart, or cuts its
   own connection, says so before it starts.
7. **The order of the runs.** So that the owner frees the gateway as seldom as possible, the runs of
   M1b-17 to M1b-20 may be made on two trading days in a row, before the notes of the first are merged.
   Every program of the group is on the reviewer's pass list before the first run. After M1b-17 a reader
   who did not write the programs goes through its captures and writes go or no-go; without a written go
   M1b-18 does not start. Each run starts only when the one before has ended as its sheet says. A run of
   the reading program with the read-only setting off belongs to M1b-16.

## Consequences
- M1b-05 needs no second user, no second gateway and no new port. It still needs the paper account
  number in its keychain item, and the owner's word on the market data of the paper session.
- The run sheets group the rows so that the owner sets time aside as seldom as possible.
- Another program can be connected for at most two seconds before the guard sees it. An order that opens
  something is checked on its own, so none goes out in that time unseen.
- Figures of the account as a whole, such as the account summary, include what was there before. A run
  sheet that measures them says so.
- The product is not touched. Which account and which user the app trades with stays as 05 §1 and 16 have it.
- If IBKR confirms a paper account for a second user, the owner may go back to B15 as it was. That needs
  no further record: this one allows the shared sign-in and does not ask for it.

## Alternatives considered
- **A second IBKR user with a paper account of its own.** The cleaner way, and the first choice until the
  owner decided. It waits for IBKR's answer.
- **Running beside another program on the same gateway with another client number.** Rejected: tests that
  cut the connection or restart the gateway would hit it, and its orders would enter the measurements.
- **Letting an agent stop another program.** Rejected: only the owner knows whether it holds a position.
- **Merging the notes of each task before the next run.** Rejected for M1b-17 to M1b-20 only: the owner
  would have to free the gateway on more days. The written go after M1b-17 keeps what that order was for.

## Verification
- `node scripts/check-spec.mjs`: see the pull request.
- The guard is shown without a venue in M1b-14 and read by the reviewer in M1b-15.
- Not tested: anything against a gateway.
