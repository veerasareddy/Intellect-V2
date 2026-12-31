# 25 — Release

One desktop app, one installer per target, one release channel. The engine is inside the app
(ADR-0025), so there is nothing else to install, start or keep in step. §1 names what a Linux system must have for it.

## 1. Installers (REQ-G-001, ADR-0025)

| Target | Artifact | Signing |
|---|---|---|
| macOS arm64 | `.dmg` | Developer ID + notarization |
| Windows x64 | `.msi` | Authenticode |
| Linux x64 | `.AppImage`, `.deb` | ed25519 detached signature |

- Each installer is the Tauri app and nothing else. It registers no service, no launch agent
  and no system unit, and opens no port.
- **What a Linux system must have (ADR-0055).** On Linux the app uses libraries of the system. The `.deb` names the
  packages that it needs, and the system installs them with it. The `.AppImage` carries its own, except for three
  that the system must have: `libegl1`, `libgles2` and `glycin-loaders`, the programs that read images (names of Ubuntu
  26.04). It runs only on systems about as new as Ubuntu 26.04, because it needs glibc 2.43 or newer. No other
  distribution has been tried.
- The engine runs inside the app (REQ-REL-004). Closing the window hides it; the engine keeps
  running. Quit, Shutdown and Restart run the planned stop (08 §Platform mode), after the
  confirmation of 19 §4 where one is needed.
- Restart is the planned stop and then a new start of the whole app by the shell, never a rebuild of
  the engine inside the process. Every rule of a start applies: the owner signs in again, and live
  starts in Dry Run. If the app does not come back, the state is that of a quit.
- At most one instance runs per data directory; a second start brings the running window to the
  front (REQ-REL-016).
- A build without the owner's certificates is marked OWNER BUILD and is never offered by the
  updater (REQ-SEC-005, 21 §6, D-42). Until D-42 is decided, an OWNER BUILD is updated by
  installing the next build by hand.
- The headless binary of ADR-0025 (replay, backtest, projection rebuild, Doctor, CI smoke tests)
  is built from the same commit. It is not a trading service and installs nothing.

## 2. First run (REQ-REL-005)

What a first run is, and what a password and the recovery code are, is defined once, in 21 §5.

1. **Password.** The first screen asks for a password, typed twice, and nothing else.
2. **Recovery code.** It is shown once. The owner confirms that it is written down, or chooses "Later" and is
   offered a new one at the next sign-in.
3. **Set-up list,** a screen before the Dashboard. Every line is optional:

   | Line | Opens | Done when | From |
   |---|---|---|---|
   | Try a sample day | the session player (33 §5) | — ; it can be played at any time | M1 |
   | Install the starter templates: scanner, OSS, VOG and strategy definitions from `content/templates/`, as ordinary definitions marked TEMPLATE (REQ-STU-017) | the Studio, with the list of `studio.templates`; each one chosen becomes a DRAFT through `studio.create` | `studio.definitions` holds one of them | M1 |
   | Connect a broker | Connect | `venues.list` holds a linked one | M2 |
   | Get alerts by Telegram or email | Connect | `alerts.channels` holds a paired or verified one | M6 |

- Each line reads served state. A line whose milestone is not built yet is not shown.
- "Go to the Dashboard" works with every line open. It sends `owner.finish_setup`, which also says whether
  the owner ticked "Do not show this again". Until that is ticked, every start shows the list after
  sign-in, also when the app was closed half way through a first run. The page reads this from `setup_due` of
  `system.status` (19 §4, ADR-0063).
- The first `owner.finish_setup`, or the first session that is loaded, ends the first run. If no paper
  account is linked then, paper Dry Run is set ON and the paper manual route SIM (16 §4a).
- While a session is played the list is not shown. It comes back with the normal start after it.
- A line left open stays where it opens: the session player, the Studio and Connect. The display name is a
  setting in Config.
- **Config has a small section "Sign-in"** with "Change password" and "New recovery code". They are no
  settings: each is its command of 19 §4, re-authenticated. TOTP joins them in M2, where it is built before
  the first broker is linked; until then the login guards no account (ADR-0045).
- The list says two facts and asks nothing about them: the environment is paper, and live Dry Run is ON.
- Nothing is installed, linked or paired by itself.

## 3. Release pipeline (REQ-REL-001, REQ-REL-002)

```
git tag v2.4.1 → CI
  ├─ cargo fmt --check, clippy -D warnings, cargo deny
  ├─ cargo test (unit, property, golden, truth tables, replay), mutation run, criterion gates
  ├─ ui: typecheck, lint, vitest, playwright
  ├─ node scripts/check-spec.mjs
  ├─ build matrix: macOS arm64, Windows x64, Linux x64
  ├─ sign + notarize, or mark OWNER BUILD (21 §6)
  ├─ smoke test of each installer (§4)
  ├─ publish artifacts + release notes (from conventional commits)
  └─ update the release manifest (signed)
```

There is one channel. A release is offered to the owner and installs only when the owner starts
it (REQ-REL-002); nothing installs by itself and nothing is rolled out in stages. A release is
withdrawn by publishing the previous manifest again. An OWNER BUILD is never in the manifest.

## 4. Installer smoke test (REQ-REL-015)

From the first milestone (M0, 27), on every change to main, CI builds the installer for each of
the three targets and runs the same test on each (T-REL-015):

1. Install.
2. Start the app.
3. Check the banner `SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT` (REQ-UI-005).
4. Save a setting.
5. Restart the app.
6. Read the setting back.

A failure on any target blocks the change. The release pipeline of §3 runs the same test on the
tagged build before it publishes. The test uses the simulator only: no broker, no credentials,
no network.

**How it runs (ADR-0036).** The steps are a self-check mode of the shipped app: the real shell,
the real window and the real engine, on a temporary data directory, run the steps and exit with
a result. No WebDriver and no listening socket are used: the official driver does not drive
macOS directly, and the route that does puts a WebDriver server inside the app, which is a
listening socket (REQ-SEC-002). The self-check saves the setting through the same
command handler the window uses, not by pressing the Save button; the button is covered by the
UI tests and once by hand at each milestone sign-off. The self-check runs on the temporary data
directory it is given and never on the owner's.

**With an owner, from M1 (ADR-0045).** The self-check creates an owner and signs in with the same two
commands the window uses. No switch, build option or variable skips the sign-in.

- In this mode, and only in it, the engine uses a stand-in for the secret store: a file in the temporary
  directory. The password is random, made for this run and used nowhere else. The mode never reads, writes
  or deletes an item of the computer's own store.
- The first step refuses a directory that holds a database. The later steps refuse one that the first
  step did not make, so the mode opens no one's own data.
- The engine connects no venue in this mode.
- After step 6 the self-check opens each page the milestone has built, in the real window. An uncaught
  script error or a missing page heading is a failure.

A person looks at the screens as well: each exit report says on which of the three systems a person saw
them and on which not. The smallest supported window is written here after M1 has measured where the
screens break on each system.

## 5. Update on the owner's machine (REQ-REL-003)

Follows the update state machine (08): offered → the owner starts it → download and verify →
wait for a safe window (every account flat, or market closed) → backup → migrate → health check
(engine boots, journal replays, projections match, venues connect) → active. A failure at
migrate or health check restores the previous binary and the backup automatically, then reports
`update.rolled_back`. The backup never goes back over newer records (10 §10, ADR-0054). The UI shows
"What's new" after a successful update (REQ-REL-010).

- An update is refused while the platform is DEGRADED or HALTED (16 §7). The block of a wealth plan
  alone does not refuse it, because an update may repair the fault (ADR-0042). A wealth drift that stood
  before the update does not fail its health check.
- Database migrations are forward-only and run only after a successful backup (REQ-REL-012,
  10 §10).
- An update ends the running app by the planned stop (08 §Platform mode), so that run writes the
  mark (10 §2).
- UI and engine are one app built from one commit. The UI types are generated from the `api`
  crate and CI fails when they differ (REQ-API-008), so a release cannot hold a UI and an engine
  that disagree on the contract.
- **Stored settings after an update.** The owner's own values stay, also where a shipped default has
  changed. 18 "A new build and the stored values" says what becomes of a field that does not fit the new
  build (ADR-0047). The update tries this before it counts as done, and settings that cannot be brought
  over undo it like any failed check.

**Update by hand (ADR-0045).** This is the only way until the updater is built (M7), and the way of an
OWNER BUILD (§1). The steps in the app are in 08 §Update by hand.

1. **Have the installer of the build in use at hand first.** Without it, do not update.
2. Quit Intellect, only when flat (18 §Activation) or when the market is closed. An installer cannot
   check this.
3. Install the next build and open it. It copies the data, migrates it and checks it before any venue
   connects.
4. If that fails, the data is as it was before and nothing was sent. The screen says that no stop runs now. It names the cause, the build
   to install again, and each open position it knows from the journal by contract and quantity, with the
   advice to watch it in the broker's own app. The owner installs the earlier build. The app does not
   replace programs by itself.
5. If the data cannot even be put back, for example because the disk is full, the screen says so, that no
   stop runs now, and which positions are open, as in step 4. It names the file in `backups/` that holds the data from before the update, and says to keep that file, to free
   disk space and to open this same build again, which tries again. The earlier build does not help yet.
   When the data must not be put back by the rule of 10 §10 (ADR-0053), disk space is not the cause, and the screen does not speak of it. It
   names both files and the last record of each, says to keep both, and says that a corrected build is needed.
   When the journal cannot be read, the screen says that instead of its last record, and offers what §7 offers for a
   damaged database.

- A broker that cannot be reached is no failure of an update.
- An earlier build that finds data of a newer one refuses: it changes nothing, connects nothing and names
  the build that is needed (10 §10). That is so from the moment the migration is committed until the copy
  is back. Until a restore has its text (§8) it offers nothing else.
- What each of the installers does while the app runs with a hidden window is measured in M1. Until then
  the instructions say to quit first.

## 6. Data shipped inside the app (REQ-SEC-004)

- Templates, calendars, fee schedules, instrument definitions and wealth plans are plain,
  versioned data files under `content/`, shipped inside the app. No release ships a database.
- One synthetic sample day is a plain, versioned text file under `content/sessions/` (33 §3, ADR-0045).
  Its size is measured when it is written.
- Starter scanners and strategies are installed once from `content/templates/`. An app update
  never overwrites or re-adds one the owner has edited, paused or archived (REQ-STU-017).

## 7. Data directory (ADR-0031)

```
<app data>/IntellectV2/
├── instance.lock    locked by the running engine: one instance per data directory (21 §3)
├── raise.request    left by a second start; the running app raises its window and removes it
├── intellect.db     the journal (the only truth) and its projections
├── market.db        bar cache; refilled from the provider at any time
├── intellect-log_set-aside_*   a log of intellect.db that could not be read whole (10 §4, ADR-0056)
├── emergency.log    risk-reducing commands when the journal cannot commit
├── recordings/      recorded sessions, by date and instrument
├── backups/         encrypted copies of intellect.db; and the copy made before a migration (10 §5)
└── logs/            redacted text logs
```

`<app data>` is `~/Library/Application Support` (macOS), `%APPDATA%` (Windows) and
`~/.local/share` (Linux). The app creates the directory on first run; the installer writes
nothing into it. Tables, writers and retention are in 10. Secrets are not here: they stay in
the OS keychain (REQ-SEC-003). A build without a version and a commit does not open this directory by itself: it
says so and asks for a folder of its own with `--data-dir` (ADR-0053).

**When no engine can start (ADR-0045).** A fault of the database or the disk keeps the app open and
HALTED (04 §6). In six cases there is no engine at all, and the app opens its start screen with the
cause and the next step:

| Case | The screen says |
|---|---|
| The folder or its lock file cannot be made or opened | Which folder, what the system answered, and to give Intellect access to it or free disk space and then open the app again |
| Another Intellect process holds the folder and has not answered for 10 seconds (21 §3) | That it does not answer; that stops may not be running; to check open positions in the broker's own app now, and to cancel the resting orders of a position there before closing it; and that ending that process, or restarting the computer, frees the folder |
| After a Restart, an Intellect process still holds the folder when the new one has waited 30 seconds (08 T-FSM-326, ADR-0055) | That Intellect did not start again, because another Intellect is open on this data. Then both cases (ADR-0056): if its window works, to close this one and go on there; if no other window is to be seen, that the old one hangs and its stops may not be running, what the case above says about open positions, how to end that process by the system's own means, and to open the app again then. The new process has touched nothing, and it ends when the screen is closed |
| The database is damaged so far that not even the install id can be read (21 §5) | That the records cannot be read and no stop runs; to check open positions in the broker's own app now, and to cancel the resting orders of a position there before closing it; to keep the data folder as it is; which file in `backups/` is the newest, when there is one; and, until a restore has its text (§8), to move the folder away and start again with a new one |
| `intellect.db` is not there or is empty, but `backups/` holds a copy or a backup of it, or its log still holds something (08 T-FSM-364, ADR-0053, ADR-0056) | That the records are missing and no stop runs; to check and close open positions in the broker's own app, as in the case above; which file in `backups/` is the newest, from when it is, and that it can lack the newest records; the name of the log, that it can hold the newest records, and to keep it beside the others and never delete it; to put `intellect.db` back if it was moved; and, until a restore has its text (§8), to move the whole folder away and start again with a new one |
| The database is of a newer build, or a new build could not take the data over (§5) | What §5 says for the case |

Whether the lock and the durable commit hold in a folder that a sync service or an administrator manages
is measured in M1. Until then the app warns of neither.

## 8. Backups and support (REQ-REL-007, REQ-REL-008)

- Encrypted daily backup at `backups.daily_time` (17:30 by default), read in `owner.timezone`; keep 14; extra backup before each update and each migration.
- One-action restore. What a backup holds and how a restore runs are in 10 §5.
- Support bundle: redacted logs (last 3 days), config versions, journal extract for the
  selected trades, Doctor report, versions. Shown to the owner before saving. The app sends it
  nowhere: there is no telemetry and no crash upload (REQ-SEC-007), and the owner decides who
  receives the file.

## 9. Doctor (REQ-REL-009)

| Check | PASS | WARN | FAIL |
|---|---|---|---|
| Clock drift (NTP) | < 100 ms | < 1 s | ≥ 1 s |
| Disk free. The report lists the sizes of `intellect.db`, the backups and the recordings (10 §5) | > 2 GB | > 512 MB | ≤ 512 MB: entries are refused with `DISK_SPACE_LOW`, exits go on (16 §7) |
| Broker reachability | all linked venues READY | one DEGRADED | any DOWN |
| Data entitlements | options quotes live | delayed | none |
| Token expiry | > 48 h | < 48 h | expired |
| Secret store (21 §2): Doctor writes, reads and deletes a test item of its own name | all three work | — | one fails; the report names the problem as `SECRET_STORE_UNAVAILABLE` does |
| Power / sleep | AC power, sleep inhibited (UNATTENDED) or owner present (ATTENDED) | battery | slept or lost power during a session with open exposure |
| Engine | running | restarted today | not running (reported by the headless Doctor) |

**A check that this build cannot measure (ADR-0058)** is reported as FAIL with the words "Not measured", and raises its alert like every FAIL. It is never shown as passed.
Today these are the clock drift and the mains power, and neither blocks an entry or a Resume in the attended mode. In the mode UNATTENDED_ALWAYS_ON a mains power that is not measured refuses entries (§10).

**The free disk space is measured (ADR-0058),** on the disk that holds Intellect's data folder, as the space that this user may still write. The engine measures it by itself again
and again for the value `disk_free_mb` of 20, and anew when the owner presses "Check again" (`doctor.run`). The measurement never runs on a thread that the trading core waits for.
- **When no answer comes,** the check counts as failed as well. That is so from the moment at which the next measurement is due and the one before it has not answered.
  An older value does not count on. After a start entries are refused until the first answer, and the check fails, with its alert, only when that one has not come by then. A measurement that hangs is not started a second time beside itself; its late answer ends the fault.
  The owner reads which folder it is and that the system does not answer.
- **When the system answers with an error,** the check counts as failed, and everything holds that holds at the critical limit: the row is FAIL, and entries are refused with
  `DISK_SPACE_LOW`. The owner reads which folder it was and what the system answered, never a number of free megabytes. For this the evidence of `DISK_SPACE_LOW` (05 §5) gets
  the folder and the answer of the system, and its `free_mb` can be missing. The task that builds it writes both into the entry and gives it the words for this case.
- **For the Resume after a failed journal** (10 §2) the check passes when the disk has been measured since the start and the check is not FAIL: a warning blocks nothing (20). Before the first answer the Resume is refused.

## 10. Attended and unattended operation (REQ-REL-013, review H09, D-17)

A local machine that sleeps, shuts down, loses power or loses its network cannot run
engine-side protection. Quitting the app has the same effect, because the engine stops with it.
V2 says so plainly instead of implying otherwise: a planned stop with something open raises
`engine.stopped_with_exposure` before the app ends, and a start after a stop nobody asked for raises
`engine.unplanned_stop` (17 §3).

| Protection | Where it runs | Survives machine sleep, power loss or quitting the app? |
|---|---|---|
| Protective target sell (resting LMT) | At the broker | Yes — it stays working at the broker |
| Hard stop, shields, stop ladder, max hold, spread exits | In the engine | **No** — they act only while the engine runs |
| Broker-side stop or OCO orders | At the broker | Not used in V2.0; enabled per venue only after its native OCO is certified (26 §2) |

| Mode | Requirements | Behaviour |
|---|---|---|
| ATTENDED (default) | — | The engine inhibits nothing. Before the OS sleeps (power event), the engine raises the CRITICAL alert `system.sleep_imminent` (17 §3) naming each open position whose stops are engine-side |
| UNATTENDED_ALWAYS_ON | AC power; the engine holds an OS sleep inhibitor (`caffeinate`-equivalent assertion on macOS, `SetThreadExecutionState` on Windows, `systemd-inhibit` on Linux) | Entries are refused (`UNATTENDED_REQUIREMENTS_UNMET`) while on battery or when the inhibitor cannot be held; existing protection continues. Mains power that is not measured is a requirement that is not met: entries are refused with the same code (ADR-0058) |

The Positions page and the top bar show a permanent line while exposure is open:
"Stops run on this computer. If it sleeps or loses power, only the resting target sell at the
broker protects you." After a wake or restart, the protection sweep runs before READY
(08 §Venue connection).
