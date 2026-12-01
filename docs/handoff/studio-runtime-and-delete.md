# Handoff: Studio runtime and delete (deferred on purpose)

Written 2026-11-17 at the owner's instruction: "don't do the backend logic yet, keep a note for the later agent."
Nothing in this note is built. The UI side of the Studio is done and frozen; the engine side below is the work.

## 1. The owner's requirement (P0, ADR-0020, D-33)

Scanners and strategies are **100% configuration-driven**. A user can create, duplicate, rename, edit, preview, apply,
pause, **delete** and restore them, with **no code change, no restart and no database edit**, and **no residue** left in
the system after a delete. Authoritative text: `docs/spec/12` §9, REQ-STU-001 … 022, lifecycle FSM in `08`, schema in
`10` §3b, API in `19` (`/v1/studio/...`), tests in `26` §3e (T-STU-001 … 048).

## 2. What exists today (the UI and its mock stand-in)

| Piece | State |
|---|---|
| Studio UI (`ui/src/features/config/studio/`) | Done: list with switches, scanner editor, strategy editor, Validate/Preview/Apply bar, Done/Discard, History. Frozen for review. |
| Registry (`ui/src/engine/studio/registry.ts`) | Create, duplicate, rename, pause, resume, save draft, discard draft, validate, **preview**, **apply**. Immutable ids, versions, drafts, plan epoch, quotas, journal. |
| Condition catalogue + evaluator (`engine/studio/catalogue.ts`, `evaluate.ts`, `rules*.ts`) | 29 rules, one evaluator for scanner conditions, strategy gates and Preview. PASS / FAIL / SKIP, SKIP never PASS, short-circuit with every condition recorded. Golden tests in `engine/__tests__/studioEvaluate.test.ts`. |
| Preview (`engine/studio/preview.ts`, `replay*.ts`) | Read-only replay over five recorded sessions. Contract in `docs/spec/19` (Preview). |
| Apply | Writes the next version, moves the plan epoch, clears the draft, starts a new definition. **Does not change what the simulator runs.** |
| **Delete, restore, purge, dependencies** | **Not built.** The endpoints are in `docs/spec/19` (T-API-110 … 113). |

## 3. The gap found on 2026-11-17 (why delete cannot be built on the mock as it is)

The mock engine is **not** driven by the registry. It runs a fixed set, and a user-made definition never runs:

- `ui/src/engine/engine.ts`: `OSS_IDS = ['spx_oss_call_2m', 'spx_oss_put_2m']` is a constant; `pipeline()` loops over it and reads `oss.{id}.*` settings.
- `engine.scannersView()` lists a fixed set (the two OSS ids and `es_5pt_move_call`, `spy_5pt_move_put`). A scanner the owner creates never appears on the Trade Story scanner board.
- `signal()` and `pipeline.ts decide()` read the strategy's settings from **`lane.{lane}.*` configuration keys**. That configuration is a fixed manifest (`ConfigAuthority.get` throws for an id not in `docs/spec/18`), so a strategy the owner creates has nowhere to keep its settings.
- The mock restarts clean on a page reload, so "stays deleted after a restart" cannot be shown in the browser.

The real engine must not have this gap. In Rust the plan is the registry, and the registry is the only source.

## 4. What the engine must do (target design, in the order agreed with the owner)

1. **Registry-driven runtime.** Whatever is ACTIVE in the registry is what runs: scanner jobs, strategy lanes, the scanner board,
   the signal tape, decisions. A strategy's settings come from its definition body, not from a fixed configuration key list.
   The six starter definitions (origin `TEMPLATE`) are ordinary definitions; no second copy of their settings in Config
   (the owner agreed: the Config forms for `oss.*`, `scanner.*`, `lane.*` go away and the Studio edits them).
2. **Everything a definition owns is registered under its id** in a resource ledger (REQ-STU-013): evaluation jobs,
   market-data claims (sets, so a double release is harmless; obligation holders such as open trades and Shields own their own claims),
   cooldowns, caches, queued signals, alert routes, list entries. A check reports and repairs any orphan.
3. **Delete** (REQ-STU-008, -009, -011, -012, -019, -020):
   - `GET .../dependencies` returns what a delete touches and a DependencyToken: the strategies that listen to the scanner and what each will become,
     alert routes, open trades, unresolved entry orders, active Shields. The delete command carries the token; its structural part is
     re-checked inside the serialized ConfigAuthority step (`DEPENDENCIES_CHANGED` if it moved); obligations are recomputed at the account barrier, never taken from the inspection.
   - Deleting a scanner **never edits a version**: each affected strategy gets a **successor version** in the same plan epoch
     (cause `SCANNER_RETIRED`); every earlier version, ConfigReceipt and reference stays byte-identical.
   - Deleting a strategy stops new entries at once; open trades keep being managed under the ConfigReceipt recorded at entry;
     the strategy is **RETIRING** while any obligation exists (including a PLANNED trade, an entry order that is unsent-and-claimed, working, cancel-pending or UNKNOWN,
     a trade not yet CLOSED_FINAL, a receipt not FINAL) and becomes **ARCHIVED on evidence, never on a timer**.
   - Three acknowledgements in order: `ACCEPTED`, `ENTRIES_STOPPED`, `CLEANUP_COMPLETE`. The UI must not show "cleaned" before `CLEANUP_COMPLETE`.
   - Message order in each account's own ring is the order of truth (law L18). An unsent queued entry of a deactivated definition is revoked by one compare-and-swap with the dispatcher's claim (`REVOKED_BEFORE_SEND`, zero venue bytes).
   - Trades, ledger, decisions, receipts, journal and audit are **never** deleted. A definition that was ever applied stays as a read-only tombstone.
4. **Restore** creates a new DRAFT (it must pass validation, preview and apply again). **Purge** only when the definition was never applied and the
   single canonical purge predicate (`10` §3b `can_purge`) finds no reference in state, configuration, plans or the journal; the id stays reserved.
5. **Never revives**: a retired, archived or purged definition does not return after a restart, crash recovery, journal replay, config rollback, import or content-pack update (REQ-STU-010).
   A content-pack update must not re-add a starter the owner deleted (REQ-STU-017).

## 5. Tests the engine must have before this is called done

From `docs/spec/26` §3e: T-STU-006, 007 (evaluation), T-STU-017 (successor versions, hash-compared), T-STU-034 (crash at every step of a delete, restarted twice, same final state, cleanup once),
T-STU-040 … 046 (barrier, CAS revoke, serialized pause and delete, late fill on a retiring strategy, three acknowledgements in order).
Add one more, named for the owner's words: **no residue**: after `CLEANUP_COMPLETE` the resource ledger holds nothing for the id (no job, claim, cooldown, cache, queued signal, alert route or list entry),
and the same holds after the delete is run a second time.

## 6. What the UI already expects (so the engine can match it)

- Statuses and states: `DRAFT`, `ACTIVE`, `PAUSED`, `RETIRING`, `ARCHIVED`, `PURGED`. The list already has a "Retired" filter; a RETIRING or ARCHIVED definition is not editable.
- Preview and Apply shapes: `docs/spec/19` (written 2026-11-17 from what the UI shows). Apply refuses `PREVIEW_REQUIRED`, `STALE_VERSION`, `CONFIG_VALIDATION_FAILED`, `QUOTA_EXCEEDED`.
- Still to build in the UI when the engine can answer: the **dependency dialog** before Delete (what it touches, what each strategy becomes), the **RETIRING** row text ("waiting for N open trades"), the **Restore** action on an archived row, and the three acknowledgement messages.
  Build them against the real engine, not the mock.
- The Apply message in the UI says, truthfully today: "The simulator does not trade from new or changed definitions yet." Remove that sentence when step 1 above exists.

## 7. Known simplifications in Preview to keep or replace

- The simulator builds 1m to 15m bars only; conditions on 30m, 1h and 1d bars and the trend decision are SKIP with a named reason.
- Option history for earlier sessions is priced as one contract carried across the sessions; the real store has the contract's real history (ADR-0017).
- Volume is made up by the simulator; VWAP and relative-volume rules therefore judge simulated volume.
- Preview does not judge the open-trade limit (it places no trade).
