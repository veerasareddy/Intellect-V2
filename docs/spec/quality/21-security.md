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
| Broker API keys, OAuth refresh tokens, IB Gateway settings with credentials | Keychain item `com.intellect.v2.venue.<venue>` | files, journal, databases, logs, support bundle, config bundle |
| Telegram bot token, chat ID | Keychain `com.intellect.v2.alerts.telegram` | same |
| SMTP password | Keychain `com.intellect.v2.alerts.smtp` | same |
| Owner password hash (Argon2id) | Keychain `com.intellect.v2.owner.password` | same |
| TOTP secret | Keychain `com.intellect.v2.owner.totp` | same |
| Backup encryption key | Keychain `com.intellect.v2.backup` | same |

The support bundle runs the same redaction filter and adds a manifest of what was removed.

## 3. Fencing and single instance (REQ-SEC-006, REQ-REL-016)

**One engine per broker account.** Each AccountAuthority claims its broker account by writing a
fence marker (IBKR: a client ID claim within V2's range; tastytrade: an order reference prefix
`IV2-<install_id>` plus a heartbeat file in the data directory). A second engine that sees a live
fence from another install refuses to trade that account with `ACCOUNT_FENCED`. V2 also refuses
an account that V1 is actively trading unless the owner enables it explicitly (17b §3).

**One instance per data directory.** The app takes an exclusive operating-system lock on a file
in its data directory at start, before any database is opened, and holds it for the life of the
process. A second start finds the lock, leaves a request file in the data directory and exits
without starting an engine or opening a database; the running app sees the request and brings
its window to the front and removes the request. A request file left by an earlier run is
removed at start. The headless binary takes the same lock, so it never opens a data directory
the app has open. No plugin, no socket and no other inter-process channel is used (ADR-0036).

## 4. The app bridge (REQ-SEC-002)

- **No network surface.** The engine binds no port and accepts no connection. There is no
  address a browser, a web page or another local process can call.
- **One bridge.** The UI talks to the engine only through the Tauri commands and events that
  `desktop` maps from the `api` crate (19). `desktop` holds no business logic (REQ-API-010).
- **Allowlist.** The bridge is granted to the app's own window only, and only for the operations
  of 19 that the build serves and the three transport calls of 19 §5. No capability beyond those operations is granted to the web view. The allowlist is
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
- Sign out ends the session in the engine.
- Commands are accepted only through the bridge of §4 and only while a session is open.
- **Re-authentication** (password, and TOTP when enabled) is asked again, whatever the session's
  age. This is the one list of the commands that need it; 19 §1 points here:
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
| T-SEC-001 | The stored password is an Argon2id hash with the stated parameters; the lockout applies after 5 failures; TOTP is checked when enabled |
| T-SEC-002 | The running app has no listening socket; the allowlist equals the operations of 19 that the build serves plus the three transport calls of 19 §5; a call the allowlist does not name is refused before any handler; a page from another origin cannot load in the window or call the bridge |
| T-SEC-003 | No secret appears in any file, journal record, database, log, support bundle or config bundle (scan after a full scenario run with known secret values) |
| T-SEC-004 | A release artefact contains no database file; every shipped data file is plain and versioned |
| T-SEC-005 | An installer or update whose signature or manifest does not verify is refused; an OWNER BUILD is marked as such and is absent from the update manifest |
| T-SEC-006 | A second engine on a fenced account refuses with `ACCOUNT_FENCED` and sends nothing |
| T-SEC-007 | A full scenario run with a crash makes no connection other than to the configured brokers, data provider and alert channels; the crash details are in the local logs |
