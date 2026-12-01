---
inclusion: always
---
# Engineering discipline — clean, strict, no mess

The whole reason for V2 is clean, strict, solid, high-performance code. V1 changed many times and
accumulated mess; V2 does not repeat it. These rules apply to every task, every session.

## The sequence we follow (owner-approved)
1. **Finish the React + TypeScript UI** on synthetic data. Every approved page, every feature,
   same look as V1, workflows reviewed and approved page by page. UI only: no backend work.
2. **Freeze the UI-to-engine contracts**: typed commands, events, responses, streaming updates,
   stale-data states, configuration schemas. The frontend mocks already reflect them.
3. **Build the Rust engine** (slices S0 onward in `docs/spec/27-phase-2-slices.md`) against a
   simulated broker: state machines, durable journal, market data, OMS, Shields, risk, strategy,
   accounting, recovery.
4. **Connect adapters**: IBKR paper first, then the approved data providers. Certify contract
   translation, reconciliation, partial fills, restart behaviour.
5. **End-to-end verification**: high volatility, stale quotes, partial fills, broker disconnects,
   accounting, protective exits.

The milestone for the UI phase is **workflow approval, not pixel perfection**. Build the UI against
the approved contracts (`docs/spec/19-api.md`, `ui/src/engine/contract`), never against
assumptions. If a page needs something the contract lacks, raise it as a contract change
(spec / ADR); do not invent a field in the UI.

## The React UI must never become a second trading engine
- The UI displays state and sends commands. The Rust engine decides authoritative order state,
  exit reservations, target orders and accounting.
- The mock may simulate a 200-contract partial fill so a screen can be designed; the real engine
  will own the truth. The mock lives behind typed interfaces (`ui/src/data/`), so replacing it
  with the Rust-backed API does not touch a page.
- Lint enforces this: pages cannot import `src/engine` or `src/mock`; only `src/data` may call
  `fetch` or open a socket.

## UI rules (ADR-0018, `docs/ui-rebuild/README.md`) — enforced by `npm run check`
- The UI lives in `ui/` and nowhere else. The V1 clone that served as its reference is deleted;
  the page-by-page record is `docs/ui-rebuild/PAGES.md`.
- No `any`, no `!`, no inline `style`, no `fetch` outside `src/data`, files ≤ 300 lines,
  functions ≤ 60, complexity ≤ 12, no dead exports or dependencies, no new lint violations
  (`eslint-suppressions.json` may only shrink).
- Layers, one-way: `app → features → shared / data`. A feature never imports another feature.
- Styling: CSS Modules plus tokens in `theme/tokens.css`. Data-driven values reach CSS through
  `useCssVar`, not inline style.
- Business rules live in small pure functions with unit tests (`features/<page>/logic/`), not
  inside components.
- A page is done only when: every feature of the reference page is present, it looks the same,
  its states are handled (below), unit tests and a browser test cover it, and all gates pass.

## States every page must handle and show honestly
Stale feed, disconnected broker, rejected order, partial fill, restart recovery, unsafe or
rejected configuration change, loading, empty, and "unknown" (never a silent default; a missing
value is "—", not zero). The mock engine already has scenarios for these
(`ui/src/engine/scenarios.ts`); a shared scenario player (spec A13) exercises them.

## Rules learned from the independent review (2026-11-15)
- **Mock contracts must match the spec.** Option identity, exposure keys (with environment),
  currency on every money value and explicit time zones follow `docs/spec/05`. Legacy shapes are
  never kept "because the mock is only a mock". Generated Rust types replace hand-written ones in S0.
- **Every screen shows the permanent `SIMULATED DATA` banner** while the data source is the mock
  (REQ-UI-005), driven by the validated data source and not by the account's Paper/Live label. No
  label on a mock screen may suggest a real order can be sent.
- **Every time-of-day value names its zone.** Never infer a zone from an instrument, and never
  treat "ET" as the exchange zone (`docs/spec/05` §3a).
- **Session code is prototype-only.** The mock token in `localStorage` is not a security design.
- **Never derive an instrument from a contract string.** Parse the identity (`parseContractId`).
- **Report honestly.** A page is DONE only by the criteria in `docs/ui-rebuild/PAGES.md`. Report
  flaky or failed runs as they happened. A spec check passing is not runtime certification.
- Stray `.bak`/`.orig` files are blocked by `.gitignore` and `ui/src/hygiene.test.ts`.

## Scanners and strategies are 100% configuration-driven (P0, ADR-0020, D-33)
Authoritative text: `docs/spec/12` §9, REQ-STU-001 … 022, lifecycle FSM in `08`, API in `19`, schema in
`10` §3b, tests in `26` §3e. The rules to keep in mind when building any of it:
- Users create, duplicate, rename, edit, preview, apply, pause, delete and restore their own scanners
  and strategies in the Config UI. No code change, restart or database edit. Only a **new rule
  primitive** needs Rust (plus a unit and a golden test).
- Everything refers to a definition by its **immutable id**, never by name or regex. A selector only
  helps pick scanners in the editor and is resolved to explicit ids when validated.
- Delete means **zero operational residue**: no orphan job, subscription claim, cache, cooldown,
  queued signal, alert route or list entry. It never means deleting financial history: trades,
  ledger, decisions, receipts, journal and audit stay. A strategy with open positions keeps managing
  them under their recorded ConfigReceipt (RETIRING, then ARCHIVED).
- A retired definition never comes back after restart, replay, rollback, import or content-pack update.
  Only an explicit Restore creates a new DRAFT.
- Every intent carries `(strategy_id, version, scanner_id, version, plan_epoch)`. **The order of messages
  in each account's own ring is the order of truth** (law L18): intents before the plan barrier are judged
  under the old plan, after it under the new; an unsent queued entry of a deactivated or superseded
  definition is revoked by one compare-and-swap with the dispatcher's claim, so it is never both sent and
  revoked. Three acknowledgements: ACCEPTED, ENTRIES_STOPPED, CLEANUP_COMPLETE.
- **Deleting a scanner never edits a version.** Each affected strategy gets a successor version in the
  same epoch; every earlier version, ref and receipt stays byte-identical. A definition that was ever
  applied is kept as a read-only tombstone; only a never-applied draft can be purged (`can_purge`).
- Claims are sets, so a release twice has the effect of once; obligation holders (open trades, Shields)
  own their own data claims. Cleanup is a reconcile to the plan, safe to repeat after any crash.
- A Preview from the S2 stub is `NOT_EVALUATED`, can never authorize a strategy, and its tests are
  reported `PASSED_ON_STUB`, not counted toward certification.
- The React Studio only edits definitions and shows what the engine returns. It evaluates no rule.

## What the owner wants finalized per workspace
| Workspace | Acceptance criteria |
|---|---|
| Manual | Option chain for the selected instrument, expiry/strike selection, live-style charts, rapid BUY/SELL, spread builder, order modification, partial-fill visualization |
| Positions | Open positions, pending orders, Shields, working exits, accurate state transitions |
| Portfolio & accounting | Trade cycles, realized P&L, strategy accounting, Wealth Models |
| Analytics | OSS / scanner information, strategy performance, approved analytical features |
| Configuration | Deep configuration, hot apply, broker selection, risk rules, strategy settings, alerts |

## Rust rules (set up as gates in S0, before real code)
`#![forbid(unsafe_code)]` except the approved list; `clippy -D warnings`; deny `unwrap`,
`expect`, `panic`, indexing and float arithmetic in non-test code; `cargo deny`; crate dependency
architecture test; generated TypeScript types checked in CI; `cargo xtask` as the one entry point.
Money, prices and quantities are fixed-point integers (REQ-A-016).

## How to work
- Small steps, verified by the gates, reported honestly. Never say something passed unless it
  ran. Delete dead code; do not comment it out.
- Do not redesign the spec to make a task easier. A change to authority, order semantics,
  identities, durability, events or crates needs an ADR.
- When a tool rejects code, fix the code; never loosen a rule to make it pass.
- Ask the owner before large restructures. Nothing is committed unless the owner asks.
