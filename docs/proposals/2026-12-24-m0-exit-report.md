# M0 — Exit report

**Task:** M0-55 · **Written:** 2026-12-24 by Claude Opus 5.6, in the place of Claude Fable 5.2, whose
task it is (D-63) · **Reviewed:** by Claude Sonnet 5.6, which did not write it: twelve points, all worked
in, and a second reading. The sentences about D-63 came after it · **Signed:** by Veera on
2026-12-24, "M0 done" (M0-56, decision D-65)

**State when it was written:** `main` at `220931e`, 59 of the 61 tasks done. This report (M0-55) and the
sign-off (M0-56) followed the same day, so all 61 are done.

## 1. For the owner

**M0 delivers what its list promised.** You can install Intellect V2 on a Mac, a Windows PC or a Linux
PC and see the approved screens on simulated data. One setting, "Backups kept", is saved by the real
Rust engine and is still there after a restart. Nothing trades, nothing connects to a broker, and there
is no real login yet.

**Everything on the list was checked. Five things were checked only partly;** section 3 names them. None
of them can cost money, because this version cannot trade.

**What you should know before you sign**

- **Fable has not read most of the code yet.** You decided not to wait for it: it reads everything once
  at the end (D-63). Until then a separate Opus session checks every change.
- **Not every change was tested on its own.** GitHub often had no Mac free, so many changes were
  accepted before GitHub had tested them on a Mac. Some early ones were tested only together with the
  changes built on top of them, on Linux and Windows too. Every change is in a later version that was
  tested on all three systems (section 4).
- **Your Mac needs much more free disk space before Intellect trades on it.** On 2026-12-24 it had about
  4 GB. The storage report has the figures.
- **The installers are for you only.** They are not signed, so macOS and Windows warn you at the first
  start. Some licence texts are missing too, which must be settled before anyone else gets one.

**What you do to sign** is in section 7. It takes a few minutes at your Mac.

## 2. Exit criteria

| Criterion (27 §2) | Proof | Result |
|---|---|---|
| Installers built and smoke-tested on the three systems (T-REL-015) | `cargo xtask release`, then `cargo xtask smoke` on the `.dmg`, `.msi`, `.deb` and `.AppImage`: job `installer`, [run 51684030509](https://github.com/veerasareddy/Intellect-V2/actions/runs/51684030509) and [run 51707423691](https://github.com/veerasareddy/Intellect-V2/actions/runs/51707423691) | Met |
| Architecture test green (T-A-014) | `xtask/src/arch.rs`, a step of `cargo xtask check` on the three systems | Met |
| Contract diff test green (T-APIREQ-008) | `crates/api/src/contract.rs` and the step `gen-contract check` on the three systems | Met |
| Commit times stored per system; the storage decision confirmed or changed by the owner | `testdata/perf/m0/`: three CI systems ([run 51691163437](https://github.com/veerasareddy/Intellect-V2/actions/runs/51691163437)) and the owner's Mac. D-62: the design stays (`2026-12-24-m0-storage-report.md`) | Met |

**The gate was tried with four planted faults** (M0-50, pull request 56, closed unmerged). CI refused
each one:

| Fault | Red run | Refused by |
|---|---|---|
| A float in `core::num` | [51695988522](https://github.com/veerasareddy/Intellect-V2/actions/runs/51695988522) | clippy |
| A dependency from `trading` to `adapters` | [51696447088](https://github.com/veerasareddy/Intellect-V2/actions/runs/51696447088) | The architecture test |
| A stale generated type | [51697791329](https://github.com/veerasareddy/Intellect-V2/actions/runs/51697791329) | The contract check |
| The simulated-data banner removed | [51699564976](https://github.com/veerasareddy/Intellect-V2/actions/runs/51699564976) | The self-check of the built app and the smoke tests of Linux and Windows |

No macOS job was red in these runs. The refusals are shown on Linux and Windows, that of the dependency
on Windows only.

## 3. The other tests of the list

**Proven for the part that M0 reaches,** on the three systems: T-G-010 (types), T-A-007 as the list
words it (rebuild), T-CFG-003 (M0 part), T-A-008, T-A-015 with T-A-038 to T-A-041, T-A-016, REQ-A-012,
T-A-018, T-API-006, 065, 066, 068 and 165, T-SEC-004 and AT-02.

**Proven in part**

| Test | What is proven | What is missing |
|---|---|---|
| T-G-011, no later work in M0 | Four crates are empty, five broker and message libraries are absent, and only the four operations and one topic exist | Trading logic in another crate would pass the test. A search finds none today |
| T-APIREQ-010, the shell and the headless binary serve the same contract | Both pass the same contract tests | No dependency test shows that the headless binary holds no business logic, because it is part of `runtime` |
| T-REL-016, a second start | It opens no database, and the hidden window is shown again | That the window comes to the front is measured nowhere. You see it in the sign-off |
| T-SEC-002, no network socket | No listening TCP and no UDP socket in the smoke test; no other origin loads in the window | The test does not see an outgoing TCP connection, and it looks at one moment of the run |
| The app shows the approved screens | The first page and its banner inside the app; every page in a browser | The other screens inside the app. You see them in the sign-off |

**A fault found on the way.** On Windows the web view at times opened a UDP socket of its own, and the
smoke test refused the app. Pull request 58 stops it: a socket on 4 of 4 fresh machines before, on 0 of
8 after. What the web view wanted with it is not known.

**Two test names changed their meaning.** 26 now uses T-A-007 for a test of M1 (a replacing insert is
refused), and asks more of T-CFG-003 (the outcome of an earlier apply is kept apart, ADR-0040 D29).
Both go to the M1 list.

## 4. Where the work departed from its rules

1. **Reviews.** Since Fable's limit ended, another Claude Opus 5.6 session that did not write the change
   has reviewed engine and UI code (D-57). Fable reads all of it in one review at the end (D-63), so M0 is
   signed without it. The storage report and this report are Fable's tasks; Opus wrote them, and another
   model read them, as D-63 now allows.
2. **Changes that were not tested on their own.** The list below names the last version of each pull
   request. Where a check is missing, GitHub had no machine or the agent cancelled the job.
   - No check passed on any system: #18, #26 and #27. Only the spec check: #17, #20 and #22.
   - No UI check on Linux and Windows: #14 to #16, #21, #23, #24 and #29 to #31.
   - No macOS check passed: #1, #10, #12 to #18, #20, #22 to #30, #32, #34, #36, #39, #41 and #42.
   - One of the macOS checks of Rust and the UI is missing: #21, #31, #33, #37, #40, #43 to #46, #51,
     #55, #58 and #59. The macOS check of the installer is missing too for #57 and #59.

   The changes #14 to #31 were built on top of each other. The Linux and Windows checks of the top one
   had passed before they were merged: #19 for #14 to #18, #25 for #20 to #24, #28 for #26, #27 and #29,
   #32 for #30 and #31. On macOS everything up to #53 is in `9bc5ce4`, whose ten checks all passed (run
   51684030509). #55 is in `0c8e6d6` (#58), whose Rust and installer checks passed on macOS; the UI is
   the same in both, and its macOS check passed on #55. #54, #57 and #59 are in `220931e`, whose Rust and
   installer checks passed on the three systems (run 51707423691). Its UI is the same as in #54, whose UI
   checks passed on the three systems. From D-53 on, the full gate on the owner's Mac stood in for a
   missing macOS check, for #26 to #29 without the browser tests. For #30 to #32 the browser tests ran
   there on the top one, 228 passed; the pull requests still say "not run locally".
3. **Two pull requests were merged after a UI check had failed.** #1 on macOS and on Windows: tests that
   depended on timing and on the path separator, corrected in #2. #13 on macOS: one property test ran
   out of time on a slow machine; #12 had raised that limit, and #13 did not contain it yet.
4. **The safety checklist (REQ-TEST-011) was not answered** in #1 to #3 and #29 to #52. On 2026-12-24 a
   separate reviewer put the 17 questions to the whole code; the findings were corrected in #55. Pull
   requests since then answer it, except #57, which changes no code and says so.
5. **Last corrections that no reviewer read again:** in M0-34, M0-35, M0-46, #49, #51, #52 and #55.
6. **`main` is not guarded on macOS.** The macOS checks are not required (D-60), which departs from M0-08
   and M0-49 as written. The rest of M0-08 holds: a direct push to `main` was tried on 2026-12-24 and
   GitHub refused it (GH006).
7. **#18 holds one merge commit too many** (`69f0538`). It changes nothing.
8. **Some tasks differ from their row:** more files, another order, or a reading the row does not state.
   D-59 lists them, under the owner's delegation.

**"Done when" lines without a record**

| Task | What is missing | How it is settled |
|---|---|---|
| M0-38, M0-40 | The approved screens inside the app, and quitting from the tray, seen on the developer's machine | The sign-off |
| M0-48 | The smoke test ran on the owner's Mac with a hidden window only, by the owner's wish | CI runs it with a real window |
| M0-51 | A written approval of the figures of the synthetic day | The sign-off (section 7) |
| M0-58 | The pointer file for Kiro was never tried in Kiro | When Kiro is next used |

## 5. Findings that stay open

| Point | Where it goes |
|---|---|
| 37 of 378 packages in the installers have no licence text, and Microsoft's `WebView2LoaderStatic.lib` is not named | Before anyone but the owner gets an installer |
| The smoke test does not see outgoing connections | M1 list |
| CI has development packages installed, so a missing dependency of the `.deb` would not show; the `.AppImage` carries libraries of the build machine | M1 list |
| The smoke test takes the Windows exit code 3010 (restart needed) for a failure, leaves its files after Ctrl-C, deletes a folder `smoke-<ending>` without asking whose it is, and on macOS could take another app's new web view for ours | M1 list |
| The export buttons may do nothing inside the app on macOS, because the shell has no download handler | M1 list; tried in the sign-off |
| A `raise.request` that cannot be written has no error of its own | M1 list |
| Damaged files: a lost row of `config_effective` puts a waiting value in force without a word, and two newest versions lost together show nothing | A decision record before M2 |
| Nine npm advisories below "critical", the level at which CI fails (21 §6) | Looked at with each update |

## 6. Handed to the M1 list

1. The owner session check comes first, before any other operation is added (ADR-0036 point 27).
2. The schema-coverage test of REQ-CFG-002 starts, with `backups.keep` as its one exception (point 28).
   Until then no test guards that nothing acts on this field.
3. Refusals that need the option-series registry arrive with its data files (point 29).
4. The mock's network guard needed no exception (point 30); nothing to hand over.
5. A failed journal commit: the journaled latch and the Resume command arrive with the safety states.
   Until then the engine refuses every later command until a restart (point 31).
6. What M0 leaves of ADR-0038: the rules for a waiting value, `ConfigFieldsActivated`, the delta
   IN_FORCE and the refusal of the mode fields.
7. The points of the storage report, §6.
8. The accepted decisions whose text is not written yet (ADR-0037 §B, ADR-0038 §B, ADR-0040 §B), each
   before the task that needs it.

## 7. The sign-off (M0-56)

On the owner's Mac:

1. On GitHub open Actions and there
   [run 51707423691](https://github.com/veerasareddy/Intellect-V2/actions/runs/51707423691).
   Download `installer-macos-arm64` at the bottom of that page, unzip it, open the `.dmg` and drag the
   app to Applications. Let it replace the older test version. GitHub deletes the download after 14 days.
2. Start it. macOS refuses the first start: choose Done, then System Settings, Privacy & Security, Open
   Anyway.
3. On the sign-in page type any name and a made-up password, never a real one. This page is still a
   stand-in and accepts anything.
4. Look through the screens. Every one shows the banner "SIMULATED DATA — NO LIVE TRADING / NO MESSAGES
   SENT".
5. In Config, System & profile, set "Backups kept" to 15. Press Review & save, then Save and apply.
6. Close the window. The app stays in the menu bar. Choose Show there.
7. Choose Quit there, start the app again and see 15.
8. Put another window in front of it and type `open -n "/Applications/Intellect V2.app"` in Terminal. This starts the
   app a second time. The first window comes forward, and no second one stays.
9. Press one export button and say whether a file arrives.

**What happened on 2026-12-24.** Times in `America/New_York`. "Seen" means read by the lead in the app's log,
its process list and a copy of its database.

| Step | Result |
|---|---|
| 1 | Done by the lead, on the owner's yes: the build of run 51707423691, its checksum compared |
| 2 | The owner started it at 21:56. Seen: one process, no error in the log |
| 3, 4 | The owner: "Yes, looks right". He had the same screens open in the browser too, so which of the two he looked at is not certain for every page |
| 5 | Seen: settings version 2 with 15, saved at 22:05 |
| 6 | Not reported |
| 7 | Seen: the app ended in order at 22:07, started three seconds later and still held 15. It was ended with the system's quit command, not with the Quit of the menu bar |
| 8 | Seen: the second start at 22:08 was refused with "already running", and one process stayed. That the window came forward was not reported |
| 9 | Not checked. The owner found the steps too hard to repeat exactly, and the lead took this one off his list. The app has no part yet that saves a download on macOS, so probably no file arrives. M1 builds and tests it |

By writing "M0 done" the owner also approves the figures of the synthetic day (M0-51,
`testdata/perf/m0-load.json`), which the storage decision D-62 already rests on.
