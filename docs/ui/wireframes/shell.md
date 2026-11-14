# Wireframe — Shell and layout rules (REQ-UI-001 … REQ-UI-009)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


```
┌────┬──────────────────────────────────────────────────────────────────────────────────────────┐
│ ▮▮ │ ░ SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT ░   (mock only)       [▶ Scenarios] │
│    ├──────────────────────────────────────────────────────────────────────────────────────────┤
│ 🏠 │ ▮▮ INTELLECT   Page title  [PAPER]   page chips …        🕒 10:41:12 ET  🔔 2   │ PAPER · DRY RUN ● Online │ 🛡 Dry Run ON [Go Live] ↻ ⏻ Sign out │
│ ⚡ │──────────────────────────────────────────────────────────────────────────────────────────│
│ 📋 │                                                                                          │
│ 🧩 │                               page content                                               │
│ 💼 │                                                                                          │
│ 🎯 │                                                                                          │
│ 📒 │                                                                                          │
│ ⚙️ │                                                                                          │
│ v2 │                                                                                          │
└────┴──────────────────────────────────────────────────────────────────────────────────────────┘
 Dashboard · Manual · Positions · Spreads · Portfolio · Tracking · Trade Logs · Config
```

## Layout rules (apply to every page)

1. **One job per page, one primary action.** The primary action is the only gold filled button.
2. **One owner per object** (REQ-UI-008). A second page shows a count that links, never a copy of the table.
3. **At most three columns** at 1440 px; one level of card nesting.
4. **Numbers**: monospace, right-aligned, signed P&L with colour **and** sign (REQ-UI-047).
5. **Every disabled control says why** (button label or tooltip names the reason).
6. **Empty states name the next step** ("No open positions — Manual or a strategy lane opens one").
7. **Absent ≠ null ≠ stale ≠ 0** (REQ-UI-042): `—` absent, `n/a` null, amber age badge stale, `0.00` confirmed.
8. **All times ET** with seconds where it matters (REQ-UI-047).
9. **No page repeats global status.** Environment, Dry Run, kill switch, engine link and alerts live once, in the header bar.

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Sidebar | 8 entries in order Dashboard, Manual, Positions, Spreads, Portfolio, Tracking, Trade Logs, Config; active entry gold | active, inactive | Tab, Enter | REQ-UI-002 |
| Brand button | Opens Dashboard | — | Enter | REQ-UI-002 |
| Environment pill | `PAPER`, `LIVE`, `PAPER · DRY RUN`, `LIVE · DRY RUN` with online dot | 4 + offline | — | REQ-UI-003 |
| Dry Run control | `🛡 Dry Run ON` + `Go Live` (confirm), or `🔴 REAL ORDERS` + `Enable Dry Run` | on, off | Enter | REQ-UI-003 |
| Restart / Shutdown | Confirm dialog; restart in RTH requires "confirm open positions" | — | Enter | REQ-UI-003 |
| Sign out | Ends the session | — | Enter | REQ-UI-003 |
| Alerts bell | Count of alerts needing acknowledgement; opens the inbox on Dashboard | 0, n | Enter | REQ-UI-013 |
| Page header | Brand, title, environment badge, page-specific chips | — | — | REQ-UI-004 |
| SIM banner | Permanent in fixture or mock mode; scenario player button | shown | — | REQ-UI-005, REQ-UI-046 |
| Engine-link banner | "Connection to Intellect engine lost — data frozen since 10:41:12 ET. This is the engine link, not the broker." All command controls disabled | shown, hidden | — | REQ-UI-007 |
| Keep-alive pages | Visited pages stay mounted; switch ≤ 100 ms | — | — | REQ-UI-006 |
