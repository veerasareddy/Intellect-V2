# 25 — Install, Update, Release

## 1. Installers (REQ-G-001)

| OS | Artifact | Signing | Engine service |
|---|---|---|---|
| macOS arm64, x64 | `.dmg` | Developer ID + notarization | launchd `com.intellect.v2.engine` (LaunchAgent) |
| Windows x64 | `.msi` | Authenticode | Windows Service `IntellectV2Engine` |
| Linux x64, arm64 | `.AppImage`, `.deb` | ed25519 detached signature | systemd user unit `intellect-v2-engine.service` |

The Tauri shell starts the UI; the engine runs as the OS service and keeps running when the
window closes (REQ-REL-004). The UI is also reachable in a browser at `http://127.0.0.1:8710`.

## 2. First run (REQ-REL-005)

1. Create the owner (display name, password, optional TOTP).
2. Environment = paper; live Dry Run = ON.
3. Optionally link brokers (each stored in the keychain; connection tested).
4. Optionally pair Telegram and verify email.
5. Optionally import the starter content pack (instrument registry, scanner, OSS, VOG and
   strategy templates, wealth ladders). Nothing is imported silently.

## 3. Release pipeline (REQ-REL-001, REQ-REL-002)

```
git tag v2.4.1 → CI
  ├─ cargo fmt --check, clippy -D warnings, cargo deny
  ├─ cargo test (unit, property, golden, replay), criterion gates
  ├─ ui: typecheck, lint, vitest, playwright
  ├─ node scripts/check-spec.mjs
  ├─ build matrix: macOS arm64/x64, Windows x64, Linux x64/arm64
  ├─ sign + notarize
  ├─ publish artifacts + release notes (from conventional commits)
  └─ update channel manifest (signed) with rollout percentage
```

Channels: stable, beta, nightly. Rollout 10% → 50% → 100% over at least 48 h for stable; the
owner of the release can pause or roll back the manifest.

## 4. Update on the customer's machine (REQ-REL-003)

Follows the update state machine (08): download and verify → wait for a safe window (every
account flat, or market closed) → backup → migrate → health check (engine boots, journal
replays, projections match, venues connect) → active. A failure at migrate or health check
restores the previous binary and the backup automatically, then reports
`update.rolled_back`. The UI shows "What's new" after a successful update (REQ-REL-010).

UI and engine ship as one versioned bundle; the UI checks the engine's contract version on
connect and refuses to run against a mismatch with a clear message.

## 5. Content packs (REQ-REL-006)

- Signed, versioned bundles: instrument registry, scanner/OSS/VOG/strategy templates, wealth
  ladders, alert templates.
- Import creates **drafts**; the owner applies them through the normal config flow.
- A pack never overwrites a field the owner has edited; conflicts are shown as a diff.

## 6. Backups and support (REQ-REL-007, REQ-REL-008)

- Encrypted daily backup at 17:30 in `owner.timezone` (configurable), keep 14; extra backup before each update.
- One-action restore.
- Support bundle: redacted logs (last 3 days), config versions, journal extract for the
  selected trades, Doctor report, versions. Shown to the owner before saving.

## 7. Doctor (REQ-REL-009)

| Check | PASS | WARN | FAIL |
|---|---|---|---|
| Clock drift (NTP) | < 100 ms | < 1 s | ≥ 1 s |
| Disk free | > 2 GB | > 512 MB | ≤ 512 MB |
| Broker reachability | all linked venues READY | one DEGRADED | any DOWN |
| Data entitlements | options quotes live | delayed | none |
| Token expiry | > 48 h | < 48 h (Schwab 7-day refresh) | expired |
| Power / sleep | AC power, sleep inhibited (UNATTENDED) or owner present (ATTENDED) | battery | slept or lost power during a session with open exposure |
| Engine service | running | restarted today | not running |

## 8. Licensing (REQ-REL-011)

A `License` interface exists with one implementation, `Unlicensed`, which grants every
feature. A signed license file implementation can be added later without touching callers
(ADR-0010).

## 9. Attended and unattended operation (REQ-REL-013, review H09, D-17)

A local machine that sleeps, shuts down, loses power or loses its network cannot run
engine-side protection. V2 says so plainly instead of implying otherwise.

| Protection | Where it runs | Survives machine sleep or power loss? |
|---|---|---|
| Protective target sell (resting LMT) | At the broker | Yes — it stays working at the broker |
| Hard stop, shields, stop ladder, max hold, spread exits | In the engine | **No** — they act only while the engine runs |
| Broker-side stop or OCO orders | At the broker | Not used in V2.0; enabled per venue only after its native OCO is certified (26 §2) |

| Mode | Requirements | Behaviour |
|---|---|---|
| ATTENDED (default) | — | The engine inhibits nothing. Before the OS sleeps (power event), the engine raises CRITICAL `doctor.warning` naming each open position whose stops are engine-side |
| UNATTENDED_ALWAYS_ON | AC power; the engine holds an OS sleep inhibitor (`caffeinate`-equivalent assertion on macOS, `SetThreadExecutionState` on Windows, `systemd-inhibit` on Linux) | Entries are refused (`UNATTENDED_REQUIREMENTS_UNMET`) while on battery or when the inhibitor cannot be held; existing protection continues |

The Positions page and the top bar show a permanent line while exposure is open:
"Stops run on this computer. If it sleeps or loses power, only the resting target sell at the
broker protects you." After a wake or restart, the protection sweep runs before READY
(08 §Venue connection).

