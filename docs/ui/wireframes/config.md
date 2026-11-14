# Wireframe — Configuration (REQ-UI-040, REQ-UI-041)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


Every field is generated from the manifest (18-config-manifest). Basic first, Advanced collapsed (REQ-CFG-008).

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Configuration  [PAPER]          effective v42 · draft v43 (2 changes)        [Export] [Import] │
├──────────────────────┬───────────────────────────────────────────────────────────────────────┤
│ TRADING              │ SHIELDS                                                               │
│  Strategies          │ ┌ Day Shield (default) ─────────────┐ ┌ Rapid Shield ───────────────────┐ │
│  Scanners            │ │ hard stop     [ 60 ]%  NEXT_TRADE  │ │ hard stop     [ 20 ]%  NEXT_TRADE│ │
│  Option Strike Scan. │ │ time stop     [ 15 ] min           │ │ time stop     [  6 ] min        │ │
│  Shields         ●   │ │ soft stop     [ 30 ]%              │ │ soft stop     [ 25 ]%           │ │
│  Spreads             │ │ max hold      [ 60 ] min           │ │ max hold      [ 10 ] min        │ │
│                      │ └────────────────────────────────────┘ └─────────────────────────────────┘ │
│  Wealth Models       │ ▸ Advanced (26 fields: trails, extension, stale sell, ladder)          │
│  Risk Rails          │                                                                       │
│ CONNECTIONS          │ [Save draft] [Validate] [Apply]   [Diff] [Versions] [Audit] [Discard] │
│  Brokers & Routing   │ HOT applies now · NEXT_TRADE next entry · NEXT_FLAT when flat · RESTART │
│  Instruments         │                                                                       │
│  Alerts              │                                                                       │
│ SYSTEM               │                                                                       │
│  Mode                │                                                                       │
│  Updates & Backups   │                                                                       │
│  Owner Profile       │                                                                       │
└──────────────────────┴───────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Section list | 13 sections in 3 groups; ● when a draft differs | selected, dirty | ↑/↓ | REQ-UI-040 |
| Basic / Advanced | ≤ 12 basic fields per section; Advanced collapsed | collapsed, open | Enter | REQ-UI-040 |
| Field widgets | From manifest type: toggle, number, percent, select, time, list; bounds and activation shown; invalid shows reason code | valid, invalid, changed | Tab | REQ-UI-040 |
| Version badge | effective vN · draft vN+1 (k changes) · unsaved | 3 | — | REQ-UI-040 |
| Save draft / Validate / Apply | Draft → validate → apply as a new version; reject shows each field's reason | ok, errors | Ctrl+S saves | REQ-UI-040 |
| Diff / Versions / Rollback / Audit | Field-by-field diff; history; rollback applies old values as a new version; who/when/what | — | Esc | REQ-UI-040 |
| Export / Import | Signed bundle; import creates drafts | — | Enter | REQ-UI-040 |
| Strategies section | One card per lane: scanners, Veera Rules, strike delta, VOG, shield, target, wealth plan, window | — | Tab | REQ-UI-040 |
| Spreads section | Structures on/off, defaults, exits, auto-lane with wealth plan | — | Tab | REQ-UI-040, REQ-SPR-009 |
| Owner Profile | Manual ticket defaults (delta, target, capital, arm window, Quick) | — | Tab | REQ-UI-040 |
| Brokers & Routing | Link/unlink, test connection, execution broker per instrument | linked, not linked | Enter | REQ-UI-040 |
| Mode | Environment, Dry Run per environment (explicit, confirm for live), auto Dry Run, RTH restart blackout | — | Enter | REQ-UI-040 |
| Alerts | Telegram pairing, email verify, lane × channel routing matrix, per-channel preview, Test Send ("MOCK — not sent" in mock) | paired, not paired | Enter | REQ-UI-041 |
