# M0 — Exit report

**Task:** M0-55 · **Written:** 2026-12-24 by Claude Opus 5.6, in the place of Claude Fable 5.2, whose
task it is and who is not available before 2026-12-30 · **Reviewed:** @REVIEW ·
**Signs:** Veera ("M0 done", M0-56)

**State:** `main` at @SHA. Of the 61 tasks, 59 are done. Open are this report (M0-55) and the sign-off
(M0-56).

## 1. For the owner

**M0 delivers what its list promised.** You can install Intellect V2 on a Mac, a Windows PC or a Linux
PC and see the approved screens on simulated data. One setting, "Backups kept", is saved by the real
Rust engine and is still there after a restart. Nothing trades, nothing connects to a broker, and there
is no real login yet.

**No promise is unproven. Five are proven in part,** and section 3 says what is missing. None of them
can cost money, because M0 cannot trade.

**What you should know before you sign**

- **Fable has not read most of the code yet.** You decided that it reads all of it before you sign
  (D-57). It is back on 2026-12-30.
- **GitHub often had no Mac available.** Many changes were merged without a macOS check of their own.
  All of them were later in a version whose macOS checks passed (section 4).
- **The installers are for you only.** They are not signed, so macOS and Windows warn you at the first
  start. Some licence texts are missing too, which must be settled before anyone else gets one.

**What you do to sign** is in section 7. It takes a few minutes at your Mac.

## 2. Exit criteria

| Criterion (27 §2) | Proof | Result |
|---|---|---|
| Installers built and smoke-tested on the three systems (T-REL-015) | `cargo xtask release`, then `cargo xtask smoke` on the `.dmg`, `.msi`, `.deb` and `.AppImage`: job `installer`, [run 51684030509](https://github.com/veerasareddy/Intellect-V2/actions/runs/51684030509) and @MAINRUN | Met |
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

No macOS job was red in these runs, so the refusals are shown on Linux and Windows.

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
   has reviewed engine and UI code (D-57). Fable reads all of it before the sign-off.
2. **macOS checks that did not pass on the merged version itself.** In most cases GitHub never provided
   a machine, or the agent cancelled the job to free the queue. Point 3 names the two that failed:
   - no macOS check passed: #1, #10, #12 to #18, #20, #22 to #30, #32, #34, #36, #39, #41 and #42;
   - one of the Rust and UI checks is missing: #21, #31, #33, #37, #40, #43 to #46, #51, #55 and #58.

   Everything up to #53 is contained in `9bc5ce4`, whose ten checks all passed (run 51684030509). #55
   is contained in `0c8e6d6`, whose Rust and installer checks passed on macOS; its UI is that of #55,
   whose UI check passed. From D-53 on, the full gate on the owner's Mac stood in before each merge,
   for #26 to #29 without the browser tests.
3. **Two pull requests were merged after a macOS UI check had failed.** #1: UI tests that depended on
   timing, corrected in #2. #13: one property test ran out of time on a slow machine; #12 had raised
   that limit, and #13 did not contain it yet.
4. **The safety checklist (REQ-TEST-011) was not answered** in #1 to #4 and #29 to #52. On 2026-12-24 a
   separate reviewer put the 17 questions to the whole code; the findings were corrected in #55. Pull
   requests since then answer it.
5. **Last corrections that no reviewer read again:** in M0-34, M0-35, M0-46, #49, #51, #52 and #55.
6. **`main` is not guarded on macOS.** The macOS checks are not required (D-60), which departs from M0-08
   and M0-49 as written. A direct push to `main` was never tried; the protection settings refuse it for
   administrators too.
7. **#18 holds one merge commit too many** (`69f0538`). It changes nothing.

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

On the owner's Mac, with the installer that CI built from `main`:

1. Install it and start it. macOS refuses the first start: choose Done, then System Settings, Privacy &
   Security, Open Anyway.
2. Look through the screens. Every page shows the banner "simulated data".
3. In Config set "Backups kept" to 15 and save.
4. Close the window. The app stays in the menu bar. Choose Show there.
5. Choose Quit there, start the app again and see 15.
6. Start it a second time while its window is behind another one. The first window comes forward.
7. Press one export button and say whether a file arrives.

By writing "M0 done" the owner also approves the figures of the synthetic day (M0-51,
`testdata/perf/m0-load.json`), which the storage decision D-62 already rests on.
