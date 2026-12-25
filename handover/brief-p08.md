# P08: Login on the engine (M1-69), the self-check that signs in (M1-87), the checks of the pages (M1-88)

Read first: `common.md` beside this file, then your rows in `docs/proposals/2026-12-24-m1-task-list.md` and what they name:
28 §1 and flow F1, 21 §5, 19 §4 "owner and session" (the table of the operations and the rules under it), 25 §4, ADR-0045
points 1 to 4, CR-153 and CR-159 in `docs/proposals/2026-12-24-first-use-register.md`, `docs/ui/README.md` and
`docs/ui/PAGES.md`. You are the one implementer of `ui/src/features/login`, `ui/src/app`, `desktop/src/self_check` and `ui/tests/a11y`.

- Copy: `<old scratch folder>/m1/p08`. Build folder: `…/m1/target-d` as `CARGO_TARGET_DIR`.
- Report, kept current from the first hour: `…/m1/p08-report.md`. Whoever goes on needs nothing else.
- The engine side is finished and in your copy (M1-01, report `…/m1/p01-report.md`): `owner.create`, `session.login`,
  `session.logout`, `owner.confirm_recovery_code`, `system.status` with the state of the owner. The page needs no other operation.
  If a field is missing, ask the lead; never invent one.
- Order: M1-69, then M1-87, then M1-88. After each: tests, break trials, the report, one message to the lead.

## Agreements that are not in the rows

**The look is the owner's.** He approved the look and the layout of every screen (D-69) and loves them. Keep the page as it is and
put the new states into the card that is there: same fields, same button, same notices, no new colours, no new layout. Only what
the rows name leaves the page: the username, and the two untrue lines of CR-153.

**M1-69**
1. The states of the card: first start (a new password, twice, with the rule for its length said before it is broken); the recovery
   code, shown once, with a plain sentence what it is for and a button that says that it was written down; sign in; a wrong password;
   the wait, counted down from what the engine says and not from the computer's clock; locked (the engine runs on: say what the
   engine reports about stops and nothing more); the engine does not answer.
2. The owner is no programmer, and later others will use it. One sentence for each state, in everyday words, that says what to do
   next. The words of a refusal come from the engine and are shown as they come.
3. A password or a recovery code never stands in a log, an error, a URL, the browser's storage or the state of a component that is no
   longer shown. The fields are emptied after every answer. Copying the recovery code is the person's own act; nothing puts it
   anywhere by itself.
4. In the plain browser without the shell the page keeps running on the mock as today; do not add logic to the mock (ADR-0028). Inside
   the app nothing of the mock may answer for the session.
5. The browser tests play recordings of the real engine (`ui/tests/replay`, `crates/runtime/tests/recordings.rs`): first start, a wrong
   password, the wait, a sign-out. No secret of the recording may be a real one, and the recorder keeps its rule that no password
   or code stands in a file: ask the lead if a scenario needs one.

5a. A sign-out ends the subscriptions of the page in the engine. So the page subscribes anew after each sign-in, also without a reload,
   and a test shows that a settings change after the second sign-in still arrives. A page where nobody clicks does not learn by itself
   that its session has ended: the next call gets `NOT_LOGGED_IN`, and any such answer brings the sign-in card.

**M1-87**
6. The self-check makes a throwaway owner in its own temporary folder, signs in like a person, and opens every page that has moved to
   the engine: today Login, the Config row "Backups kept", Updates and backups. It uses the stand-in for the keychain that M1-01
   made. It refuses the owner's folder, and it never touches the computer's own keychain or Downloads folder.
7. **You never run it on this Mac.** It opens the app's window. GitHub's installer jobs run it.

**M1-88**
8. `axe-core` is approved as a test dependency (M1 list, R1) and nothing else is. A run at 1280 pixels and at the smallest window that
   works, reference pictures, and a keyboard walk, for the pages that have moved; each later screen task adds its own. A reference
   picture is made on one system only (Linux, by GitHub), because fonts differ; say in the report how it gets there. Do not loosen a
   threshold to make it pass: a finding on an approved page is reported to the lead with its place.

## What to hand over

For each task: `npm run check`, the browser tests you touched (headless, on port 5389; port 5373 belongs to the owner), `cargo xtask
check` for M1-87, one break trial for each test, and in the report what each test proves and what did not run.
