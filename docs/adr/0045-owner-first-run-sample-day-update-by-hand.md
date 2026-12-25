# ADR-0045 — Owner, first run, sample day, update by hand

**Status:** Accepted — owner decisions D-50 (CR-76, CR-81, CR-84), D-54 (CR-143, CR-144, CR-145, CR-148 …
CR-152, CR-154 … CR-156, CR-183) and D-64 (TOTP in M2). **The owner renewed the freeze with this record on
2026-12-24** (decision D-66). It also writes three points that have no row of their own: the self-check
once a login exists, two missing reason codes, and what an update does to stored settings.
**Rests on:** ADR-0025 (engine inside the app), ADR-0031 (storage), ADR-0036 (self-check, backups need a
record of their own), ADR-0040 (a newer database is refused), ADR-0044 (flat, the planned stop, its mark).
**Changes the wording of four requirements:** REQ-SEC-001, REQ-REL-003, REQ-REL-009 and REQ-UI-010.
**Adds one:** REQ-UI-060. None is retired. One setting leaves 18: `owner.totp_enabled`.
**Keeps unchanged:** the secret store as the only place of a secret, the Argon2id parameters, the
session of 12 hours, the start-safe rule, the fence of a broker account, the updater's own steps.

## Context
M1 brings the first login. The frozen text names an owner, a first run and a session player, and leaves
open what happens when something is missing: the secret store, the password, the broker, the next build. A
person who is not technical must get from the installer to a working screen in a few steps, and no fault on
that way may take the exits of an open position from them.

## Decision

1. **The journal alone says whether an owner exists, and every secret belongs to one install (CR-149; 21 §2,
   §5).** `owner.create` draws an install id. The journal holds it, and every item of the secret store has it
   in its name. So a second data folder cannot reach the sign-in, the broker access, the alert chat or the
   backup key of the first. A marker without a secret lets a first run say that an earlier install exists. A
   database that fails its check is never a first run. `owner.create` works while HALTED.
2. **The secret store may fail; the engine does not stop for it (CR-148; 21 §2, 25 §9).** A failure has a
   code, a plain sentence and a retry, never a file in its place. What was read once stays in memory. A
   venue whose secret cannot be read stays not connected. Doctor gains one row.
3. **Password, attempts and TOTP (CR-84, CR-150, CR-152; 21 §5, 19 §4).** Login asks for the password and,
   when it is on, the TOTP code; there is no username. All wrong entries are counted together, in memory;
   from the fifth in a row each one starts a wait of 30 seconds that never grows and is never a lock-out.
   Password and recovery code are changed in the section "Sign-in" of Config (25 §2). **TOTP is built in
   M2, before the first broker is linked (D-64):** it needs two more crates and guards nothing in M1.
4. **One item and one recovery code (CR-151; 21 §5).** The two hashes and the TOTP secret are one item,
   written at once, and the item is what counts. A code sets a new password, switches TOTP off and serves for
   nothing else. It works until the owner has confirmed the next one, and while one is due each sign-in
   offers it. When password and code are both gone, or the store itself, positions are closed at the broker
   and a new data folder begins.
5. **First run is a password, a code and a list (CR-154; 25 §2, 28 F1).** The set-up list is a screen before
   the Dashboard. Every line is optional and reads served state. It comes back at every start until the
   owner dismisses it. Leaving it, or loading a session, ends the first run for the rule of 16 §4a.
6. **An app without a broker is complete, not faulty (CR-155; REQ-UI-060, 28 F1a).** A page that is empty
   because something is not set up yet says so and links to the next step.
7. **One synthetic sample day ships with the app (CR-156; 33 §3 and §5, 04 §9, 25 §6).** It is played by the
   session player, labelled SYNTHETIC wherever it shows. Playing any session needs every linked account
   flat, connects no broker and says so, and writes to a scratch folder only. Entering is a Restart onto the
   session, and leaving is a Restart into a normal start. The sample day plays the shipped templates or, when
   the owner chooses so, their own ACTIVE strategies and settings; its results are never evidence.
8. **Starting capital is typed, never proposed (CR-76; 33 §5, 30 §3, 19 §4).** A run without it is refused.
   Without a linked account and without a run there is no equity, and an entry is refused with `NO_EQUITY`.
9. **An update by hand protects the data, not the program (CR-145; 25 §5, 08 §Update by hand, 10 §10).** The
   new build copies, migrates in one transaction and checks, before a venue connects and before it journals
   anything. The check also tries whether the stored settings can be brought over. When it fails, the copy is
   put back and the screen names the build to install again. The copy stays until a build that started after
   it has journaled its version. The owner needs the earlier installer at hand before the update.
10. **Backups are built in M2 (CR-81; 27).** M1 changes the schema before that, so a migration makes one plain,
    checked copy first (10 §5). The second place, the recovery key and the drill stay with the M7 list.
11. **The window comes first, and says so when no engine can start (CR-144; 04 §6, 21 §3, 25 §7).** It opens
    with the lock, before the check and the migration, so a healthy app always answers a second start. When
    none answers for 10 seconds, the second start says that stops may not be running and to check at the
    broker. It never takes the lock and never ends the other process. The order of the first records of a
    start is written once, in 04 §6 step 1. `emergency.log` is preallocated at first run.
12. **The self-check signs in like a person (CR-143 and the point on the login; 25 §4).** It creates a throwaway
    owner on its temporary folder, with a stand-in for the secret store that only this mode uses. From M1 it
    opens every built page in the real window of each system. An exit report says which systems a person saw.
13. **The session of the day and the truth about stops come from the engine (CR-183; 19 §4, 21 §5).** The
    locked page says that stops run only while they do, and names each broker that is not connected.
14. **Fourteen reason codes get their entry (05 §5).** Two of them answer what M0 could not: `ENGINE_STOPPED`
    and `CONFIG_NOT_READABLE`.
15. **Stored settings after an update (25 §5).** The owner's own values stay, and a start whose build does not fit
    the stored settings journals a version that says what changed. ADR-0047 writes the rule itself in 18.
16. **Three crates for M1 (02).** Licences are read from the crate's own manifest where it was at hand:

    | Crate | For | Why this one | Licence |
    |---|---|---|---|
    | `argon2` 0.6.0 (RustCrypto) | The hash of the password and of the recovery code (REQ-SEC-001) | No crate in `Cargo.lock` computes Argon2id. It uses the same `digest` 0.11 as our `sha2`. Without its default features it brings four crates: `blake2`, `base64ct`, `ctutils`, `cmov` | `ctutils` and `cmov`: Apache-2.0 OR MIT. **Not proven yet** for `argon2`, `blake2` and the `base64ct` it needs (1.7 or later) |
    | `getrandom` 0.4.4 | The salts and the recovery code, from the operating system | In `Cargo.lock` through `uuid` | MIT OR Apache-2.0 |
    | `toml` 1.2.3 | Reading the data files of `content/` (04 §9) | In `Cargo.lock` through Tauri | MIT OR Apache-2.0 |

    The task that adds them runs `cargo deny`, which refuses a licence that `deny.toml` does not list. Nothing
    in `deny.toml` is changed for them here.

## Every case once

| Case | Answer | Where |
|---|---|---|
| Secret store locked, missing or refusing at first run | No owner is made; the screen says what to unlock or install, and tries again | 21 §2 |
| The same at a later start | The app runs, but a broker whose secret cannot be read is not connected and its stops do not run; the locked page says so | 21 §2, §5 |
| Password forgotten, or TOTP device lost | The recovery code | 21 §5 |
| Recovery code used, never written down, or its screen closed by a crash | The next sign-in offers a new one; the earlier one works until that is confirmed | 21 §5 |
| Neither password nor code | Close at the broker, then a new data folder | 21 §5 |
| A second person at the same computer | The locked app; a data folder of their own opens nothing of the owner's | 21 §5 |
| The database is damaged | HALTED, and sign-in works; no engine when not even the install id can be read | 21 §5, 25 §7 |
| A migration or its check fails | The data is as before; the screen names the build and the positions | 25 §5 |
| The copy cannot be put back | The copy stays, no engine starts, the screen names the file and the next step | 25 §5 |
| An older build finds a newer database | It refuses, changes nothing and names the build that is needed | 10 §10 |
| No engine can start | The start screen with cause and next step | 25 §7 |
| Leaving the sample day | "Leave", at any moment, also on the locked page | 33 §5 |
| Closing or crashing in the middle of it | The next start is a normal start | 33 §5 |
| No broker at all | A simulator with a next step on every page | 28 F1a |

## The requirements

**REQ-SEC-001.** Old words:

> The owner login SHALL use an Argon2id password hash with optional TOTP.

New words: the same sentence, followed by

> The owner SHALL be able to change the password with re-authentication. A recovery code, shown once when it is made and kept only as an Argon2id hash, SHALL be the only way to set a new password without the old one; it SHALL switch TOTP off and SHALL serve for no other command. A code SHALL work from the owner's confirmation until the confirmation of the next one; WHEN no code is confirmed or the code was used, each sign-in SHALL offer a new one.

**REQ-REL-003.** The old sentence stays for the updater. Added:

> WHEN the owner installs a build by hand, keeping to flat or market closed is the owner's step; the app SHALL back up, migrate and check the data before any venue connects, and WHEN that fails SHALL put the data back, send nothing and name the build to install again, which the owner installs.

**REQ-REL-009.** "data entitlements and token expiry" becomes "data entitlements, token expiry and the OS keychain".

**REQ-UI-010.** Old words:

> The Login page SHALL ask for username, password and, WHEN enabled, a TOTP code; after 5 failed attempts it SHALL delay further attempts by 30 s and say so; on first install it SHALL run the first-run wizard once (owner, mode, brokers, alerts, starter templates).

New words:

> The Login page SHALL ask for the password and, WHEN enabled, a TOTP code, and for no username; after 5 failed attempts it SHALL delay further attempts by 30 s and say so; it SHALL offer the recovery code (REQ-SEC-001), SHALL say that stops and exits run without a sign-in only while they do run, and SHALL name each linked broker that is not connected. On first install it SHALL ask for a new password, show the recovery code once, and then show the first-run set-up list (sample day, starter templates, brokers, alerts) before the Dashboard, at every start until the owner dismisses it.

**REQ-UI-060** (new):

> WHEN a page has nothing to show because something is not set up yet (no broker linked, no definition, no session played), it SHALL say so and SHALL name and link the next step; a broker that was never linked SHALL be shown as not linked, never as a fault (REQ-G-003, ADR-0045).

## Readings

1. **Password length.** CR-150 asks for a minimum and gives none. 12 characters, at most 128, and no other
   rule: a short sentence passes, and the store sits on the owner's own computer.
2. **The recovery code** has 24 base32 characters, about 120 bits. It is hashed like the password, so no new
   cryptography is used.
3. **No exit button on the locked page.** It was considered, because a person who cannot sign in cannot
   flatten. It is not taken: anyone at the computer could then sell. Stops and exits run without a
   sign-in, the wait is never a lock-out, and the broker's own app is always open to the owner.
4. **The install id is drawn with the owner, not at the first start.** A copy of the folder from before the
   owner existed would otherwise bring the same id back, and with it the way around the sign-in.
5. **HALTED refuses a session.** A fault must be seen and ended first. DEGRADED does not refuse it, because an
   install without a broker may never leave that state.
6. **Entering and leaving a session is a Restart.** ADR-0044 allows no lighter way to start. The cost: the
   owner signs in again each time, and inside the session window of REQ-API-007 confirms once. The stop of a
   run waits for nothing of the run, because its clock stands still.
7. **The sample day must show something.** The file is made so that the shipped rules find a trade and a
   refusal in it. This changes data that is invented anyway, never a rule (REQ-SIG-018). The typed capital
   still decides: at the shipped 1% risk an option at 4.00 needs $40,000 for one contract. An entry that is
   refused for it names that capital afterwards; the field for the capital stays empty.
8. **Backups in M2 and not in M1.** Until M2 the journal holds simulated results only. From M2 it holds what a
   broker did, and the sessions that a later approval counts.
9. **The copy before a migration is plain.** The database beside it is plain and holds no secret. Encryption
   needs the backup record (ADR-0036), and a migration cannot wait for it.
10. **Ten seconds** for the second start. The running app looks for the request every 200 ms, from the moment
    it holds the lock, so an app that lives answers well inside it.
11. **The way out of a failed update is the owner's choice (a) of CR-145,** as the decision sheet records it.

12. **Settled when the four records were joined.** Without a linked account every entry is refused with
    `NO_EQUITY`, a manual one too, so an install without a broker trades only in a played session. A played
    session is always paper, Dry Run ON and route SIM. The sample day counts as a stored session for
    Preview. Whether a session may be loaded is judged again when the old process is about to end.

## Consequences

- **What M0 built changes:** in `desktop/src/lifecycle.rs` the engine starts before the window and the
  watcher, and a second start exits at once; `Engine::start` (`crates/runtime/src/engine.rs`) and
  `JournalWriter::start` (`crates/storage/src/journal.rs`) take the lock, migrate and check in one call, and a
  failed check ends the start instead of leading to HALTED; a migration runs without a copy
  (`crates/storage/src/open.rs`); the self-check has no owner (`desktop/src/self_check.rs`); the start screen
  names no next step (`ui/src/app/StartScreen.tsx`).
- The Login page loses its username field and its own clock when it moves to the contract. Until then the
  mock is not changed, and `docs/ui/PAGES.md` records both.
- Every page gains a sentence and a link for its empty state, on pages the owner has approved.
- Six operations and three crates are added (point 16), and no service and no setting.
- An owner who loses the password and the code loses the way into the install until a restore exists. The
  screen that shows the code says so.

## What stays open

- **To be measured in M1, on the three systems:** writing, replacing and deleting a store item after a
  restart and after an update, on an unsigned build, and on Linux without a secret service; what each
  installer does over a running app with a hidden window; the lock and the durable commit in a synchronised
  or managed folder; the smallest window in which the screens hold; the size of the sample day.
- **The two crates of TOTP** are named by a record before M2 builds it (point 3).
- **Restore** has no text (CR-193, CR-194). Until it has, a newer database and a lost store have only the ways
  written here. The record on backups must let a backup name its install id, because its key is stored under it.
- **Alerts.** A password reset needs a key of its own in 17.
