# ADR-0061 — A venue whose lookup is HISTORY_ONLY has no lookup by id
**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-28** (decision D-87). He chose answer (b)
and gave his yes through Kiro, the orchestrator, in the words "yes b.. dot is pls", on the condition that the record holds
only decision (b) and the text it needs, nothing beyond, and that a model that did not write it approves it. The freeze of
this record holds with that approval. Its words stand in the specification with the mark "(ADR-0061)".
**What changes for you:** nothing on a screen, in a setting or in a limit. On a broker that cannot find an order by its id,
an order whose state is unknown is no longer asked for by that id. Today the engine would ask, take the broker's "not
found" as an answer, and ask again without end, so an order that the broker shows working would never come back. This
would be tastytrade if M1b does not certify a client reference (05 §1a, rule 1).
**Changes what an order means:** yes, how an UNKNOWN order is settled on such a venue. **Changes who decides:** no.
**Changes durability:** no. **No identity, requirement, state, transition, reason code, event, crate or setting changes.**
**Amends:** 05 §1a (the rows `native_host_ids` and `lookup`); for the renewal, the head of 00, the register (D-87) and
`CLAUDE.md` §2. **Keeps unchanged:** every row of 08, the rules 1 to 3 of
05 §1a, 31 §4 and REQ-A-031.
## The problem
05 §1a lists `BY_HOST_ID` and `HISTORY_ONLY` as two separate capabilities, and says that the UNKNOWN protocol uses the
strongest certified lookup. It also calls the newest host id of an order "the primary lookup key", and only rule 3 (the
comparison) is written for `HISTORY_ONLY`. The crash matrix of M1-61 found the gap: after a restart, an entry that the
venue's order list shows working is ACKED again (08 T-FSM-251, T-FSM-039). The engine then asks for that one order by its
host id. The simulated `HISTORY_ONLY` venue cannot look an order up by id and answers "not found". The engine counts that
answer, the order becomes UNKNOWN(NOT_FOUND) and is asked for again without end. It fails closed, but only the owner path
can end it. The text allows two readings: (a) a `HISTORY_ONLY` venue can still find an order by its own host id, or
(b) it has no lookup by id.
## The decision
Reading (b), the owner's choice of 2026-12-28 (D-87).
1. A venue whose certified `lookup` is `HISTORY_ONLY` has no lookup by id. The engine never asks it for one order, by a
   host id or any other id.
2. The engine never counts a by-id "not found" from such a venue.
3. An UNKNOWN order there is settled only by the order sync and the execution history, under the rules that exist:
   08 T-FSM-250, T-FSM-251 and T-FSM-039, the other rows of 08 §Order, and rule 3 of 05 §1a. The engine never emulates
   the missing capability (REQ-A-031).
## The changed words
05 §1a, row `native_host_ids`. *Old:* "The newest that can still work (…) is the primary lookup key". *New:* "… is the
primary lookup key where the venue has a lookup by id (ADR-0061)".
05 §1a, row `lookup`. *New,* after "`HISTORY_ONLY` works only under the one-submit rule below.": "`HISTORY_ONLY` has no
lookup by id: the engine never asks such a venue for one order, by a host id or any other id, and counts no by-id "not
found" from it. An UNKNOWN order there is settled only by the order sync and the execution history, under the rows of 08
§Order and rule 3 below (ADR-0061)."
No row of 08 changes. Where 08 says that an order is queried by the strongest certified lookup, that lookup is on such a
venue the order sync and the execution history, as 05 §1a now says.
## Considered and not taken
- **(a) A `HISTORY_ONLY` venue can find an order by its own host id.** It would give the venue a capability that M1b has
  not certified, and the simulator would have to change to match.
## Consequences
- The task M1-61 builds it in `trading/src/account/orders.rs`, where a by-id "not found" is counted today. The simulator
  already answers as (b) reads (`adapters/src/sim.rs`), and the test
  `t_a_036_after_a_restart_an_order_that_the_list_shows_working_stays_acked` of M1-61 checks it.
