# ADR-0048 — The approval of the screens, and when each addition is proven

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-24** (decision D-68).
**Changes the wording of one requirement:** REQ-UI-049. None is added or retired.
**Amends:** ADR-0040 (its text of CR-95: REQ-UI-049, the marker in 27 §1 and the sentence under the table of 28 §1b)
and the M1 task list (one row of §2, one sentence of rule 8 in §4, the additions named in six task rows).
REQ-UI-049 now covers A18 and A19 too, which had no proof of their own before.
**Keeps unchanged:** every addition A1 to A19 with its words, every other requirement, every other entry and exit
condition of 27, the freeze of the mock (ADR-0028), and that no screen moves to the engine before the owner's marker.

## The problem

REQ-UI-049 asks that sixteen additions of 28 §1b stand in `ui/`, each with an end-to-end test, before the owner
may type `UI_PROTOTYPE_APPROVED`; and no screen moves to the Rust engine before that. On 2026-12-24 a reading of
the code and of the browser tests found that this does not hold:

- whole and tested: A1 and A12;
- absent: A2, the banner for a lost engine link;
- all others: a part of the addition or a part of its test is missing. The order trace of A8, for example, does not exist.

Some of this could be built now: the banner of A2 and many of the missing tests. The rest could not. The trace of an
order, the state of a receipt or the capital of a stage are figures of the engine; on the mock they would have to be
invented in TypeScript, which ADR-0028 forbids. And the M1 list builds nearly all of the missing parts in tasks that
wait for this very marker. CR-95 found the same circle for A13 and took A13 out of it.

## The decision

**This moves a gate.** Until now sixteen additions had to be proven before any page moved to the engine; from now on
none has to be. Most are proven by the end of M1, A9 in M4, the red `REAL ORDER` by M5, and A16 with a part of A10 in M6.

1. **The marker is what the owner can judge:** the look and the layout of the pages. It says nothing about additions.
2. **No addition is dropped.** Each is built whole and proven part by part in the milestone that moves its page to the
   engine, or in the later one that 28 §1b names for a part, and it is an exit condition of that milestone. 28 §1b names
   the milestones in a new column.
3. **The proof gets stricter.** A browser test must assert each part. That a page opens proves nothing.
4. Spreads and Wealth stay on the mock until M4 and M6. The marker does not stop the owner from changing Spreads before.

## The changed words

**REQ-UI-049.** Old words:

> Before `UI_PROTOTYPE_APPROVED`, `ui/` SHALL contain every V2 addition A1–A17 in 28 §1b except A13, verified by an end-to-end test per addition; A13, the session player and the events drawer, SHALL be built in M1 and verified by its end-to-end test before M1 is done.

New words:

> Every V2 addition of 28 §1b SHALL be built whole and verified by end-to-end tests that assert each of its parts, before the milestone that 28 §1b names for that part is done. `UI_PROTOTYPE_APPROVED` is the owner's approval of the look and the layout of the pages as they are; it SHALL NOT count as proof of an addition.

| File | Place | Old words | New words |
|---|---|---|---|
| 27 | §1, `UI_PROTOTYPE_APPROVED` | "After `ui/` passes the A1–A17 checks, A13 excepted (REQ-UI-049)" | "After he has seen the pages on simulated data. It approves their look and layout and proves no addition of 28 §1b (REQ-UI-049)" |
| 27 | §2, exit criteria of M1 to M6 | New | One condition each: the additions, or the parts of them, that 28 §1b names for that milestone |
| 26 | §3a, `R2-LIVE-DRY-MANUAL`, milestone | "M1 (UI: now)" | M1 for the route change; the live account in red and `REAL ORDER` with the first live link, M5 at the latest |
| 28 | §1b, the table | New | The column "Proven in" |
| 28 | §1b, under the table | "A1–A17, except A13, are the prototype gate of REQ-UI-049. A13 is built in M1 and is an exit condition of M1 (27, ADR-0040). A18 and A19 need the engine and arrive with their milestone (27)." | What "Proven in" means |
| M1 list | §2, rule 8 of §4, and the rows M1-70, 72, 75, 77, 80 and 82 | New | The tasks that prove each addition; a test for each part |
| `docs/ui/PAGES.md` | The row "Every page" | "built in M1 and not part of the prototype gate" | "built in M1" |

## Considered and not taken

- **Build the missing parts on the mock first.** It delays the first real screen and writes engine logic in TypeScript;
  that mock code is deleted again when its page moves.
- **Type the marker and leave the words as they are.** Then a written condition would count as met that is not.

## Consequences

- The Login page can move in round 2 of M1.
- Until its milestone ends, a page may lack a part of an addition. `docs/ui/PAGES.md` says what is missing.
- M1 cannot be signed while one of its additions lacks a part or a test.
