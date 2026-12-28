# ADR-0059 — The engine stays small: every line earns its place, and a machine checks the size

**Status:** Accepted. The owner approved it on 2026-12-27 with "Yes, add the rule" (decision D-80), which
renews the freeze for this record. Its words stand in the specification with the mark "(ADR-0059)".

**What changes for you:** nothing on a screen, in a trade or in a setting. The code is kept short and free of
what nobody needs, and at the end of each milestone you read how large it is.

## Why

The pages have a limit for files and functions since ADR-0018, and a tool refuses what is longer. The Rust
code never got one. The check of M1-114
measured it on 2026-12-27 (its figures replace those of the frozen text, ADR-0060), without tests, comments, empty lines and generated files: 41 files are above 500
lines, 9 of them above 1,000, and the longest has 1,954. 23 functions are above 80 lines. V1 became hard to change by growing without such a rule.

## Decision

1. **Every line earns its place.** Product code exists because a requirement needs it. What no requirement
   needs, what repeats something that exists and what is never used is not added, and is removed where it is found.
2. **Every test earns its place.** A test names the requirement or the fault that it proves. One that proves
   nothing, or only what another test proves already, is not added, and is removed where it is found. A test of
   orders, protection, accounting, risk or recovery is removed only when the review names the test that catches the same fault.
3. **The limit.** A Rust file holds at most 500 lines of product code and a function at most 80. Tests,
   comments, empty lines and generated files do not count.
4. **A machine checks it.** `cargo xtask check` judges the limit, on the developer's computer and on GitHub.
   Code that breaks it is refused, never only warned about.
5. **What is longer today may only shrink.** One list in `xtask` names each such file and function with its size on
   the day the check is built. No entry is added and no size is raised. An entry that fits is removed.
   A change that needs more room splits the file first.
6. **When the list ends.** The files above 1,000 lines are split before the first task of M2 whose code talks to a
   broker. The list is empty before the first live order.
7. **A split changes no behaviour.** It moves code. The tests that passed before pass after it, unchanged in what they assert.
8. **The size is reported.** Every milestone's exit report gives the lines of product code and of tests for each
   crate, beside those of the milestone before, and says why a crate grew.

## Rejected

- **A limit for the whole engine.** Nobody can name the right figure today, and it would press against tests and
  checks that guard money. The report of point 8 shows the growth instead.
- **Splitting every long file at once.** It would touch most modules while others work in them.
- **A warning.** The other rules of this kind are errors, and a warning is read once.

## What it changes in the text

01 (REQ-A-033), 02 §Testing, 20 §Review checklist (question 18), 26 §4 and §5 (T-AREQ-033), 27 (the exit report),
`CLAUDE.md` §2, §6 and §7, and the M1 task list (M1-114).
