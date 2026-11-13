# Wireframe — Config (REQ-UI-024)

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Config                                                                                    │
├──────────────────┬───────────────────────────────────────────────────────────────────────┤
│ Brokers & Routing│ SHIELDS                       effective v42 · draft v43 (2 changes)     │
│ Instruments      │ ┌ Rapid Shield ──────────────┐ ┌ Day Shield ───────────────────┐        │
│ Scanners         │ │ hard stop      [ 20 ]%      │ │ hard stop     [ 60 ]%          │        │
│ Option Strike Sc.│ │ time stop      [  6 ] min   │ │ …                              │        │
│ Strategies       │ └────────────────────────────┘ └───────────────────────────────┘        │
│ Shields      ●   │                                                                         │
│ Spreads          │ [Save draft] [Validate] [Apply]  [Diff] [Versions] [Rollback] [Audit]    │
│ Wealth Models    │ activation: NEXT_TRADE — open trades keep their entry version           │
│ Risk Rails       │                                                                         │
│ Alerts           │                                                                         │
│ Mode             │                                                                         │
│ Updates & Backups│                                                                         │
│ Owner Profile    │                       [Export] [Import]                                 │
└──────────────────┴───────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Section list | 13 sections from the manifest; dot when draft differs | selected, dirty | ↑/↓ | REQ-UI-024 |
| Field widgets | Generated from manifest: toggle, number, percent, select, time, chips, table; bounds shown | valid, invalid | Tab | REQ-UI-024 |
| Version badge | Effective vN, draft vN+1, pending | 3 | — | REQ-UI-024 |
| Save draft | Persist draft | — | Ctrl+S | REQ-UI-024 |
| Validate | Show errors inline with reason codes | ok, errors | Enter | REQ-UI-024 |
| Apply | Apply validated draft; shows activation class | applied, rejected | Enter | REQ-UI-024 |
| Diff | Draft vs effective, field by field | — | Esc | REQ-UI-024 |
| Versions | History with author time and diff | — | Esc | REQ-UI-024 |
| Rollback | Pick version → apply as new version | — | Enter | REQ-UI-024 |
| Audit log | Who/when/what for every apply | — | — | REQ-UI-024 |
| Export / Import | Signed bundle; import creates drafts | — | Enter | REQ-UI-024 |
| Brokers section | Link/unlink per broker, connect test, environment, routing per instrument | linked, not linked | Enter | REQ-UI-024 |
| Instruments section | Registry table with tick tiers editor | — | Tab | REQ-UI-024 |
| Scanners section | Custom scanner builder: rule rows from catalogue | — | Tab | REQ-UI-024 |
| OSS section | One card per scanner with all OSS fields | — | Tab | REQ-UI-024 |
| Strategies section | One card per lane: rules, strike, VOG block, shield, target, plan, windows | — | Tab | REQ-UI-024 |
| Alerts section | Telegram pairing, email verify, routing matrix, per-channel preview, Test Send ("MOCK — not sent" in mock) | — | Enter | REQ-UI-024 |
| Mode section | Environment, Dry Run per environment, auto dry run, RTH restart blackout | — | Enter | REQ-UI-024 |
| Updates & Backups | Channel, What's new, backups list, create, restore, support bundle, Doctor link | — | Enter | REQ-UI-024 |
