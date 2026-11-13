# Wireframe — App shell, login, first run

```
┌────┬──────────────────────────────────────────────────────────────────────────┐
│ ▮▮ │ SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT        (mock only)   │
│INTL├──────────────────────────────────────────────────────────────────────────┤
│    │ [SystemControlBar]  ● PAPER · DRY RUN │ ● Online │ 🛡 DRY RUN ACTIVE │🔴 Go Live│ ↻ │ ⏻ │ Sign out │
│ ⚡ │ [AppPageHeader] ▮▮ INTELLECT/FINANCE LAB   <Title> [ENV]   chips…          │
│Man.│                                                                          │
│ 📋 │                         page content                                     │
│Pos.│                                                                          │
│ 💼 │                                                                          │
│Port│                                                                          │
│ 🎯 │                                                                          │
│Opt.│                                                                          │
│ 📈 │                                                                          │
│Anl.│                                                                          │
│ ⚙  │                                                                          │
│Cfg.│                                                                          │
│ 🏠 │                                                                          │
│Hlth│                                                                          │
│v2.0│                                                                          │
│ •  │  (Veera stamp)                                                           │
└────┴──────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Sidebar nav item ×7 | Switch page; active item gold with soft background and glow | active, idle, hover | Tab + Enter | REQ-UI-002 |
| Brand mark | Go to Health | — | Enter | REQ-UI-002 |
| Version chip | Shows version; gold glow when an update is available; opens "What's new" | normal, update available | Enter | REQ-UI-002, REQ-REL-010 |
| Veera stamp | Expands on hover | collapsed, expanded | — | REQ-UI-001 |
| Environment pill | `PAPER`, `PAPER · DRY RUN`, `LIVE · DRY RUN`, `LIVE` with coloured dot | 4 | — | REQ-UI-003 |
| Online indicator | Engine link state | online, offline | — | REQ-UI-003 |
| Dry Run chip + toggle | `🛡 DRY RUN ACTIVE` + `🔴 Go Live` (confirm), or `🔴 LIVE — REAL ORDERS` + `🛡 Enable Dry Run` | dry on, dry off | Enter | REQ-UI-003 |
| Restart button | Confirm, then readiness steps (Stopping → Waiting → Warming → Ready) | idle, pending | Enter | REQ-UI-003 |
| Shutdown button | Confirm, then shutdown | idle | Enter | REQ-UI-003 |
| Sign out | End session | — | Enter | REQ-UI-003 |
| Header chips | Page-specific status chips in tones neutral/live/warn/offline | 4 tones | — | REQ-UI-004 |
| Simulated banner | Permanent in fixture/mock mode | always | — | REQ-UI-005 |
| Connection-lost banner | "Connection to Intellect engine lost — data frozen since 10:42:13. This is the engine link, not the broker." | hidden, shown | — | REQ-UI-007 |
| Toasts | Bottom-right result messages | ok, warn, error | — | REQ-UI-004 |
| Login form | Username, password, TOTP when enabled, Sign in | idle, error, locked | Enter submits | REQ-UI-026 |
| First-run wizard | Steps: Owner → Mode (paper, live dry run on) → Brokers (optional) → Alerts (optional) → Starter pack (optional) → Done | per step | Enter / Esc | REQ-UI-026 |

Pages stay mounted after first visit and are hidden when inactive (REQ-UI-006).
