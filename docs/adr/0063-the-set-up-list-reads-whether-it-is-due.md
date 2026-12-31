# ADR-0063 — The set-up list reads from the engine whether it is due
**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-31** (decision D-92). He chose option A
after Kiro, the orchestrator, explained the gap to him in the chat, on the condition that a model that did not write the
record approves it. The freeze of this record holds with that approval. Its words stand in the specification with the mark
"(ADR-0063)".
**What changes for you:** nothing that you see. The set-up list comes after sign-in at every start until you tick "Do not
show this again", as 25 §2 already says. What changes is who knows it: the engine says whether the list is due, and the
window only follows that answer and remembers nothing of its own.
**Changes what an order means:** no. **Changes who decides:** no; the engine keeps the one fact, and the UI decides nothing
(REQ-UI-056). **Changes durability:** no; the stored fact is the one that `owner_profile` holds today (10 §3a). **No
identity, requirement, state, transition, reason code, event, crate or setting changes.** One field joins an approved
payload: `setup_due` in the owner part of `system.status`.
**Amends:** 19 §4 (the payload of `system.status` and the bullet on the owner); 25 §2 (a pointer); the row M1-85 of the M1
task list; for the renewal, the head of 00, the register (D-92) and `CLAUDE.md` §2. **Keeps unchanged:** the body and the
answer of `owner.finish_setup`, the event `OwnerProfileChanged`, the table `owner_profile` and every other rule of 25 §2.
## The problem
25 §2 says that every start shows the set-up list after sign-in until the owner ticks "Do not show this again", that the
list is not shown while a session is played, and that it comes back with the normal start after it. `owner.finish_setup`
records the owner's choice (`show_again`), and the engine stores it in `owner_profile` with the end of the first run
(`first_run_ended`, `setup_list_shown`). No query serves it: the owner part of `system.status` is `state`, `totp` and
`earlier_install` (19 §4). To show the list at the right start, the window would have to remember for itself that the list
was dismissed. That is a second stored fact beside the engine's, and a decision taken in the UI (REQ-UI-056).
## The decision
Option A, the owner's choice of 2026-12-31 (D-92). The owner part of `system.status` gets one boolean, `setup_due`.
1. `setup_due` is true while all four hold: the owner's `state` is `PRESENT`; no session is loaded; no `owner.finish_setup`
   since the owner was created carried `"show_again": false`; and no `owner.finish_setup` has been accepted since the
   engine's last start (04 §6). Otherwise it is false.
2. So it is true from `owner.create` on, at every start, also when the app was closed half way through a first run. A
   `owner.finish_setup` makes it false for the rest of that start. With `"show_again": true` it is true again at the next
   start; with `false` it stays false.
3. The first loaded session ends the first run (25 §2) but does not dismiss the list. While the session is played the field
   is false; the normal start after it is a new start, and the field is true again unless the owner ticked "Do not show this
   again".
4. The stored part is the one fact that `owner_profile` already holds (`setup_list_shown`). That an `owner.finish_setup` was
   accepted in this start is held in the engine's memory only, and is not stored.
5. The list reads `setup_due` after sign-in: true opens the list, false opens the Dashboard. "Go to the Dashboard" sends
   `owner.finish_setup`. The UI stores nothing about the list.
## The changed words
19 §4, the payload of `system.status`. *Old:* `"owner": { "state": …, "totp": false, "earlier_install": false }`. *New:*
`"owner": { "state": …, "totp": false, "earlier_install": false, "setup_due": true }`.
19 §4, after the bullet on `state` and `earlier_install`, a new bullet: "`setup_due` says whether the set-up list of 25 §2
is shown after sign-in. It is true while the owner's `state` is `PRESENT`, no session is loaded, no `owner.finish_setup`
since the owner was created carried `"show_again": false`, and none has been accepted since the engine's last start
(04 §6); otherwise false. So an `owner.finish_setup` hides the list for the rest of that start, and with `"show_again":
true` it is shown again at the next. The page follows the field and stores nothing about the list (T-API-178,
ADR-0063)."
25 §2, the point on "Go to the Dashboard". *New,* after "also when the app was closed half way through a first run.":
"The page reads this from `setup_due` of `system.status` (19 §4, ADR-0063)."
The M1 task list, row M1-85. *New,* in the task: "…, read from the field `setup_due` of `system.status`, which this task
also adds to the engine and the contract (ADR-0063)". In the modules: `crates/runtime`, `crates/api` beside
`ui/src/app/start`. In the sources: ADR-0063 and T-API-178.
## Considered and not taken
- **B, the window remembers that the list was dismissed.** It needs no contract change, but it keeps a second stored fact
  beside `owner_profile`, the two can disagree, and the UI would decide when the
  list is shown (REQ-UI-056).
- **A field that only mirrors `setup_list_shown`.** The window would still have to remember that the list was left in this
  start, and to hide it while a session is played. Both are part of the rule of 25 §2, so the engine answers them.
## Consequences
- M1-85 builds it. The engine part (`crates/runtime`, where `system.status` is answered, and `crates/api`, the contract
  type and the generated `ui/src/contract/`) is written by the owner of those modules (`CLAUDE.md` §4); the list screen in
  `ui/src/app/start` reads the field. T-API-178 checks the field with the command; T-UI-010 and scenario 103 check the
  list.
- The record and the table are unchanged, so no migration and no projection change is needed.
