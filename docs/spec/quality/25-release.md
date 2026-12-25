# 25 — Release

One desktop app, one installer per target, one release channel. The engine is inside the app
(ADR-0025), so there is nothing else to install, start or keep in step.

## 1. Installers (REQ-G-001, ADR-0025)

| Target | Artifact | Signing |
|---|---|---|
| macOS arm64 | `.dmg` | Developer ID + notarization |
| Windows x64 | `.msi` | Authenticode |
| Linux x64 | `.AppImage`, `.deb` | ed25519 detached signature |

- Each installer is the Tauri app and nothing else. It registers no service, no launch agent
  and no system unit, and opens no port.
- The engine runs inside the app (REQ-REL-004). Closing the window hides it; the engine keeps
  running. Quitting while any position or working order exists needs a confirmation that names
  what rests at the broker and what stops with the engine; inside the session window of
  REQ-API-007 a quit or restart always needs it.
- At most one instance runs per data directory; a second start brings the running window to the
  front (REQ-REL-016).
- A build without the owner's certificates is marked OWNER BUILD and is never offered by the
  updater (REQ-SEC-005, 21 §6, D-42). Until D-42 is decided, an OWNER BUILD is updated by
  installing the next build by hand.
- The headless binary of ADR-0025 (replay, backtest, projection rebuild, Doctor, CI smoke tests)
  is built from the same commit. It is not a trading service and installs nothing.

## 2. First run (REQ-REL-005)

1. Create the owner (display name, password, optional TOTP).
2. Environment = paper; live Dry Run = ON.
3. Optionally link brokers (each stored in the keychain; connection tested).
4. Optionally pair Telegram and verify email.
5. Optionally install the starter templates: scanner, OSS, VOG and strategy definitions from
   `content/templates/`, as ordinary definitions marked TEMPLATE (REQ-STU-017). Nothing is
   installed silently.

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
directory it is given and never on the owner's. From M1 the app has a login: the M1 task list
states how the self-check runs without weakening the owner session.

## 5. Update on the owner's machine (REQ-REL-003)

Follows the update state machine (08): offered → the owner starts it → download and verify →
wait for a safe window (every account flat, or market closed) → backup → migrate → health check
(engine boots, journal replays, projections match, venues connect) → active. A failure at
migrate or health check restores the previous binary and the backup automatically, then reports
`update.rolled_back`. The UI shows "What's new" after a successful update (REQ-REL-010).

- An update is refused while the platform is DEGRADED or HALTED (16 §7). The block of a wealth plan
  alone does not refuse it, because an update may repair the fault (ADR-0042). A wealth drift that stood
  before the update does not fail its health check.
- Database migrations are forward-only and run only after a successful backup (REQ-REL-012,
  10 §10).
- UI and engine are one app built from one commit. The UI types are generated from the `api`
  crate and CI fails when they differ (REQ-API-008), so a release cannot hold a UI and an engine
  that disagree on the contract.

## 6. Data shipped inside the app (REQ-SEC-004)

- Templates, calendars, fee schedules, instrument definitions and wealth plans are plain,
  versioned data files under `content/`, shipped inside the app. No release ships a database.
- Starter scanners and strategies are installed once from `content/templates/`. An app update
  never overwrites or re-adds one the owner has edited, paused or archived (REQ-STU-017).

## 7. Data directory (ADR-0031)

```
<app data>/IntellectV2/
├── instance.lock    locked by the running engine: one instance per data directory (21 §3)
├── raise.request    left by a second start; the running app raises its window and removes it
├── intellect.db     the journal (the only truth) and its projections
├── market.db        bar cache; refilled from the provider at any time
├── emergency.log    risk-reducing commands when the journal cannot commit
├── recordings/      recorded quotes, by session date and instrument
├── backups/         encrypted copies of intellect.db
└── logs/            redacted text logs
```

`<app data>` is `~/Library/Application Support` (macOS), `%APPDATA%` (Windows) and
`~/.local/share` (Linux). The app creates the directory on first run; the installer writes
nothing into it. Tables, writers and retention are in 10. Secrets are not here: they stay in
the OS keychain (REQ-SEC-003).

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
| Disk free. The report lists the sizes of `intellect.db`, the backups and the recordings (10 §5) | > 2 GB | > 512 MB | ≤ 512 MB |
| Broker reachability | all linked venues READY | one DEGRADED | any DOWN |
| Data entitlements | options quotes live | delayed | none |
| Token expiry | > 48 h | < 48 h | expired |
| Power / sleep | AC power, sleep inhibited (UNATTENDED) or owner present (ATTENDED) | battery | slept or lost power during a session with open exposure |
| Engine | running | restarted today | not running (reported by the headless Doctor) |

## 10. Attended and unattended operation (REQ-REL-013, review H09, D-17)

A local machine that sleeps, shuts down, loses power or loses its network cannot run
engine-side protection. Quitting the app has the same effect, because the engine stops with it.
V2 says so plainly instead of implying otherwise.

| Protection | Where it runs | Survives machine sleep, power loss or quitting the app? |
|---|---|---|
| Protective target sell (resting LMT) | At the broker | Yes — it stays working at the broker |
| Hard stop, shields, stop ladder, max hold, spread exits | In the engine | **No** — they act only while the engine runs |
| Broker-side stop or OCO orders | At the broker | Not used in V2.0; enabled per venue only after its native OCO is certified (26 §2) |

| Mode | Requirements | Behaviour |
|---|---|---|
| ATTENDED (default) | — | The engine inhibits nothing. Before the OS sleeps (power event), the engine raises the CRITICAL alert `system.sleep_imminent` (17 §3) naming each open position whose stops are engine-side |
| UNATTENDED_ALWAYS_ON | AC power; the engine holds an OS sleep inhibitor (`caffeinate`-equivalent assertion on macOS, `SetThreadExecutionState` on Windows, `systemd-inhibit` on Linux) | Entries are refused (`UNATTENDED_REQUIREMENTS_UNMET`) while on battery or when the inhibitor cannot be held; existing protection continues |

The Positions page and the top bar show a permanent line while exposure is open:
"Stops run on this computer. If it sleeps or loses power, only the resting target sell at the
broker protects you." After a wake or restart, the protection sweep runs before READY
(08 §Venue connection).
