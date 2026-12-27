# 21 — Security

One owner, one machine, one desktop app with the engine inside it (ADR-0025). The engine has no
network surface of its own; what leaves the machine is broker traffic, market data and the
owner's alerts, and nothing else.

## 1. Threat model (local single-owner install)

| Asset | Threat | Control | Requirement |
|---|---|---|---|
| Broker credentials and tokens | Read from disk or logs | OS keychain only; log redaction filter on every sink | REQ-SEC-003 |
| Ability to place orders | Another local process or a web page calls the engine | The engine opens no listening socket. The UI reaches it only through the desktop shell's in-process bridge, which an allowlist limits to the app's own window and the operations of 19; a content security policy keeps foreign content out of that window (§4) | REQ-SEC-002 |
| Owner account | Password guessing | Argon2id (m=64 MiB, t=3, p=1); 5 failures → 30 s delay (REQ-UI-010); optional TOTP | REQ-SEC-001 |
| Distribution | Tampered installer or update | ed25519-signed update manifest, Apple notarization, Windows Authenticode; verified before install. A build without the owner's certificates is marked OWNER BUILD and is never offered by the updater (§6) | REQ-SEC-005 |
| The owner's accounts, trades and secrets | Shipped inside a release | No database ever ships; a release carries only plain versioned data files (templates, calendars, fee schedules, wealth plans) | REQ-SEC-004 |
| Configuration | A damaged or altered bundle is imported | Export and import use one bundle file with a checksum; an import is validated as a whole before apply; a bundle is a file, so it never holds a secret (§2) | REQ-CFG-007 |
| Broker account | Two engines trading one account | One fence per account (§3) | REQ-SEC-006 |
| Data directory | Two instances of the app writing the same data | At most one instance per data directory; a second start brings the running window to the front (§3) | REQ-REL-016 |
| Privacy | Data about the owner's trading leaves the machine | No telemetry and no crash report to any host; crash details stay in the local logs and the owner's support bundle | REQ-SEC-007 |
| Alerts | Message reaches the wrong chat | One-time pairing token bound to this install's owner; masked account numbers | REQ-ALR-004 |

## 2. Secrets

| Secret | Store | Never in |
|---|---|---|
| Broker API keys, OAuth refresh tokens, IB Gateway settings with credentials | Keychain item `com.intellect.v2.<install_id>.venue.<venue>` | files, journal, databases, logs, support bundle, config bundle |
| Telegram bot token, chat ID | Keychain `com.intellect.v2.<install_id>.alerts.telegram` | same |
| SMTP password | Keychain `com.intellect.v2.<install_id>.alerts.smtp` | same |
| The owner's sign-in, one item: the password hash and the recovery code hash (Argon2id), and the TOTP secret while TOTP is on (§5) | Keychain `com.intellect.v2.<install_id>.owner` | same. The code itself is stored nowhere |
| Backup encryption key | Keychain `com.intellect.v2.<install_id>.backup` | same |

**Every item carries the install id in its name (ADR-0045).** The journal holds that id (§5). So a data
folder never reads, replaces or deletes an item of another one: not its sign-in, not its broker access,
not its alert chat and not its backup key. The one item without an id is the marker
`com.intellect.v2.marker`, which holds no secret (§5).

The support bundle runs the same redaction filter and adds a manifest of what was removed.

**When the computer's secret store is locked, missing, refuses or does not answer (ADR-0045, ADR-0056).**

- The app's own reads and writes are the check. A call that fails is refused with
  `SECRET_STORE_UNAVAILABLE`, which says what to do, and can be tried again.
- **A write without an answer can have been done all the same (ADR-0056).** So after such a write of the owner's item
  the engine reads the item back. When it shows the new state, the change is made and answered like any other. Otherwise the command is
  refused with `SECRET_STORE_UNAVAILABLE`, which says that nobody knows yet whether the change was stored, and §5 says what
  counts until then. An `owner.create` that ends so leaves a first run, and is told only that the store does not answer (§5).
- **A read without an answer changes nothing (ADR-0056).** The computer may be asking the owner on the screen whether
  Intellect may use the store, for example after an update, and the store then answers only after the owner has. The refusal says so.
- No secret is ever put anywhere else (REQ-SEC-003). On a computer without a secret store no owner can
  be created, and the first screen says so and what to install or unlock.
- The engine never stops for it. Protection and exits go on wherever a venue is connected.
- The owner's item is read at the start, and again at each sign-in until it is read. It then stays in
  the engine's memory until the app ends, so a store that fails later blocks no sign-in.
- A venue whose secret cannot be read stays not connected, so none of its stops run; its card and the
  locked page say so (§5). The secret is read again with every attempt to connect. When the journal holds
  a position or a working order there, the alert is CRITICAL `venue.disconnected`.

## 3. Fencing and single instance (REQ-SEC-006, REQ-REL-016)

**One engine per broker account.** Each AccountAuthority claims its broker account by writing a
fence marker (IBKR: a client ID claim within V2's range; tastytrade: an order reference prefix
`IV2-<install_id>` plus a heartbeat file in the data directory). A second engine that sees a live
fence from another install refuses to trade that account with `ACCOUNT_FENCED`. V2 also refuses
an account that V1 is actively trading unless the owner enables it explicitly (17b §3).

**One instance per data directory.** The app takes an exclusive operating-system lock on a file
in its data directory at start, before any database is opened, and holds it for the life of the
process. A second start finds the lock and leaves a request file in the data directory, without
starting an engine or opening a database; the running app sees the request and brings
its window to the front and removes the request. The second start waits for that and exits. A request
file left by an earlier run is removed at start. The headless binary takes the same lock, so it never
opens a data directory the app has open. No plugin, no socket and no other inter-process channel is
used (ADR-0036).

**When the first instance does not answer (ADR-0045).** The window and the watch for the request file
start as soon as the lock is taken, before the integrity check and a migration (04 §6). So a healthy
first instance always answers, also while it updates its data. If the request file is still there after
10 seconds, the second start shows the screen of 25 §7 for this case. It never takes the lock and never
ends the other process. The new process of a Restart is not a second start: it waits up to 30 s for the
lock and leaves no request (08 T-FSM-325, T-FSM-326).

**When the lock file is taken away while the app runs (ADR-0056).** Somebody can delete or replace `instance.lock` by hand.
A second Intellect could then start on the same data. So the watch for the request file, which looks into this folder
anyway, also compares the file under that name with the one that this process holds. When there is none, or another one,
no new exposure is taken until the app is started again (`INSTANCE_LOCK_LOST`, 16 §7), and CRITICAL
`engine.instance_lock_lost` says so. Exits, protection and cancels go on. The app does not make the file again: a second
Intellect could hold the new one already.

## 4. The app bridge (REQ-SEC-002)

- **No network surface.** The engine binds no port and accepts no connection. There is no
  address a browser, a web page or another local process can call.
- **One bridge.** The UI talks to the engine only through the Tauri commands and events that
  `desktop` maps from the `api` crate (19). `desktop` holds no business logic (REQ-API-010).
- **Allowlist.** The bridge is granted to the app's own window only, and only for the operations
  of 19 that the build serves and the four transport calls of 19 §5: `subscribe`, `unsubscribe`, `resync` and
  `heartbeat` (ADR-0055). No capability beyond those operations is granted to the web view. The allowlist is
  enforced by the shell, not only written down: a call that it does not name, from any window,
  is refused before it reaches a handler, and a test proves it (T-SEC-002). A topic is
  carried so that the window needs no general event permission (the "events" of REQ-API-010 are
  the topics of the contract, whatever carries them). The first spike of M0 proves
  both points before the bridge is built (ADR-0036).
- **Content security policy.** The window loads only the assets bundled in the app: no remote
  script, style, font, frame or connection, no inline script, and no navigation to another
  origin. The UI makes no request to any network host (REQ-UI-043). A development build also
  allows the UI dev server on `127.0.0.1:5373` (17b §3); a release build has no such entry.

## 5. Owner session and re-authentication

- The owner signs in to the app (REQ-SEC-001). The session is held by the engine, in the app
  process; the web view stores no token and no secret.
- Session lifetime 12 h (configurable 1–24 h), sliding on activity. When it ends the app locks
  and asks for the password again. Locking, like closing the window, never stops the engine:
  protection and exits keep running (REQ-REL-004).
- **What activity is (ADR-0056).** A command of the owner, or a question that a page asks because the owner did something. What
  a page asks by itself is none: every question about the market, a question that a page repeats or asks again after a
  silence of the link, the heartbeat, and any message of a topic. Otherwise a page that is left open would never lock.
- Sign out ends the session in the engine.
- Commands are accepted only through the bridge of §4 and only while a session is open, except the
  ones 19 §1 names for the locked app. Quit from the tray on a locked app therefore asks for the password
  first and then for the confirmation; while no owner exists it asks nothing (19 §4).
- **Sign-in asks for the password, and for the TOTP code when TOTP is on.** There is no username: an
  install has one owner (REQ-G-002). The display name is shown only after sign-in.
- **Re-authentication** (password, and TOTP when enabled) is asked again, whatever the session's
  age. This is the one list of the commands that need it; 19 §1 points here:
  - changing how the owner signs in: `owner.set_password`, `owner.set_totp` and
    `owner.new_recovery_code`;
  - Go Live: `mode.go_live` (REQ-DRY-010);
  - Resume from HALTED: `safety.resume` (REQ-SAF-002);
  - approving a strategy version for live entries: `studio.approve_live` (REQ-RSH-006);
  - restoring an archived definition: `studio.restore` (REQ-STU-010, 19 §4);
  - recording the owner's resolution of an UNKNOWN order: `orders.owner_resolution` (REQ-A-026);
  - opening, adjusting, resetting or repairing the book of a wealth plan: `wealth.adjust`, because
    it can raise the stage capital that bounds an automated entry (15 §6, 30 §3a, ADR-0042);
  - a `config.apply` or a `config.rollback` whose result raises a risk limit (REQ-RSK-008),
    sets the live manual route to `ACCOUNT` (REQ-DRY-009) or enables automatic buyback
    (REQ-SPR-012). A `config.import` only makes a draft; applying it is a `config.apply`.
- Going live does not survive an engine restart, so every start returns live Auto Dry Run to ON
  and the live manual route to SIM (ADR-0015, REQ-DRY-001, scenario `LIVE_STARTS_IN_DRY_RUN`).
- **Prototype boundary.** The UI prototype in `ui/` signs in against simulated data and accepts
  any password. That exists only so the screens can be reviewed and is **not** this design. It
  goes away screen by screen as each screen moves to the engine (ADR-0028); no prototype session
  is expected to survive that move.

**The owner and the first run (ADR-0045).**

- **The journal alone says whether an owner exists,** and in the same way whether a broker is linked or
  a channel is paired. First run means: the journal is readable and holds no owner. Nothing else is a
  first run.
- **`owner.create` draws a new install id from the id source** (a UUIDv7, 05 §1), writes the owner's item
  under it, and then the journal record that holds it. The record is what counts: a stop in between is
  still a first run, and the next try draws a new id. The item left behind opens nothing. The id never
  changes, and a copy or a backup of the folder keeps it. Once an owner exists the command is refused with
  `OWNER_EXISTS`.
- `owner.create` is also accepted while the platform is HALTED, because a Resume needs an owner. While
  the journal cannot commit it is refused with `HALTED_RESUME_REQUIRED`, and the screen says to quit and
  open the app again.
- **A new data folder opens no old one.** Its owner gets an item of their own, and an old folder that is
  put back asks for its own password as before. The limit of this: whoever uses this account of the
  computer and changes the files or the secret store by hand is held back by nothing in the app.
- **The marker** says only that an owner was once created on this computer. It is written after the
  record. A first run that finds it says: "Intellect was set up on this computer before. If your records
  are missing, quit and put the data folder back. If you moved it away on purpose, go on." It asks nothing, and a marker that cannot be read or
  written changes nothing.
- **A database that fails its integrity check is never a first run.** The platform is HALTED (04 §6), and
  sign-in works as always while the install id can be read. No Resume ends this halt, so the page then says
  what 25 §7 says for a damaged database. When the id cannot be read, no engine starts
  (25 §7), as on a database of a newer build (25 §5).
- **One data folder and one secret store belong to one user account of the computer.** Another person
  in the same account meets the locked app. Another account of the computer has its own folder, its own
  store and its own first run; a broker account is still traded by one engine only (§3).

**Password, code and attempts (ADR-0045).**

- A new password has 12 to 128 characters of any kind and is typed twice; the engine compares the two.
  There is no other rule.
- TOTP is switched by `owner.set_totp` only. Switching on needs the password and a first valid code,
  and only then is the secret stored. Switching off needs the password and a current code, and removes
  the secret. A code is accepted once.
- The engine counts every wrong password, TOTP code and recovery code together, in memory, at sign-in
  and at re-authentication. From the fifth in a row on, each one starts a wait of 30 s, in which an entry
  is refused unread. The wait never grows and is never a lock-out, and an open session goes on. A correct
  entry or a restart of the app clears the count.
- **The owner's item is what counts.** After `owner.create`, every change to the sign-in (a password, a
  confirmed code, TOTP) is one write of the whole item, and the journal record follows it. The item alone
  says whether TOTP is on. A record that cannot be made durable is missing from the history and changes
  nothing else, so signing in and every one of these changes also work while the platform is HALTED.
- **The one exception: nobody knows whether a change was stored (§2, ADR-0056).** The state before it and the state after it then
  both count, for signing in, for re-authentication and for a recovery.
  - **Each counts as a whole:** its password, its recovery code and its TOTP. An entry is correct when it fits one of them. A
    password of the one with the TOTP of the other, or without the TOTP that its own state asks for, is wrong.
    `totp` of `system.status` is true when one of them has TOTP on, and the page then lets the code be left empty.
  - **It ends** when the item shows the newest state, when a later change is stored, or when the app starts again. Then the item
    alone counts. An item that shows a state in between ends only those before it, and one that shows the oldest ends nothing,
    because a write can still arrive. The item is asked for again at every such entry, but no entry waits for the store:
    without an answer it is judged by the states that count.
  - **A later change** is made to the newest state, whichever state its entry fits, so nothing that the owner has changed comes
    back. When it gets no answer either, its state counts beside the others. At most three states count: a further change is
    then refused before anything is written, and is told only that the store does not answer.
  - **The record** of the change is made when the new state is seen.
  - **A recovery** whose outcome is not known ends an open session and returns the live environment to its start-safe state
    (16 §4a) at once. When it is seen only later that a recovery was stored, a session that was opened with the old password ends,
    and one that was opened with the new password goes on. Its alert says when Intellect found it (ADR-0057).
  - **When nothing was stored (ADR-0057).** The store says "there is none" or "it refused", and the item read back is the old one: then
    the write has ended and nothing was stored. Only a write without an answer, or an item that cannot be read, leaves it unknown.
  - **No try is counted (ADR-0057)** for a change that waits behind another one, or for the one that is refused because three states count already.

**The recovery code (ADR-0045).** It is the one way back from a forgotten password or a lost TOTP device.

- It holds 24 characters of the base32 alphabet from the operating system's random source; case, spaces
  and hyphens do not count. The screen says to write it down and to keep it away from this computer.
- **A code counts from the moment the owner confirms it** with `owner.confirm_recovery_code`. Until then it
  is held in memory only, and the code before it works on. While nobody knows whether the confirmation was stored, both
  codes count (above, ADR-0056).
- `owner.create` shows the first one. While no code is confirmed, and after a code was used, each sign-in
  offers a new one. "Later" closes that screen and changes nothing. So neither a crash nor a closed window
  locks anyone out. A signed-in owner makes a new one at any time with `owner.new_recovery_code`.
- `owner.recover` takes the code and a new password. It sets the password, switches TOTP off and opens no
  session. It returns the live environment to its start-safe state (16 §4a), is journaled and is alerted
  on every channel. The code never serves for Go Live, Resume or any other command. A used code never works again; only
  while nobody knows whether the recovery was stored does it still count (above, ADR-0056).
- **When neither the password nor the code is left, or the store itself is lost,** there is no way into
  this install until a restore has its text (25 §8). First cancel the resting orders and close the open
  positions in the broker's own app. Quit asks for the password, so end Intellect with the computer's own
  means or restart the computer. Then move the data folder away, keep it, and start again with a new one.

**No sign-in problem touches an exit (ADR-0045).** Stops, shields, targets and running exits need no
session. The locked page says what is true at that moment (`stops` of 19 §4), and nothing more:

- "Stops and exits are running. They need no sign-in." only when the start has finished and every linked
  and enabled broker is connected;
- "{Broker} is not connected. Its stops do not run." for each one that is not;
- "Your broker is not watched." while a session is played and a broker is linked (33 §5);
- when the start has not finished, or was HALTED before it finished: that no stop is judged now and that
  positions must be watched at the broker (04 §6).

Wherever a text of the app sends the owner to close a position at the broker, it first says to cancel the
resting orders there. A resting sell that fills later would sell what is already gone.

## 6. Supply chain and signing

- `cargo deny` and `npm audit` in CI; builds fail on known critical advisories.
- Lockfiles committed; reproducible release builds from the tag.
- Signing keys stored in the CI secret store, never on developer machines.
- **Signed releases.** The update manifest is signed with the project's ed25519 key from the
  first release. Installers are signed with the owner's Apple and Windows certificates when they
  exist. The updater verifies the manifest and the installer before it installs anything.
- **OWNER BUILD.** A build made without the owner's certificates is marked OWNER BUILD wherever
  its version is shown, and the updater never offers it. Whether V2.0 ships such builds, and
  until when, is the owner's decision D-42.

## 7. Tests

| Test | Proves |
|---|---|
| T-SEC-001 | The stored password and the stored recovery code are Argon2id hashes with the stated parameters; the delay applies from the fifth failure in a row, counts every kind of entry, never grows and is cleared by a correct entry or a restart; TOTP is checked when enabled, is stored only after a first valid code, and a code is accepted once; every rule of §2 and §5 for the first run, the store and the recovery code (scenario 104 of 26); the app ends, another data folder gets its own owner, broker, alert chat and backup key and removes them again, and the first folder comes back → no item of it was read, replaced or deleted, and only its own password opens it |
| T-SEC-002 | The running app has no listening socket; the allowlist equals the operations of 19 that the build serves plus the four transport calls of 19 §5; a call the allowlist does not name is refused before any handler; a page from another origin cannot load in the window or call the bridge |
| T-SEC-003 | No secret appears in any file, journal record, database, log, support bundle or config bundle (scan after a full scenario run with known secret values) |
| T-SEC-004 | A release artefact contains no database file; every shipped data file is plain and versioned |
| T-SEC-005 | An installer or update whose signature or manifest does not verify is refused; an OWNER BUILD is marked as such and is absent from the update manifest |
| T-SEC-006 | A second engine on a fenced account refuses with `ACCOUNT_FENCED` and sends nothing |
| T-SEC-007 | A full scenario run with a crash makes no connection other than to the configured brokers, data provider and alert channels; the crash details are in the local logs |
