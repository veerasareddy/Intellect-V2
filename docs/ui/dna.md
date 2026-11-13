# Intellect DNA — Design System (REQ-UI-001)

The V2 UI keeps the V1 look: deep navy, a single gold accent, monospace numbers, dense
trading tables, and status colours that mean something. V2 removes V1's duplication (two
golds, per-page copies of cards, inline styles everywhere) by putting every token and shared
component in `ui/src/dna/`.

## 1. Tokens

| Token | Value | Use |
|---|---|---|
| `--bg-app` | `#0f172a` | App background |
| `--bg-body-start` / `--bg-body-end` | `#08111d` / `#0f172a` | Page gradient |
| `--bg-panel` | `linear-gradient(160deg, #111d33 0%, #0c1525 55%, #0a1220 100%)` | Cards (SectionCard, HeroCard) |
| `--bg-panel-flat` | `#0b1220` | Inputs, table headers |
| `--border` | `#1e293b` | Card and table borders |
| `--border-strong` | `#334155` | Dividers |
| `--gold` | `#c9a84c` | The one accent: active nav, primary values, entry price |
| `--gold-soft` | `rgba(201,168,76,0.12)` | Active backgrounds |
| `--green` | `#4ade80` | Profit, BUY, live, covered |
| `--red` | `#f87171` | Loss, SELL, offline, critical |
| `--amber` | `#fbbf24` | Warning, working, Dry Run, stale |
| `--cyan` | `#7dd3fc` | Information, delta, links |
| `--purple` | `#a78bfa` | Spreads, MULTI mode |
| `--text` | `#e5edf7` | Primary text |
| `--text-muted` | `#8ea0b8` | Labels |
| `--text-dim` | `#475569` | Micro-labels, empty states |
| `--font-ui` | `Inter, -apple-system, "Segoe UI", sans-serif` (bundled) | Text |
| `--font-mono` | `"JetBrains Mono", "SF Mono", Consolas, monospace` (bundled) | All numbers, `tabular-nums` |
| `--font-sign` | `"Dancing Script"` (bundled, Veera stamp only) | Signature stamp |
| `--radius-card` / `--radius-pill` | 12 px / 999 px | |
| `--label-size` | 9 px uppercase, letter-spacing 0.8 px | Micro-labels |

Fonts are bundled in `ui/public/fonts`; no request leaves the machine (REQ-UI-043).

## 2. Components

| Component | Description |
|---|---|
| `SectionCard` | Navy gradient panel, 1 px border, **gold top hairline** (`linear-gradient(90deg, transparent, #c9a84c55, transparent)`), gold uppercase title followed by a fading gold rule, optional right-side slot |
| `HeroCard` | Large metric: label (micro), value (monospace 22 px, weight 800), sub-text; `accent` adds gold border and glow |
| `PageHeaderChip` | Pill with tone `neutral`, `live` (green), `warn` (amber), `offline` (red) |
| `StatusBadge` | Dot + label; tones as above; `pulse` option for live states |
| `Btn` | Small button with tone `gold`, `green`, `red`, `blue`, `ghost`; disabled shows reason in tooltip |
| `DataTable` | Dense table: sticky header, monospace numbers right-aligned, left border colour per row side, virtualized above 200 rows |
| `Modal` | Centered panel, blur backdrop, `Esc` closes, focus trapped |
| `Drawer` | Right-side panel for receipts, timelines, events |
| `Toast` | Bottom-right, tone colours, 4 s |
| `Num` | Formats `Px`/`Money` decimal strings; renders absent `—`, null `n/a`, stale value with amber age, confirmed zero `0.00` (REQ-UI-042) |
| `AgeBadge` | Quote age: green < 5 s, amber < 60 s, red ≥ 60 s |

## 3. Status language

| State | Colour | Copy |
|---|---|---|
| Live data | green | `LIVE` |
| Delayed | amber | `DELAYED 3.2s` |
| Stale | amber | `STALE 18s` |
| Down / offline | red | `DOWN`, `OFFLINE` |
| Warming | cyan | `WARMING` |
| Dry Run | amber | `🛡 DRY RUN ACTIVE`, `🧪` on DRY items |
| Live real orders | red, pulsing | `🔴 LIVE — REAL ORDERS` |
| Paper | blue `#3b82f6` dot | `PAPER` |
| Protected | green | `🛡 covered` |
| Unprotected | red | `⚠ no sell` |
| Manual | cyan | `👤 manual` |
| Profit locked | gold | `🔒 locked` |
| Provisional / Final / Revised | amber / green / purple | `PROVISIONAL`, `FINAL`, `REVISED v2` |
| Simulated (mock) | amber banner | `SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT` |

Severity colours are semantic; they are never used for decoration.

## 4. Layout rules

- 80 px fixed sidebar; content area to the right.
- Pages are dense: 12 px base font, 9 px labels, 4–8 px gaps.
- Numbers always monospace and right-aligned in tables.
- Every panel has an empty state that says why it is empty.
- Minimum supported width 1280 px; reference 1440 px.

## DNA v2 (2026-11-13, after owner review "clumsy, too normal")

- **Depth, not borders.** Cards are translucent navy with a soft shadow and a faint gold hairline; no hard 1 px boxes everywhere.
- **One gold, three uses.** Gold marks the active nav item, a selected toggle (soft gold) and the single primary action (filled gold). Green fills only BUY.
- **Type.** Inter 13 px base, tabular numbers, 22 px page titles, 26–30 px KPI values. Mono only for prices inside dense tables.
- **Icons.** Line icons (lucide-react, ISC licence) for navigation, status tiles and the event feed. No emoji in status badges.
- **Status = tint + text.** Soft tinted chips and tiles with a word, never colour alone (REQ-UI-047).
- **One top bar.** Environment, engine link, Dry Run, alerts, clock and session live once (REQ-UI-004); page headers carry only their own facts.

## DNA v3 (2026-11-13, matched to a read-only capture of V1, then cleaned)

Kept from V1 because the owner likes it: terminal mono for data, labels and titles; gold gradient INTELLECT wordmark;
faint grid background; KPI tiles with a coloured top accent and glow; ring gauges (VIX, daily loss, plan progress);
tinted P&L pills; `#REF` trade numbers in gold mono; the V1 login with environment cards; tinted BID / ENTRY / TARGET boxes.
Kept from V2: one top bar, one owner per object, Basic/Advanced config, no repeated status chips, no emoji badges.

