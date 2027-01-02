# ADR-0064 — Claude Opus 5.5 reviews in Fable's place while Claude Opus 5.6 is not available
**Status:** Accepted (decision D-93, the owner, 2027-01-02). **No renewal of the freeze.** `CLAUDE.md` is the rules
file (ADR-0034), not the specification. Who reviews in Fable's place was changed three times before in the register and
in `CLAUDE.md` §2 without a new freeze (D-57, D-63, D-72); this record does the same. The sentence on the freeze in §2
does not change.
**What changes for you:** nothing on a screen, in a setting or in a limit. The reviewer of engine code and UI code is
named for the days when Claude Opus 5.6 is not served on your account.
**Changes who decides, what an order means, durability, an identity, a requirement, an event, a crate or the scope:** no.
**Amends:** `CLAUDE.md` §2, one sentence; the register (D-93). **Keeps unchanged:** the table of `CLAUDE.md` §4, D-57,
D-63 and D-72 except the model they name.
## The problem
`CLAUDE.md` §2 says that where §4 names Fable as the reviewer, a separate session of Claude Opus 5.6 that did not write
the change reviews it (D-57, D-63, D-72). Since 2027-01-01 Claude Opus 5.6 is not served on the owner's account, and
Fable is still not used (D-72). The rule names a reviewer that cannot be called.
## The decision
The owner's words, in chat on 2027-01-02: "it must in steering in all times yes fable and Opus 5.6 i not abvailable but
OPUS 5.5 .. SOME HOW ADJUST BUT WE NEED TO ALWAYS FOLOW THIS GOLDEN BIBLE FOR ANY THING WE DEVLP".
1. While Claude Opus 5.6 is not served on the owner's account, the reviewer that `CLAUDE.md` names in Fable's place is a
   separate session of Claude Opus 5.5 that did not write the change. When Claude Opus 5.6 is served again, it is used.
2. Nothing else in §4 changes. Sonnet still reviews only the `api` contract types. Screens are implemented by Sonnet and
   reviewed in Fable's place, as point 1 says. What §4 gives Fable to write, Opus writes and another model reads. The one
   read of everything at the end, at the latest before the first order with real money, is done by such a session.
3. `CLAUDE.md` stays binding for every session and every step ("the golden bible"), and `.kiro/steering/` keeps pointing
   to it.
## The changed words
`CLAUDE.md` §2. *Old:* "a separate session of Claude Opus 5.6 that did not write the change reviews it". *New:* "a separate
session of Claude Opus 5.6, and while that model is not available Claude Opus 5.5 (ADR-0064, D-93), that did not write the
change reviews it".
## Departures before this decision
Before 2027-01-02 some reviews that §4 gives to Fable were done by Claude Opus 5 and by Claude Sonnet 5.5, not by the
model §2 named. They departed from §2. The departures are listed in the M1 exit report (M1-96).
