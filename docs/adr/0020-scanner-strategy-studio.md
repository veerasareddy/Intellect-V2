# ADR-0020 — Scanner and Strategy Studio: a configuration-driven, zero-residue lifecycle

> **Amended by ADR-0033 on 2026-12-23** (owner decision D-40): four lifecycle states; delete is archive; no purge and no tombstone machinery. Where the two differ, the later record wins.

**Status:** Accepted — owner instruction 2026-11-15, recorded as D-33. Amends REQ-SIG-001, REQ-SIG-004
and REQ-CFG-003; builds on ADR-0016 (config receipts) and ADR-0019 (market seams). Adds no crate.

## Context
The specification already made custom scanners declarative rule sets (REQ-SIG-001) and gave every
setting a config manifest entry. It did not say how a scanner or strategy is created, renamed,
duplicated, paused or deleted, what a delete must clean up, or what happens to a strategy that holds
open positions. Strategy lanes found their scanners by matching regular expressions against scanner
names, so renaming or deleting a scanner could silently change what a strategy ran. V1's habit of
leaving state behind after a configuration change (stale jobs, subscriptions, caches, cooldowns,
queued signals) is the failure this decision prevents by construction.

## Decision
1. **Scanners and strategies are data.** The owner creates, edits and removes them in the
   Configuration UI with no code change, restart or database edit. The rule catalogue (12 §9.2) is
   the boundary: only a new primitive needs Rust, a unit test and a golden test.
2. **Identity.** Every definition has an immutable id (ScannerId, StrategyId) that is never reused,
   a changeable display name, immutable versions, an owner and a lifecycle state. All relations use
   ids. The V1 regex `scanner_patterns` is no longer a run-time relation: a selector is resolved to an
   explicit id list at validation and the list is stored in the version.
3. **Lifecycle** (08): DRAFT, ACTIVE, PAUSED, RETIRING, ARCHIVED, PURGED. Pause is the `enabled`
   switch. RETIRING, ARCHIVED and PURGED are journaled lifecycle records, never config values, so
   no rollback, import or content-pack update can resurrect a definition. Restore is explicit and
   produces a new DRAFT.
4. **Apply** is draft → validate → preview → apply → effective. Apply compiles an immutable
   EvaluationPlan and swaps one pointer; every intent carries `(strategy_id, strategy_version, scanner_id, scanner_version, plan_epoch,
   decision_id)` and the AccountAuthority refuses an intent whose strategy or scanner version is not
   ACTIVE in the plan it holds, comparing versions and not epochs (law L18, section 2 below). No stale signal becomes a trade.
5. **Deleting a scanner** removes its jobs, claims, caches, cooldowns, queued signals, references
   and list entries; shared subscriptions stay while another consumer needs them. **Deleting a
   strategy** stops entries at once and leaves every open trade under its recorded ConfigReceipt
   until it closes; then the strategy is ARCHIVED.
6. **Zero residue means no operational residue.** Trades, ledger, decisions, receipts, the journal
   and the audit log are never altered. A body is purged only when nothing references it; its id
   stays reserved.
7. **Verification.** A resource ledger of claim sets, 14 cleanup invariants (12 §9.8), 5 Studio runtime
   invariants (20), 48 acceptance tests (26 §3e) and scenarios 56 – 74.
8. **The UI is not an engine.** React edits definitions, shows what the engine returns (validation,
   Preview) and sends lifecycle commands. It evaluates nothing (REQ-STU-016).

## Consequences
- ConfigAuthority gains a definition registry, lifecycle and plan compiler, built in **S2** (it was
  not assigned to any slice before); the SignalEngine, resource ledger, Preview and Studio screens
  are **S5**.
- One schema change (10 §3b), 17 endpoints and one WebSocket topic (19), eight config fields
  (`studio.*`, `scanner_ids`, `scanner_selector`), 30 state transitions across two machines (08), one
  law, five invariants, fifteen reason codes.
- The V1 `scanner_patterns` field is replaced; the mock engine and the generated manifest were
  updated accordingly.
- The backtest simulator page remains deferred to V2.1 (IFL-018). Preview here is a read-only replay
  of one draft, not a general backtester.
- Cost: validation, preview and a resource ledger exist in V2.0 even for one scanner. Accepted.

## Amendment after the independent review (2026-11-15, findings ST-01 … ST-08)
The first draft of this decision had four contradictions. They are corrected, with no new crate:
1. **Versions are never edited (ST-01, REQ-STU-019).** Deleting a scanner writes a *successor* version of
   each affected strategy in the same plan epoch (`cause = SCANNER_RETIRED`); earlier versions, refs and
   ConfigReceipts stay byte-identical. The first draft said the scanner was removed "in the same
   version", which contradicted the append-only schema.
2. **One ordering rule (ST-02, REQ-STU-020, law L18).** The order of messages in each account's own
   input ring is the order of truth. A journaled `PlanActivated` is the linearization point of the
   command; a barrier in each ring follows it. Unsent queued entries of a deactivated or superseded
   definition are revoked by one compare-and-swap that races only the dispatcher's own claim; claimed or
   sent entries follow the order state machine; a late fill keeps the strategy RETIRING. Obligations are
   recomputed at the barrier, not trusted from the inspection. The intent carries its originating
   scanner id and version.
3. **One purge predicate (ST-03, REQ-STU-011).** A definition that was ever applied is a read-only
   tombstone for ever; only a never-applied, unreferenced draft is purged, by `can_purge` over state,
   configuration versions, plans and the journal.
4. **Crash-safe cleanup (ST-04, REQ-STU-021).** Claims are sets; cleanup reconciles the ledger to the plan
   and the obligations and can run any number of times; three separate acknowledgements; a cleanup
   deadline before an orphan is reported; obligation holders own their own data claims.
5. **The Preview stub is labelled (ST-05, REQ-STU-022)** and never authorizes a strategy; tests run on
   it are `PASSED_ON_STUB` and excluded from certification (ST-06).
6. **The promise is bounded (ST-07):** composition from catalogue primitives is configuration; a new
   primitive is an engine release (12 §9).

## Not decided here
The visual layout of the Studio screens (settled when the Config page is rebuilt). The exact set of
catalogue primitives beyond those already in 12 §1 (a catalogue release is a normal engine release).
Multi-user sharing of definitions (V2.1; PrincipalId is already carried).
