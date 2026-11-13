# 16 — Dry Run and Modes

## 1. Modes at a glance

| Setting | Values | Owner | Persisted |
|---|---|---|---|
| Environment | `paper`, `live` | ModeController | yes |
| Dry Run | per environment: on / off | ModeController | yes, per environment |
| Kill switch | engaged / released | ModeController | yes |
| Platform mode | BOOTING, REPLAYING, RECONCILING, READY, EXIT_ONLY, HALTED, SHUTTING_DOWN | ModeController | derived |
| Per-key entry block | ENTRY_BLOCKED(reason) per ExposureKey | AccountAuthority | derived |

## 2. Dry Run rules

| ID | Rule |
|---|---|
| DRY-1 | One switch per environment, persisted, survives restart. Live defaults to ON at first install (REQ-DRY-001). |
| DRY-2 | `PUT /v1/mode/dry-run {environment, enabled}`; `enabled` is required with no default. Turning it off in live requires a confirmation step in the UI (REQ-DRY-002). V1 once defaulted this parameter to true and "Go Live" silently enabled dry run. |
| DRY-3 | When ON, automated entries run the full pipeline (scanner → strategy → VOG → sizing → risk rails). The intent goes to the SimBroker for the DRY book, fills instantly at the intent limit, and closes at the same price (REQ-DRY-003). |
| DRY-4 | Dry trades are journaled in the DRY book. Trade Logs, the Spread Manager and Tracking show them with 🧪; Portfolio, wealth and broker reconciliation never include them (REQ-DRY-004). |
| DRY-5 | Dry Run never blocks manual orders, owner cancels or modifies, or protection and exits of real broker exposure (REQ-DRY-005). V1 incident M08338A8F (−$1,240) came from dry run refusing to protect a real position. |
| DRY-6 | Operational alerts carry a 🧪 DRY RUN badge in paper and live (REQ-DRY-006). |
| DRY-7 | Automated spreads are simulated as combos through the SimBroker (REQ-DRY-007). |
| DRY-8 | `auto_dry_run_after_live_trade` (default off) turns Dry Run on after a live trade reaches CLOSED_FINAL (REQ-DRY-008). |

## 3. What runs where

| Path | Dry Run OFF | Dry Run ON |
|---|---|---|
| Automated entry | Real venue | SimBroker (DRY book) |
| Automated spread | Real venue combo | SimBroker combo (DRY book) |
| Manual order | Real venue | Real venue (confirm dialog says so) |
| Owner cancel / modify | Real venue | Real venue |
| Protection of real exposure | Real venue | Real venue |
| Shields on real positions | Real venue | Real venue |
| Alerts | normal | 🧪 badge |
| Wealth postings | LIVE/PAPER trades | none for DRY |

## 4. Kill switch

Engaging the kill switch moves the platform to EXIT_ONLY: no new entries anywhere, working
**entry** orders are cancelled, protection and exits continue. Releasing it returns to READY
when no HALT invariant is active.

## 5. Environment switch

`PUT /v1/mode/environment` changes paper ↔ live. It requires: no working entry orders,
explicit confirmation for live, and a READY venue in the target environment. Open positions
in the old environment keep their protection; each trade's environment is fixed at creation.

## 6. UI labels (REQ-UI-003)

| State | Environment pill | Dry Run chip | Toggle |
|---|---|---|---|
| paper, dry on | `PAPER · DRY RUN` (amber dot) | `🛡 DRY RUN ACTIVE` | `🔴 Go Live` |
| paper, dry off | `PAPER` (blue dot) | — | `🛡 Enable Dry Run` |
| live, dry on | `LIVE · DRY RUN` (amber dot) | `🛡 DRY RUN ACTIVE` | `🔴 Go Live` (two-step confirm) |
| live, dry off | `LIVE` (red dot, pulsing) | `🔴 LIVE — REAL ORDERS` | `🛡 Enable Dry Run` (no confirm) |

Turning Dry Run **on** never asks for confirmation; it is the safe direction.
