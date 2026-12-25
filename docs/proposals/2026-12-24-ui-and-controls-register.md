# The pages, the system controls and the Config screen: change register

**Status:** ACCEPTED AS RECOMMENDED on 2026-12-24: rows CR-114 and CR-115 by the owner (decision D-52), every other row by his delegation (decision D-54) · **Written by:** Claude Fable 5.2 · **Reviewed by:** Claude Opus 5.6, read-only, three reads (§9) · **Decides:** Veera
**2026-12-24:** the owner accepted rows CR-114 and CR-115 as recommended, by the way "Before M0-21" of §7 point 4 (decision D-52). They are written down as ADR-0038, and the freeze is renewed with it (decision D-56). The text of every other row is not written, and the frozen specification stands until it is written and frozen. One sentence of CR-101 is replaced: the live manual route is reached only through Go Live (the decision sheet, part B1).
**2026-12-24, on row CR-134:** decision D-58, taken after this register, changes what the row asks for. The stage a plan has reached is an upper bound of the size of an automated entry; the risk settings size it, and a plan never raises a size (ADR-0042; the freeze is renewed with it, decision D-61). The sentence the row quotes stays wrong and still goes with the Wealth page's move in M6. The row itself is kept as it was accepted; what the page will need is in the gap table of `docs/ui/PAGES.md`.

The owner asked on 2026-12-24 whether the built pages are well connected to the specification
and what could be simpler. He added two points of his own: the Restart, Shutdown, Dry Run and
paper or live controls must be built like a production system of institutional grade, and the
Config screen, which people with no technical background will use, must be friendly, accurate
and hot reloaded on apply.

A read-only pass followed, against the specification as frozen on 2026-12-24 (ADR-0037,
decision D-51): every page was opened in the browser on the mock, and the code under `ui/` and
the record in `docs/ui/` were read against the requirements. No file was changed.

**Result.**

- **The pages hold.** `docs/ui/CONTRACT-MAP.md` maps 79 of the 87 calls the screens make to an
  operation of 19; the other eight were dropped by decision (ADR-0035). No page needs a new
  design.
- **The four system controls are the weakest part.** The specification is strict where it
  speaks (§1), but it is silent on nine points, and the built control bar is older than its
  rules (§2).
- **The Config screen is a good base and is not accurate yet.** Its layout, its words and its
  one Review & save step are right. The settings it shows are not the settings of 18, and the
  specification does not yet say how a saved change becomes a change in force (§3).
- **M0 is not held up, and two rows touch what M0 builds.** CR-114 and the storage part of
  CR-115 are cheapest to settle before tasks M0-21 and M0-29 (§7, point 4).

**How to read a row.**

- **SPEC** rows (§1, §3a, §4a): the frozen text lacks a rule, or two of its texts disagree.
  Accepting one needs a decision record and a renewed freeze. "Due before" is the task list that
  needs the text.
- **BUILD** rows (§2, §3b, §4b): the frozen text has the rule and the built screen does not
  meet it. Nothing in the specification changes. The row is added to the gap table of
  `docs/ui/PAGES.md` and is worked when the screen moves from the mock to the contract
  (ADR-0028), in the milestone named. The mock is not changed before that.
- **OWNER** marks a row that needs the owner's own answer: a choice between two ways, or a
  change to something he approved on screen. A recommendation is given. Every other row can be
  accepted as written.
- File paths without a folder are under `ui/src/features/`.

## 1. The four system controls: rules the specification lacks

What the frozen text already guarantees, and no row changes:

- Live starts in Dry Run at every start: boot, restart, update restart, crash recovery
  (REQ-DRY-001). Go Live needs the password again, and TOTP when enabled, and a typed
  confirmation that names every live account; it is refused unless the platform is READY and
  the safety state NORMAL; it is never offered in paper; it does not survive a restart
  (REQ-DRY-010, REQ-UI-051, 16 §4a).
- Turning Dry Run on asks nothing: it is the safe direction (REQ-DRY-010).
- A restart or a quit must confirm the open positions and working orders, naming what rests at
  the broker and what stops with the engine: always inside the session window, and outside it
  whenever a position or a working order exists (REQ-API-007, REQ-REL-004).
- Only the ModeController writes the environment, Dry Run, the kill switch and the safety state
  (REQ-A-005). A command pressed twice has one effect (REQ-A-017).
- HALTED survives a restart and ends only by the owner's re-authenticated Resume (REQ-SAF-002).
- After a start, the journal is checked and replayed, the brokers are reconciled and protection
  is swept before any entry is allowed (07 §6, 08, 25 §10).

Three confirmed findings of the earlier independent review bear on the same controls
(`2026-12-23-m0-review-findings.md`, decision D-46; ADR-0036 leaves their text to M1 planning).
The rows below build on them and repeat none:

- RV-12: a start ends in READY whatever the saved kill switch says, and the switch can be
  engaged only from READY. Correction: a start with the switch engaged ends in EXIT_ONLY, and
  the switch is accepted in every mode. CR-99 and CR-103 rely on it.
- RV-15: `config.apply` could change a `mode.*` field without the Go Live checks. Correction
  as accepted: it refuses any mode field. CR-114 writes it for the two fields the mode commands
  own and says why the others stay settings.
- RV-10: an exit can start only from the protection state COVERED. Correction: also while
  protection is being placed, repaired or replaced. Step 3 of CR-98 relies on it.

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-98 | **OWNER. What Shutdown does.** 19 says "Shut down cleanly", and 08 has one row: any mode, Shutdown command, SHUTTING_DOWN (T-FSM-100). No text says what the engine does there with a working entry order, with an order sent and not yet acknowledged, or with an exit that is running, or what it writes last. 25 §10 says only that engine-side protection stops with the app. An entry order left working can fill while nothing runs: a position with no target and no stop | One sequence, used by Shutdown, by Quit from the tray and by the first half of Restart. (1) New exposure is refused. Cancels, closes and the placing and repair of protection stay allowed, as in EXIT_ONLY (16 §7): an entry can still fill while its cancel is pending (T-FSM-035), and that fill gets its target. (2) Every working entry order is cancelled and the venue's confirmation is awaited, as the kill switch does (16 §4). (3) The engine waits until no order is in flight, no protection is being replaced and no exit is running. A running exit is a stop ladder or a shield exit. It runs to its end first: its state is in memory (13 §5), so a rung left resting would be a limit order with nothing behind it. A limit close the owner placed himself is a resting order of step 4 and is named in the list. (4) Orders that reduce risk and rest at the broker stay. Every open position is then either covered by a resting target or named to the owner as unprotected. (5) The alert of CR-106 is sent. (6) A last journal record marks the planned stop and is made durable; then the process ends. What cannot finish is named at once and not waited for: an order already UNKNOWN, a venue that is DOWN. If step 2 or 3 does not finish within a bound, the engine does not quit: it stays in SHUTTING_DOWN, names what is unfinished, and the owner chooses Quit anyway or Keep running. A HALT-tier invariant that fires in SHUTTING_DOWN latches as in every other mode (T-FSM-096 gains that source). Keep running does not go back to a remembered mode: the mode is derived again from the latch, the kill switch and the venues. If the journal cannot commit, the mark goes to `emergency.log`, which 04 and 10 then name among its contents, and Quit anyway stays possible. The bound is one fixed value written in 08: the longest stop ladder 18 allows, plus the cancel time M1b measures; no new setting. **The owner's choice:** entry orders are always cancelled (recommended: less exposure), or the confirmation lets him keep them working | 04, 08, 10, 13, 16, 19, 25 §10, 26 | M1 list |
| CR-99 | **What Restart is.** 19: "Restart the engine (RTH blackout unless confirmed)", owned by an "engine supervisor". 04 §3 lists a supervisor in the wiring of `runtime`, which is inside the process a restart would end. The engine runs inside the app (ADR-0025), and nothing says whether Restart ends the process or rebuilds the engine inside it | Restart is the planned stop of CR-98 followed by a new start of the whole app, done by the desktop shell. One way to stop and one way to start, the same a quit and a cold start use, so no second, lighter path exists to test or to trust. Every start rule then applies: integrity check, replay, reconciliation, the protection sweep before READY, live in Dry Run. The owner signs in again, because the session lives in the process (21 §5). The window shows the start stage from the `system` topic. Before READY the screen disables only what 16 §7 refuses in that state: sign-in, Resume, exits, cancels, turning Dry Run on, engaging the kill switch and Shutdown stay available, so a start that ends HALTED, or that waits for one broker, never locks the owner out of the other. If the app does not come back, the state is that of a quit. The instance lock is held for the life of the process, and an ordinary second start that finds it leaves a request file and exits (21 §3). The shell therefore marks the process it starts for a restart: that one waits a bounded time for the lock, and says so and exits if it cannot take it | 04, 19, 21 §3, 25, 26 | M1 list |
| CR-100 | **The confirmation has no shape.** REQ-API-007 and REQ-REL-004 ask for a confirmation "naming what rests at the broker and what stops with the engine". 19 gives `system.restart` and `system.shutdown` one table line each and no fields. Nothing says where the screen gets that list, or how the engine knows the owner confirmed the list as it is now. The code `RTH_RESTART_BLOCKED` covers the session window; a quit outside it with a position open has no code. `mode.set_environment` and `mode.set_kill_switch` have no fields written either. A command needs an open session (21 §5), so Quit from the tray while the app is locked has no path | For Restart and Shutdown: a first call without confirmation is refused, and the refusal's evidence carries the engine's list and a token for that state. The list names each position with where its protection runs (resting at the broker, or in the engine and stopping with it; a simulated target stops with the engine too), each working order, each order in flight or UNKNOWN, and each venue that is down. The token is bound to positions, quantities, orders and where protection runs, never to prices. The second call carries the token and a new idempotency key (REQ-A-017); if the state changed, it is refused again with the new list. One reason code serves both cases, with the session-window fact in its evidence. The environment switch and the release of the kill switch take a plain `confirm`, as `SWITCH_CONFLICT` does today. The fields of the four commands are written in 19. Quit from the tray on a locked app asks for the password first and then shows the same confirmation. The screen shows the engine's list and adds nothing of its own (REQ-UI-056) | 19, 21 §5, REQ-API-007 (the name of the code), 26 | M1 list |
| CR-101 | **OWNER. Back to real orders without the password: two ways.** (a) Go Live lasts "until the next engine start, or until the owner turns Dry Run ON" (16 §4a). The environment switch asks for an "explicit confirmation for live" (16 §5) and is not among the re-authenticated commands (21 §5). After one Go Live, a switch to paper and back to live resumes real automated entries on one click, possibly hours later. (b) 19 has `mode.set_dry_run` with `"environment": "live", "enabled": false, "confirm": true`, which needs the confirmation only (REQ-DRY-002) and is not in the list of 21 §5. After Go Live, once Dry Run is on again (turned on by the owner, or by `auto_dry_run_after_live_trade`), that command brings real orders back with one confirmation | Real automated orders have one door, `mode.go_live`, with the password and the typed account names. Every switch into live, at the moment it takes effect, lands in the start-safe state: live Auto Dry Run ON and the live manual route SIM, journaled like a start. In live, `mode.set_dry_run` can only turn Dry Run ON; turning it off there is refused and names Go Live. In paper it works both ways, as today. The Go Live button then shows whenever live Auto Dry Run is ON, and not only "because it just started" (REQ-UI-051): otherwise a restart would be the only way back after the owner, or `auto_dry_run_after_live_trade`, turned Dry Run on. The live manual route keeps its own rule: ACCOUNT needs the password, through Go Live or through a settings change (21 §5, REQ-DRY-009). The second half of REQ-DRY-002 and the condition of REQ-UI-051 are reworded. The alternative keeps all three commands and asks for the password on each: three ways to real automated orders to test and to trust, and not recommended | REQ-DRY-001, REQ-DRY-002, REQ-UI-051, 16 §2 (DRY-2), §4a and §5, 08, 19 §3 and §4, 21 §5, 26 | M1 list; the environment switch with CR-86 |
| CR-102 | **OWNER. Switching with a position open: two texts disagree.** 16 §5 lets the environment change while positions are open ("Open positions in the old environment keep their protection") and forbids only working entry orders. 18 gives `mode.environment` the class NEXT_FLAT, "when no exposure". Neither says what counts | The stricter reading: the environment changes only when the environment being left is **flat**. Flat is defined once, here, and CR-115 and CR-116 use it: no open position of any origin (an imported position the owner has not assigned counts), no working order, no order UNKNOWN, no late-fill watch, and every venue in scope connected and reconciled with no open mismatch. What the engine cannot see is not flat. Simulated positions of the Dry Run book do not count; DRY-4 marks them on Analytics, Spreads and Trade Story, and the text says how Positions shows them. A venue that is not linked or not enabled is out of scope. Exposure in the environment being entered never blocks the switch towards it. One way out is kept, so that a venue which never comes back cannot hold the owner: for the environment switch, and for a venue's own paper or live setting (`venue.{venue}.environment`), the owner may confirm past a venue that cannot be reached. The confirmation names the venue, when it was last seen and what the journal holds for it. If the journal holds exposure there, this is allowed for a paper venue only; the records stay open and are reconciled when the venue returns. With live exposure in the journal it stays refused: live with Dry Run on is the safe place to wait. The pill in the top bar then describes every real position the engine manages, and no screen shows two environments at once. 16 §5 is corrected. 16 §4a does not say whether a linked live account stays connected and watched while the platform is in paper; the text of this row says it. If the owner prefers the reading of 16 §5, 18 is corrected instead, and every list of positions marks the environment of each row | 16 §4a and §5, 18, 26 | M2 list, with CR-86 |
| CR-103 | **OWNER. The kill switch.** One command engages and releases it (`mode.set_kill_switch`). The frozen text asks for no confirmation in either direction, and REQ-UI-003 does not put the control in the top bar. The accepted row CR-46 (decision D-50; ADR-0037 section B, text not written yet) keeps a question before engaging: "The confirm dialog says that positions stay open and offers Flatten All beside it". The built Dashboard asks before engaging and before releasing (`dashboard/command/VerdictCard.tsx`:16-17), and no other page has the control. Engaging is the safe direction; releasing lets entries start again, real ones in live after Go Live | **This would replace part of CR-46, which the owner accepted on 2026-12-24.** Engaging acts at once, with no question, as turning Dry Run on does; the message of CR-46 (positions stay open, with Flatten All beside it) is shown right after engaging instead of before. Releasing asks one confirmation that says what starts again: the environment, the Auto chip and the number of active strategies, from the engine. No password on release: in live, real orders already needed Go Live in this session. The control sits in the top bar of every page, which adds it to REQ-UI-003. The other way keeps CR-46 as accepted, with the question before engaging, and adds the confirmation on release and the place in the top bar. The stricter alternative on release is a password in live with Dry Run off | REQ-UI-003, 16 §4, 19, 28, the text of CR-46 | M1 list |
| CR-104 | **The restart protection has an off switch.** `mode.rth_restart_blackout` (18: default true, HOT) turns the rule of REQ-API-007 off. Its change is not among those that need the password (21 §5), and the mock describes it as "Refuse to restart or update the engine during trading hours", which is not what REQ-API-007 says | The setting is retired. The confirmation costs one deliberate step and is always asked. A safety step that a setting can remove is not one | 18, REQ-API-007, docs/ui | M1 list |
| CR-105 | **The computer shuts down or the owner logs out.** 25 §10 covers sleep (`system.sleep_imminent`) and quitting the app, and says that a machine that "sleeps, shuts down, loses power or loses its network cannot run" engine-side protection. The Doctor (25 §9) fails on "slept or lost power during a session with open exposure". Both speak after the fact. No text says what the engine does in the time the operating system gives it when the system shuts down, restarts or logs the owner out | The app treats the system's request to end as a request to stop. Where the operating system lets an app hold the shutdown and say why, the app holds it and shows the confirmation of CR-100. Where it does not, or when the time runs out, the engine runs the planned stop of CR-98 as far as it gets, after raising the alert of CR-106. What each of the three systems allows is measured on the release targets and written into 25; it is not assumed | 25 §10, 17 | With CR-41 (sleep), which is open |
| CR-106 | **A stop is not reported.** 17 has `mode.started_safe` for a start with a live account. No alert says that the engine stopped while a position was open, and none says that it started after a stop nobody asked for: a crash, a kill, a power cut. No journal record marks a planned stop, so a start cannot tell the two apart | One record and two alerts. The last record of CR-98 marks a planned stop. A planned stop with a position or a working order raises a CRITICAL alert before the process ends: which positions now rely on their resting target only. A start that finds the mark neither in the journal nor in `emergency.log` raises an alert after the protection sweep: the time of the last record ("no record since", which is the most the journal can say) and each position that had no engine-side stop since then. It is CRITICAL when a position or a working order existed and WARNING when nothing was open. Two starts are exempt by their cause: the first start on an empty data directory, and the first start after a restore, whose backup was taken while the engine ran. A restored database cannot know that it was restored, so the restore leaves a marker beside it, outside `intellect.db`, which that start reads and removes. The Dashboard shows the alert until it is acknowledged. The keys are added to 17 §8 | 17 §3 and §8, 10, 08, 25, 26 | M1 list |

Looked at and left as it is: the lock screen has no kill switch (a command needs an open
session, 21 §5; no control should work for someone who is not the owner); a double press
(REQ-A-017); Dry Run on without a question; Go Live refused while the platform is unhealthy;
closing the window, which hides it and stops nothing (REQ-REL-004).

## 2. The control bar as built

The bar was built for the mock before the screen was held to the rules listed at the head of §1. Every row is BUILD.

| Id | Finding | What the frozen text asks | Requirement | Milestone |
|---|---|---|---|---|
| CR-107 | **Go Live is two clicks.** "Switch to LIVE mode?", then "Confirm again" (`dashboard/useControls.ts`:25-30, `dashboard/logic/controlLabels.ts`). No password and no account is named | The dialog of REQ-DRY-010: the password (and TOTP when enabled), every live account listed and typed, the choice of manual route. The bar changes only when the engine's event says so | REQ-DRY-010, REQ-UI-051 | M1, with the top bar, so it is tested on the simulator long before a live account is linked |
| CR-108 | **Restart asks nothing and Shutdown names nothing.** Restart calls the engine on the first click (`dashboard/panels/ControlBar.tsx`:73) and the screen has no confirmation to give. The mock engine does refuse an unconfirmed restart inside trading hours (`ui/src/engine/engine.ts`:405); the screen does not read the answer and goes on to "Services stopped" (`dashboard/useRestart.ts`:55-63). The mock holds three positions and two working orders. Shutdown asks "Shutdown the system? All services will stop." (`ControlBar.tsx`:59) | The confirmation of CR-100 for both, with the engine's list | REQ-API-007, REQ-REL-004 | M1, with the top bar |
| CR-109 | **"Dry Run off" is shown as "live".** With Dry Run off the bar shows the red live badge, and with Dry Run on it offers Go Live, whatever the environment (`ControlBar.tsx`:32-44 reads `dry_run` only). In paper that is wrong twice: 16 §6 asks for `AUTO: PAPER ORDERS`, and REQ-UI-051 says Go Live is never offered in paper. The manual route badge of 16 §6 is not in the bar | The three parts of 16 §6: the environment pill, the Auto chip, the manual route badge. Go Live in live only | REQ-UI-003, REQ-UI-050, REQ-UI-051 | M1, with the top bar |
| CR-110 | **A refused control command shows nothing.** The answers of the Dry Run and Shutdown calls are dropped (`dashboard/useControls.ts`:21-28) | Each control shows the refusal with its reason code and message, and shows a new state only when the engine's event carries it | 01 (S4), `CLAUDE.md` §6 rule 7 | M1, with the top bar |
| CR-111 | **An unknown environment reads PAPER.** `dashboard/logic/format.ts`:34-35 returns PAPER when the value is missing. Wealth, Positions, Portfolio, Spreads and Analytics each have their own copy of the label, and each shows PAPER for anything that does not start with "live" | Unknown is shown as unknown, in the warn tone, and no order or mode control is enabled until the engine has said which environment it is in. One label function | REQ-UI-042 | M1, with the top bar |
| CR-112 | **No top bar.** REQ-UI-003 and REQ-UI-004 put the environment, Dry Run, the engine link, alerts, the clock and the session controls once in a global top bar; REQ-UI-058 adds the safety state with Resume. The shell renders the banner, the sidebar and the page (`ui/src/app/App.tsx`:45-54). The controls exist on the Dashboard only. Every page repeats the brand, an environment pill and a row of five page links beside the sidebar | One bar in the shell, on every page: pill, Auto chip, manual route, safety state, engine link, kill switch (CR-103), Dry Run and Go Live, alerts, clock, Restart, Shutdown, Sign out. A page header keeps its title and its own chips, and loses the brand, the pill and the page links. **The owner is told because the pages are his:** this takes those three things out of headers he approved and moves the controls off the Dashboard's own bar. REQ-UI-004 asks for it | REQ-UI-003, REQ-UI-004, REQ-UI-058 | M1 |
| CR-113 | **No "engine link lost" banner.** No page has it. The Positions buttons are disabled only while a command is in flight (`positions/parts/Hero.tsx`:21-22, `positions/parts/PositionRowView.tsx`:56-57) | The banner in the shell with the time since data froze, saying that it is the engine link and not the broker; every command control is disabled while it shows | REQ-UI-007 | M1 |

Sign-in still picks paper or live by a TWS port and names Tradier and DXFeed
(`login/EnvironmentPicker.tsx`, `login/LoginPage.tsx`). That is recorded (`docs/ui/PAGES.md`, row Login), and the
accepted rows CR-48, CR-49 and CR-86 hold the rule.

## 3. The Config screen

What is right today and stays: sections under Connect, Trading and System; a plain name and one
line of explanation for each setting; its limits, its default and "Takes effect"; settings that
repeat per shield or instrument as one table; search; one Review & save; history with restore;
export and import; and three chips that tell saved, in force and open-trade versions apart.

On "hot reloaded on apply": the frozen rule gives every setting one of four classes (18,
REQ-CFG-004). Of the rows of 18, 116 are HOT and act from the next event; 45 are NEXT_TRADE and
act on new trades only, so an open trade never changes under the owner (REQ-CFG-005); 6 wait
until nothing is open; 10 need a restart. CR-116 proposes that no setting the owner edits needs
a restart.

### 3a. Rules the specification lacks (SPEC)

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-114 | **One save, or one per section.** REQ-UI-040 asks for one Review & save step "that the engine checks as a whole and saves as one new version or none". 19 §4 applies one section (`config.apply` with `"section"`), the M0 list has `config.save_draft` hold "a draft for the section", and 08 runs the version machine "per section". Edits in three sections are then three applies and three versions, and a refusal of the second leaves the first in force | A draft is one set of edits across any sections. `config.validate` checks it as a whole and `config.apply` makes one version or none. `section` leaves the apply command; `config.section` stays as the read. `config.apply` refuses the two fields the mode commands own, `mode.environment` and `mode.dry_run.*`, so a draft across sections can never carry a mode change past the Go Live checks. That writes the confirmed finding RV-15 more narrowly than it was accepted ("any mode field"): `mode.auto_dry_run_after_live_trade`, `mode.fee_final_timeout_min`, `mode.operating_mode` and the manual routes have no command of their own and stay settings, the live manual route with its password (21 §5). A rollback or an import leaves the two refused fields as they are, so an old version saved in another environment is not refused whole. M0 builds these commands for one field: M0-29 writes the operation types, M0-30 the read of `config.section`, M0-31 generates the TypeScript from them, M0-32 builds the ConfigAuthority. Settled before M0-29 it costs nothing; settled later it changes a built interface | 19 §4, 08, 26, the M0 list | M0-29, or else the M1 list |
| CR-115 | **Saved is not yet in force, and the text has no place for that.** REQ-CFG-011 asks the screen to show saved, effective and open-trade versions apart. 08 has no state between VALIDATED and APPLIED ("Apply at atomic boundary"); the `config` topic says only APPLIED or REJECTED; 10 keeps "The one effective version number"; and 19 says a draft "is lost when the engine stops; only an applied version is journaled". Read together, a change that waits for a flat book or for a restart is not journaled while it waits: a restart loses it, and a change of the RESTART class can never arrive. NEXT_FLAT is defined only as "when no exposure": whose exposure, and whether a working order counts, is not said. A save that mixes classes is not described | An apply journals the new version at once, whatever the classes of its fields. Each changed field then takes effect by its own class. For a field that waits, the engine keeps the value in force and the value waiting, journals the moment the waiting value takes effect as an event of its own, which 10 §2 names, and publishes both on the `config` topic and in `config.section`. "No exposure" is the flat of CR-102, in the field's scope: its venue, its instrument, or the platform. A waiting change survives a restart. A later version replaces a waiting value that has not taken effect, and the journal says so; a rollback is a new version whose fields take effect by their class like any other. A trade's ConfigReceipt already stores the resolved values (REQ-CFG-009); the text adds that these are the values in force at the entry, not the body of the version, and that the receipt names the fields that were waiting. 10 replaces the one effective number by the latest version and its waiting fields. `config_effective` is created in M0-21, filled in M0-23 and read in M0-30: changed after M0, that is one table and one read to rework, inside the migration M1 needs in any case | 08, 10, 18, 19 §4, REQ-CFG-009, 26, the M0 list | M0-21 for the table of 10, or else the M1 list |
| CR-116 | **OWNER. Linking a broker needs a restart.** 18 marks ten rows RESTART. Five are broker fields that Connect sets (`venue.{venue}.enabled`, `venue.ibkr.host`, `venue.ibkr.port_paper`, `venue.ibkr.port_live`, `venue.ibkr.client_id_base`); four are registry values nobody edits; one is `market.option_bar_sessions`. 08 already lets a venue connect while the engine runs ("Connect command or auto-reconnect"), and every restart puts live back into Dry Run | The broker fields apply without a restart, per venue. A newly enabled venue connects at once through the states of 08. A change of host or port applies at once while the venue is not connected, whatever is open: IB Gateway can come back on another port while a position is open, and the owner must be able to point the engine at it. On a connected venue the change waits until the venue is flat (CR-102). A change of client id waits until the venue is flat; while the venue is not connected it applies at once if the journal holds no working order, no order UNKNOWN and no late-fill watch for it, and otherwise the refusal tells the owner to free the old id. After any of them the account the venue reaches is checked before SYNCING, because protection runs from SYNCING on (REQ-PRT-014): if it is not the account that was linked, nothing is synced and nothing is sent. **A live account that is enabled, linked or re-pointed while the engine runs, or that appears under a sign-in already linked, puts live back into the start-safe state** (Auto Dry Run ON, manual route SIM, journaled like a start; T-FSM-170 gains that source). The fall-back acts as the owner turning Dry Run on does: it stops new automated entries to the broker, and protection and exits of real positions go on untouched (REQ-DRY-005, 16 §4a). Go Live names the live accounts linked at that moment, so without this rule an account that joins later could take a real order without ever having been typed. Then no setting the owner edits needs a restart, and Restart is left for trouble. The registry values stay RESTART. `market.option_bar_sessions` is settled with the text of CR-30. What IB Gateway does on such a reconnect is measured before the text is written, not assumed | 18, 08, 16 §4a, 26 | M2 list |
| CR-117 | **HOT settings that act on an open trade.** 18 says `affects_open_trades` is "Always `false`", and REQ-CFG-005 that "a later change SHALL NOT alter an open trade's parameters". Yet `ladder.ticks_below_bid`, `ladder.rung_interval_ms`, `ladder.reprices` and `shield.fresh_bid_max_age_s` are HOT, and they steer the exit of a trade that is already open. Its ConfigReceipt (REQ-CFG-009) would then no longer say what was done. Three spread settings are HOT as well and act on open spreads: `spread.leg_exposure_auto_buyback.{venue}.{account}`, `spread.leg_exposure_owner_window_s`, `spread.close_price_tolerance_ticks` | The four exit settings become NEXT_TRADE: an open trade exits by the values of its receipt. 18 then lists every HOT field that can act while a trade is open and says why it is not a trade parameter: waits and timeouts of order handling, such as `venue.{venue}.ack_timeout_ms`. Each of the three spread settings is either moved to NEXT_TRADE or kept in that list with its reason. An imported position has no receipt (REQ-A-023): the text says it uses the values in force when the owner assigns its policy, stored with that policy record. The receipt of REQ-CFG-009 stays what it is, written with an entry decision | 18, 10, 13, 14, 26 | M1 list; the spread settings with the M4 list |
| CR-118 | **The words of a setting are nowhere in the specification.** 18 is "the source of the manifest", from which "the Config forms" are generated (REQ-CFG-001). Its entry format names `label` and `help`, but no table carries them, and it has no level, although REQ-CFG-008 requires basic or advanced for every field. The names and explanations on the screen live only in the frozen mock (`ui/src/mock/settingsCatalogue.ts`, `settingsAdvanced.ts`), which is deleted in M1 | The manifest source carries, for every field, its label, its help text, its section and its level; 18 says where: columns of its tables, or a data file beside it. The mock's texts are moved over after one pass for plain words: no internal term, the unit in the text, and the consequence for a setting that can cost money. Examples on the built screen: "Gamma shield before the close", "Arm window", "Critical lane", "Time to answer an uncovered-leg alert", waits given in "ms" | 18, REQ-CFG-001, REQ-CFG-008 | M1 list |
| CR-119 | **The engine does not say which change raises risk.** A `config.apply` or `config.rollback` that raises a risk limit, sets the live manual route to ACCOUNT or enables automatic buyback needs the password (21 §5, REQ-RSK-008). The screen may not decide which change that is (REQ-UI-056). 19 gives `config.validate` and `config.import` no fields and `config.rollback` only `reauth`; `config.versions` returns "version history with diffs" with no shape | The answer of `config.validate` carries, for each changed field: accepted, or refused with its reason; when it takes effect; and whether it needs the password, and why. Rollback and import go through the same answer first, so Restore shows what would change before it changes it | 19 §4, 26 | M1 list |

### 3b. The screen as built (BUILD)

| Id | Finding | What the frozen text asks | Requirement | Milestone |
|---|---|---|---|---|
| CR-120 | **The settings shown are not the settings of 18.** Not offered: the four that size and cap every automated entry (`risk.per_trade_risk_pct`, `risk.capital_cap`, `risk.size_on_full_premium`, `risk.max_position_cost_pct`). Offered and not in 18: four that size from a wealth plan (`wealth.allocation_pct`, `wealth.rounding_mode`, `wealth.max_contracts_cap`, `wealth.seed_floor_enabled`), in a section described as "How the wealth plan turns its capital into a quantity" (`ui/src/mock/settings.ts`:18), against ADR-0024. Connect offers tastytrade a "Practice (paper)" account (`config/connect/ConnectDialog.tsx`:69), against REQ-G-009. `docs/ui/PAGES.md` records the target in general ("The manifest of 18 as rewritten") and names none of these | The forms are generated from the manifest (REQ-CFG-001), which removes every difference at once; a test compares the fields on the screen with 18. The risk figures themselves are decision D-41, which is open | REQ-CFG-001, ADR-0024, REQ-G-009 | M1 |
| CR-121 | **Nothing lasting shows what is waiting.** After a save, a receipt groups the changes by now, next trade, when flat and after a restart (`config/parts/AppliedReceipt.tsx`:4-10). It can be closed, and it is the only place a change waiting for a flat book appears; the chip counts restarts only (`config/ConfigPage.tsx`:33). The mock reports in force equal to saved, always (`ui/src/mock/settings.ts`:40) | A standing "Waiting to take effect" list fed by CR-115: each waiting change, what it waits for, and the moment it took effect | REQ-CFG-011 | M1 |
| CR-122 | **A setting that can cost money looks like any other.** The daily loss limit, quick mode, the soft stop and the automatic close of a breached spread use the same card and the same Save as "Your name". Review & save has a note field and no password step; Restore has one confirm | Changes that raise risk are marked in the form and listed first in Review, by the engine's answer of CR-119, and the password is asked there | REQ-RSK-008, 21 §5 | M1 |
| CR-123 | **Unsaved edits are lost without a word.** The edits are page state (`config/ConfigPage.tsx`:58) and the shell shows one page at a time (`ui/src/app/App.tsx`:27-38), although REQ-UI-006 says visited pages stay mounted. Leaving Config drops them with no warning | Pages stay mounted; the draft lives in the engine (`config.save_draft`); leaving or quitting with unsaved edits asks first | REQ-UI-006, 19 §4 | M1 |
| CR-124 | **Limits are printed, not checked, and tables hide the default.** Nothing is checked while the owner types; the engine's check runs when Review opens (`config/useReviewSave.ts`:31). Settings laid out as tables (shields, instruments) show neither the default nor a way back to it. Two fields misbehave in the mock: `shield.{shield}.max_hold_custom_pct` has no bounds there, so 5 typed as a percent is stored as 500 %; `instrument.{instrument}.default_target_pct` says "Empty means the default" and, by the reader's report, refuses an empty value | The generated validation schema checks type and bounds as the owner types, and the engine stays the judge at Review. Every field, in a table or not, shows its default and "Use the default". A generator test covers the scale of every `pct` field | REQ-CFG-001, REQ-UI-040 | M1 |
| CR-125 | **States the Config screen does not show.** A failed alert preview is silent (`config/alerts/AlertsPanel.tsx`:25). When the settings are stale a chip says so and Save stays enabled (`config/ConfigPage.tsx`) | Each state is shown, and nothing is saved from stale values | `CLAUDE.md` §6 rule 7 | M1 |

## 4. Other pages

### 4a. Two requirements and the approved screens disagree (SPEC)

| Id | Finding | Recommendation | Touches | Due before |
|---|---|---|---|---|
| CR-126 | **OWNER. The market-context strip.** REQ-UI-036 puts a strip on the Dashboard: VIX regime, expected move, ATM IV and IV rank, GEX walls, approximate max pain, the Moxy aggregate, option-data readiness. The Dashboard the owner approved and froze on 2026-11-16 has no such strip. The Options page, which came back in V2.0 (D-36), shows the expected move, IV, the gamma walls and max pain, and the Decisions tab of Trade Story has carried a market context strip since decision D-37 (VIX regime, expected move, Moxy for calls and puts, options ready) | REQ-UI-036 follows the approved screens: the market context lives on the Options page and on the Decisions tab of Trade Story, and the Dashboard keeps option-data readiness and one link. The other way adds the strip to the Dashboard, which shows the same figures on three pages | REQ-UI-036, 28 | M1 list |
| CR-127 | **Working orders on the Positions page.** REQ-UI-026 asks for working orders nested under each position. The owner asked on 2026-11-15 for a separate Working Orders panel, because an entry that has not filled has no position to sit under, and `docs/ui/PAGES.md` has said since then that "the spec line is to be amended". It was never raised | REQ-UI-026 names the separate panel above the positions table | REQ-UI-026, 28 | M1 list |
| CR-128 | **The loss counted against the daily limit has no field.** The Dashboard shows "Daily loss used". 19 has `risk.settings` for the settings in force and no field for the amount used today, so the screen works it out (`dashboard/logic/today.ts`:10-23) | The RiskAuthority's own figure is added to the contract, with the limit beside it | 19, 30 | M1 list |

### 4b. The pages as built (BUILD)

| Id | Finding | What the frozen text asks | Requirement | Milestone |
|---|---|---|---|---|
| CR-129 | **Numbers worked out in the screen.** The "safe to trade" verdict (`dashboard/logic/verdict.ts`:25-37), the daily loss used (CR-128), and the win rate, streak and equity curve of Trade Story (`trade-story/logic/stats.ts`:47-62). Portfolio, Analytics and Trade Story each show trade statistics, so two pages can disagree | The verdict is the engine's safety state with its blocks and scopes (`safety.state`); the statistics are one engine query (`stats.single`) on all three pages | REQ-UI-056, REQ-UI-011, REQ-UI-058 | M1 |
| CR-130 | **An excluded instrument can turn the verdict.** The ES chain is always among the checked items (`dashboard/logic/readiness.ts`:48-54), and a loading or failed item reads "NOT SAFE TO TRADE" (`verdict.ts`:23). The leftovers of ES, NQ, IWM, Tradier and Schwab are recorded; this effect is not | Gone with CR-129: the engine's safety state knows three instruments | REQ-G-004 | M1 |
| CR-131 | **A closed trade does not show its receipt status** in Portfolio's trade log or in the Trade List of Trade Story; only the spread history does | PROVISIONAL, FINAL, REVISED or VOID on every closed trade | REQ-UI-038 | M1 |
| CR-132 | **Dashboard times are the computer's, not New York's** (`dashboard/logic/format.ts`:15-31; the header says "local") | Every time in ET | REQ-UI-047 | M1 |
| CR-133 | **Missing values shown as numbers or as fixed words.** A missing price becomes another instrument's price, then 0 (`dashboard/panels/InstrumentPanel.tsx`:26); a missing chain shows 0 strikes (`ChainPanel.tsx`:39); an unknown age reads "0s ago" (`DashboardHeader.tsx`:22); "LIVE" is fixed text (`MarketDataPanel.tsx`:51); a failed read of the closed trades says "Reading the closed trades…" for ever (`dashboard/command/RecentTrades.tsx`:15) | Absent, stale and zero are shown apart; a missing value is "—" | REQ-UI-042 | M1 |
| CR-134 | **The Wealth page says the plan sizes trades.** Making a plan active asks: "New entries will be sized from this plan's capital." (`wealth/WealthPage.tsx`:63). The other sizing texts of the page are recorded; this one is not | The plan tracks and never sizes; the sentence goes with the Wealth page's move | ADR-0024, REQ-WM-015 | M6 |

Recorded already, with a milestone, and not repeated here: the live event feed, the alert inbox
and the Diagnostics drawer of the Dashboard, the staged connect flow, the Studio's archive and
restore, the live-approval badge, OrderTrace, and the journey state of a plan.

## 5. Simplifications (OWNER)

A page the owner approved changes only on his word. CR-135 to CR-137 each remove something and
add nothing, and none is needed for a requirement. CR-138 corrects a document.

| Id | Today | Simpler | Page |
|---|---|---|---|
| CR-135 | Trade Story shows its trades twice: under the Story tab (search, figures, curve and the list) and under the Trade List tab (filters and the list) | The Story tab keeps the search and the opened story; the list lives in Trade List only | Trade Story |
| CR-136 | The Wealth page ends with a strip of six figures (stage, ladder, done, planned withdrawal, planned cumulative withdrawal, book capital) that the hero, the plan table, the plan summary and the capital panel already show (`wealth/parts/StatsStrip.tsx`) | The strip goes | Wealth |
| CR-137 | Positions shows the net result and the time left in the hero, again in the scoreboard and again in the session pulse | The hero keeps them; the two panels keep what only they show | Positions |
| CR-138 | `docs/ui/PAGES.md` says near its top that "Eight of ten pages are not" started, and further down that "All eleven pages are built" | The first statement is corrected. This is a correction of a document, done on acceptance; it needs no choice and is listed with the rows of §7, point 1 | docs/ui |

## 6. Lower-rated points

Noted for whoever moves the screen; no decision is asked.

- The settings and template names ADR-0037 renamed are still in the mock (`alerts.mask_account`,
  `backups.daily_time_et`, the `es_5pt` and `spy_5pt` templates). ADR-0037 lets them stay until
  each screen moves.
- The mock offers `updates.auto_apply` ("Install updates outside trading hours without asking")
  and `updates.channel`; 18 has neither.
- With Advanced open, five Config sections show more than twelve settings with no sub-heading.
- Skipped items of an import are counted and not named.
- The Trade Story Decisions tab never says its data is stale.

## 7. What the owner is asked

1. **The rows without OWNER:** "Accept as recommended", or name the rows to change. They are
   CR-99, CR-100, CR-104 to CR-106, CR-114, CR-115, CR-117 to CR-119, CR-127, CR-128 (SPEC),
   CR-107 to CR-113, CR-120 to CR-125, CR-129 to CR-134 (BUILD) and CR-138 (a correction of a
   document). One of them changes pages the owner approved and is named for that reason:
   CR-112 puts the controls in one top bar and takes the brand, the pill and the page links out
   of every page header.
2. **OWNER rows, each with a recommendation** (accept it or choose the other way):
   - CR-98: entry orders are always cancelled at a stop;
   - CR-101: real automated orders only through Go Live. Every switch into live starts in Dry Run, and
     in live Dry Run is turned off by Go Live alone;
   - CR-102: the environment changes only when the one being left is flat, and what the
     engine cannot see is not flat;
   - CR-103: the kill switch engages at once, asks before releasing, and sits in the top bar.
     This replaces the question before engaging that CR-46 kept, which the owner accepted on
     2026-12-24;
   - CR-116: linking a broker needs no restart, and a live account that joins puts live back
     into Dry Run until the next Go Live;
   - CR-126: the market context lives on the Options page and the Decisions tab.
3. **The simplifications of §5,** each on its own: CR-135, CR-136, CR-137.
4. **Two rows have a date, because M0 builds what they change.** CR-114 changes the fields of
   `config.apply` (M0-29 writes the types, M0-30 the read, M0-32 the ConfigAuthority). CR-115
   changes the table `config_effective` (M0-21 creates it, M0-23 fills it). Two ways:
   - *Before M0-21 (recommended).* The owner accepts the two rows now; their text is written
     as a small decision record, reviewed and frozen, and the M0 tasks they touch are corrected
     and reviewed before the storage tasks start: M0-21, M0-23, M0-29, M0-30, M0-32 and M0-46,
     with a check of M0-18, M0-25, M0-31 and M0-35. No Rust code exists yet, so nothing is
     rebuilt.
   - *After M0.* M0 builds the commands and the table as frozen. The M1 list then reworks one
     built interface and one built table. M1 needs its first database migration in any case, so
     that rework is the whole extra cost.
5. **Requirements whose words would change on acceptance,** named here because a renewed
   freeze names them: REQ-DRY-001 and REQ-DRY-002 (CR-101, CR-116), REQ-UI-051 (CR-101),
   REQ-UI-003 (CR-103), REQ-API-007 (CR-100, CR-104), REQ-CFG-009 (CR-115), REQ-UI-036
   (CR-126), REQ-UI-026 (CR-127).

What happens on acceptance: the SPEC rows are written into a decision record and the
specification, reviewed, and frozen again by the owner. The BUILD rows are added to the gap
table of `docs/ui/PAGES.md`. No screen changes before its milestone, and nothing in this
register is relied on by code or test until its text is frozen.

## 8. How this was checked

- All ten pages and the sign-in page were opened in the browser on the mock. Restart and
  Shutdown were not pressed and no setting was edited; those findings come from the code.
- Two readers (Claude Opus 5.6, read-only) compared the requirements with the code: one for
  all pages, one for the Config screen without the Studio. Every finding in a row above was
  then checked again by the author in the file it names.
- The points of §6, the empty-value refusal in CR-124 and the two states of CR-125 are the
  readers' findings and were not checked a second time.
- Not checked: keyboard use and accessibility, speed, the Studio, and a field by field
  comparison of `ui/src/data` with 19.
- The first-use path (install, first start, connecting a broker, enrolling alerts, daily
  upkeep) was reviewed separately on the same day and has its own register,
  `2026-12-24-first-use-register.md`.
- No gate was run for this register except the specification checker, which passes. No UI file
  changed.

## 9. Review

Claude Opus 5.6 read this register three times on 2026-12-24, read-only, as `CLAUDE.md` §4 asks
of a model that did not write it. The author checked each finding against the specification
before working it in.

**First read: not ready.** Three blockers, nine majors and nine minors, all in §1 and §3a. The
BUILD rows and the quotations held.

- Blockers. CR-99 disabled every command before READY, which would lock the owner out of a
  start that ends HALTED or that waits for one broker. CR-98 could end with a stop-ladder rung
  left resting, or with a position whose target was being replaced. CR-116 let a live account
  join a session that was already live without being named at Go Live.
- Majors. CR-103 changed the accepted row CR-46 without saying so. CR-101 missed the second way
  back to real orders, `mode.set_dry_run`. §1 did not cite RV-10, RV-12 and RV-15. CR-98 left a
  HALT during the stop, a journal that cannot commit and an order already UNKNOWN undefined. A
  quit on a locked app had no path. The date of CR-114 was one task late. CR-115 did not say
  what a trade's receipt holds. "Nothing open" was undefined. CR-106 would have raised false
  alarms.
- Made smaller: the token of CR-100 only for Restart and Shutdown; no new setting for the
  bound of CR-98.

**Second read: not ready.** The earlier findings were resolved or partly resolved. One new
blocker and five majors, each a short correction: a change of port must not wait for a flat
venue while the venue cannot be reached (CR-116); refusing every `mode.*` field would have left
five settings with no way to change them (CR-114); the Go Live button must show whenever live
Dry Run is on (CR-101); "flat" is defined once and covers what the engine cannot see (CR-102);
§7 point 4 gave a wrong reason for deciding before M0-21; the bound of CR-98 covers the longest
stop ladder.

**Third read: no blocker.** Three majors, each one or two sentences, applied as the reviewer
worded them: the strict "flat" could hold the owner behind a venue that never returns, so one
confirmed way out is kept (CR-102); a client id that itself prevents connecting could never be
changed (CR-116); the account check comes before SYNCING, not before READY (CR-116). The
reviewer said no further full read is needed if these are applied as worded. They were, and
that last set of five fragments was not read again.

**What held under attack:** CR-101 with `auto_dry_run_after_live_trade` and the start rules;
CR-115 with REQ-CFG-005, REQ-CFG-009 and REQ-CFG-011; the new citations; and these rows as first
written: CR-104, CR-107, CR-109 to CR-113, CR-118, CR-121, CR-123, CR-127, CR-129 to CR-131 and
CR-134.

**Not checked by the reviewer:** the pages in the browser; CR-122, CR-124, CR-132, CR-133 and
CR-135 to CR-137 beyond a partial read of the code; the points of §6; what each operating
system allows at shutdown; what IB Gateway does on a reconnect or a change of client id; the
UI gates, which were not run because no UI file changed.
