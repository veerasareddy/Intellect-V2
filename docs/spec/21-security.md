# 21 — Security

## 1. Threat model (local single-owner install)

| Asset | Threat | Control | Requirement |
|---|---|---|---|
| Broker credentials and tokens | Read from disk or logs | OS keychain only; log redaction filter on every sink | REQ-SEC-003 |
| Ability to place orders | Another local process or a web page calls the API | Bind 127.0.0.1; HttpOnly SameSite=Strict session cookie; CSRF token on every command; Origin check | REQ-SEC-002 |
| Owner account | Password guessing | Argon2id (m=64 MiB, t=3, p=1); 5 failures → 60 s lockout; optional TOTP | REQ-SEC-001 |
| Distribution | Tampered installer or update | ed25519-signed manifest, Apple notarization, Windows Authenticode; verify before install | REQ-SEC-005 |
| Other customers' data | Shipped inside a release | No database ever ships; content packs carry templates only and are signed | REQ-SEC-004 |
| Broker account | Two engines trading one account | Fencing lease per account (see §3) | REQ-SEC-006 |
| Privacy | Telemetry leaks | Opt-in, anonymous, no account numbers or prices | REQ-SEC-007 |
| Alerts | Message reaches the wrong chat | One-time pairing token bound to this install's owner; masked account numbers | REQ-ALR-004 |

## 2. Secrets

| Secret | Store | Never in |
|---|---|---|
| Broker API keys, OAuth refresh tokens, TWS settings with credentials | Keychain item `com.intellect.v2.venue.<venue>` | files, journal, databases, logs, support bundle |
| Telegram bot token, chat ID | Keychain `com.intellect.v2.alerts.telegram` | same |
| SMTP password | Keychain `com.intellect.v2.alerts.smtp` | same |
| TOTP secret | Keychain `com.intellect.v2.owner.totp` | same |
| Backup encryption key | Keychain `com.intellect.v2.backup` | same |

The support bundle runs the same redaction filter and adds a manifest of what was removed.

## 3. Fencing (REQ-SEC-006)

Each AccountAuthority takes a lease on its broker account by writing a fence marker to the
broker (IBKR: client ID claim within V2's range; REST venues: an order reference prefix
`IV2-<install_id>` plus a heartbeat file in the data directory). A second engine that sees a
live lease from another install refuses to trade that account with `ACCOUNT_FENCED`. V2 also
refuses an account that V1 is actively trading unless the owner enables it explicitly
(23-isolation).

## 4. Session

- Session lifetime 12 h (configurable 1–24 h), sliding on activity.
- Logout invalidates the session server-side.
- Commands require the session cookie, the CSRF header and an `Origin` of the Tauri shell or
  `http://127.0.0.1:8710`.
- **Prototype boundary.** The Phase 1 UI (`ui/src/data/session.ts`) keeps a mock token in
  `localStorage`, and the mock backend accepts any username and password. That exists only so
  the screens can be reviewed and is **not** this design. With the engine the session is the
  HttpOnly cookie above, issued, expired and revoked by the server; the UI holds no token and no
  secret; the 12 h lifetime is enforced server-side; broker secrets stay in the OS keychain
  (REQ-SEC-003). Going live is a separate re-authenticated command that does not survive an
  engine restart, so every start returns the live manual route to SIM (ADR-0015, REQ-DRY-001,
  scenario `RESTART_RECONCILE`). A mock session is never expected to survive the move to the engine.

## 5. Supply chain

- `cargo deny` and `npm audit` in CI; builds fail on known critical advisories.
- Lockfiles committed; reproducible release builds from the tag.
- Signing keys stored in the CI secret store, never on developer machines.
