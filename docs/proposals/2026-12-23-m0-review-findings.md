# Independent review of the frozen specification and the M0 plan: findings register

**Status:** APPROVED by the owner on 2026-12-23 (decision D-46) · **Review by:** Claude Opus 5.6, read-only, on commit `3cf6dec`
**Checked and written up by:** Claude Fable 5.2 · **Approves:** Veera

The owner asked for an independent review before implementation starts. The reviewer judged the
architecture sound and reported 8 points to settle before the first Rust code, 12 before M1, and
some notes. Each finding below was checked against the specification text before it was accepted.
"Confirmed" means the text says what the finding claims. The owner approved this register on
2026-12-23. The fixes of §1, the three "now" rows of §2 and §4 are applied by ADR-0036 (task
M0-02) and took force with the owner's renewed freeze on 2026-12-23 (D-47). The rows marked "M1 planning" wait
here.

## 1. Settle before the first Rust code (task M0-04)

| # | Finding | Checked | Recommended fix | Changes |
|---|---|---|---|---|
| RV-01 | **An owner command repeated on purpose would be ignored.** The idempotency key is a hash of the command's content, and a repeated key returns the first answer with no effect. Engaging the kill switch a second time, or saving a setting back to an earlier value, would do nothing | Confirmed: 05 §1 (IdempotencyKey), 19 §1, REQ-A-017 | An owner command carries a random key made once per user action and reused only when that same action is sent again. Content keys stay for what the engine itself produces (a signal, an action on a trade) | 05 §1, 19 §1; tasks M0-32, M0-44 |
| RV-02 | **The `research` crate cannot run a backtest as specified.** A backtest must drive the same engine as live trading (REQ-RSH-003), but the wiring, the ModeController and the ConfigAuthority are in `runtime`, which `research` may not depend on. It would need a second wiring | Confirmed: 04 §3, 06 L2, 33 §1 | The backtest runner moves into `runtime` and uses the one wiring with the simulator, the replay feed and a virtual clock. `research` keeps statistics and reports and depends on `core`, `market` and `storage` only | 04 §3, 33; task M0-09 |
| RV-03 | **Task M0-04 cannot pass its own check.** It lists `desktop` and `xtask` as workspace members before they exist, and the architecture test demands `desktop` before task M0-38 creates it. No task installs the Rust toolchain, which is not on the owner's Mac | Confirmed in the task list. The Cargo behaviour is from documentation, not run | Each member is added by the task that creates it. The architecture test accepts the crates present so far and requires `desktop` from M0-38. A new first task installs the pinned toolchain; the owner runs the official installer or tells the agent to | M0 task list only |
| RV-04 | **Random identifiers contradict identical replays.** 33 §1 promises byte-identical journals for the same session, but every journal record carries a random UUIDv7 and only the clock is injected | Confirmed: 05 §1, 33 §1, REQ-A-012 | Identifiers come from an injected id source, like the clock: random in production, seeded in replay, backtest and tests | 05 §1, 04; tasks M0-12, M0-33 |
| RV-05 | **Two reason codes have two names each, and most codes have no full entry.** 19 §3 says `ORDER_STATE_UNKNOWN` and `RECONCILING`; 05 §5 and 16 §7 say `ORDER_UNKNOWN` and `EXPOSURE_RECONCILING`. 05 §5 lists codes without their category, text and evidence, so the implementer would invent them | Confirmed | 19 §3 takes the names of 05. M0 registers only the codes M0 can return, each with its full entry written in 05 §5 first. Each later milestone adds its codes the same way | 19 §3, 05 §5; task M0-17 |
| RV-06 | **The float rule is wider than the requirement.** `CLAUDE.md` §7 denies float arithmetic everywhere outside tests. The requirement (REQ-A-016) bans floats for prices, quantities and money only; 05 §2 allows them for Greeks and IV, and statistics need them. No document states the number type of indicators | Confirmed | The rule becomes: float arithmetic is denied in every crate and allowed only in the analysis modules the specification names (Greeks and IV, research statistics). The indicator number type is decided before M1, with the definitions reviewer | `CLAUDE.md` §7; task M0-04 |
| RV-07 | **No checkpoint policy for the journal database.** SQLite's default checkpoint runs inside a commit on the writer and makes that commit much slower. That is the tail latency the storage decision rests on | Confirmed: 10 names a checkpoint only for recording files | 10 §2 states the policy: no automatic checkpoint inside a commit; the writer checkpoints between batches. Task M0-52 reports commits near a checkpoint separately. The thresholds come from the measurement | 10 §2; tasks M0-21, M0-52 |
| RV-08 | **The bridge allowlist might enforce nothing.** In Tauri 2 an app's own commands are open to every window unless the build declares them, and listening to events needs a broad permission that breaks "exactly seven calls" | Not verified here; consistent with Tauri's documentation as I know it | The build declares the commands so the capability file governs them; the topic stream uses a channel handed to `subscribe`, with no event permission. The spike M0-37 proves both first | Tasks M0-37, M0-39, M0-42 |

## 2. Settle before M1

These do not block M0. They become the first inputs of the M1 planning, as their own decision
record, except the three marked "now", which are one-line corrections that fit ADR-0036.

| # | Finding | Checked | Recommended fix | When |
|---|---|---|---|---|
| RV-09 | Order table (08): no row for a fill that arrives while SUBMITTING, an amend from PARTIAL, a cancel by the venue from ACKED or PARTIAL, or a timeout or reject while CANCEL_PENDING | Confirmed | Add the rows and their tests | M1 planning |
| RV-10 | Protection table (08): an exit can start only from COVERED, so a hard stop has no legal path while protection is being placed, repaired or replaced | Confirmed | Allow EXIT_MODE from OBLIGATED, PLACING, GAP and REPLACING | M1 planning |
| RV-11 | Resume after a journal failure goes straight to READY (T-FSM-097), but the emergency log is replayed only at the next start (10 §2) | Confirmed | Such a Resume passes through REPLAYING and RECONCILING | M1 planning |
| RV-12 | A restart can drop the kill switch: boot ends in READY whatever the persisted switch says (T-FSM-095), and it can be engaged only from READY although 16 §7 allows it while HALTED | Confirmed | Boot ends in EXIT_ONLY when the switch is engaged; the switch is accepted in every mode | M1 planning |
| RV-13 | A live approval covers a strategy version, but a strategy names its scanners by id only. Editing a scanner changes what trades live without a new approval | Confirmed: 12 §9.3, 16 §8 | The approval also binds the scanner versions and exit settings it was studied with; a change returns the strategy to Dry Run only | M1 planning (built in M3) |
| RV-14 | M1 builds order handling before M1b has tested the brokers' real behaviour | Confirmed: 27 | Owner's choice. Recommended: write the M1b task list now and run the spike beside M0, since it is outside the product code and its results shape RV-09 | **Now** (decision) |
| RV-15 | The mode flags have two writers: REQ-A-005 gives them to the ModeController, yet 18 lists `mode.dry_run.live` and `mode.environment` as config fields that `config.apply` could change without the Go Live checks | Confirmed | `config.apply` refuses any mode field; only the mode commands change them | M1 planning |
| RV-16 | The operating system may slow a hidden app's timers (App Nap on macOS) while engine-side stops are armed | Not verified here | Hold a system activity assertion while a position is open, through a safe crate named in an ADR | M1 planning |
| RV-17 | The heartbeat check runs on the thread it watches, so a stalled core cannot halt itself | Confirmed that 04 and 20 name no separate watcher | A watchdog on another thread latches HALTED and alerts | M1 planning |
| RV-18 | Rollback of a strategy version that names an archived scanner has two rules: 12 §9.7 refuses it, 19 §4 applies a new version without the scanner | Confirmed | Keep the refusal; correct 19 | **Now** |
| RV-19 | One unqualified quote on any contract makes the platform DEGRADED, and Go Live needs NORMAL (16 §7) | Confirmed as written | Count only contracts with exposure or a pending entry | M1 planning |
| RV-20 | The risk budget is summed "across all accounts" (REQ-RSK-005) but compared with one account's equity (30 §3); Dry Run trades are not mentioned | Confirmed | Define the budget per account and per book | M1 planning |
| RV-21 | The IBKR port defaults in 18 are 7497 and 7496, which are TWS ports. IB Gateway uses 4002 (paper) and 4001 (live) | Confirmed in 18; the gateway ports are from IBKR's documentation | Change the defaults to 4002 and 4001 | **Now** |

## 3. Notes

| # | Note | Answer |
|---|---|---|
| RV-22 | Task M0-19 (rule schema types) has no consumer in M0 | Kept: 12 §9.12 places these types in M0. Its "Done when" gets a real test, as does M0-36 |
| RV-23 | R14: the UI's validation library rejects whole numbers as large as a nanosecond timestamp when asked for an integer | Confirmed (zod 4). Task M0-44 validates `ts_ns` as a plain number |
| RV-24 | R2 and R8: the pinned Tauri probably offers script evaluation with a result; the standard file lock is stable since Rust 1.89 | Both make the readings easier. Still proven by M0-37 and M0-27 |
| RV-25 | Task M0-08: branch protection on a private repository needs a paid GitHub plan | The owner checks the plan before M0-08 |
| RV-26 | About 246 option contracts are watched across three instruments; IBKR allows about 100 market-data lines by default | Input for M1b (T-CONF-024) and for the data choice before M2 |
| RV-27 | The recorder starts in M2, and a missed 0DTE session cannot be recorded later | Input for the M1b list: record as soon as the licence allows |
| RV-28 | A live approval is refused for a missing study or low counts, but not for a study that failed | Input for the M3 list; the approval stays the owner's decision |

## 4. From the owner's question on the steering files

The five old always-on files became one, the root `CLAUDE.md`, and `.kiro/steering/intellect.md`
includes it. Most of the old text was already in the specification or was out of date (four
brokers, the old slices). Compared line by line, three rules that used to be always on are now
only in the specification:

| # | Proposal | Changes |
|---|---|---|
| ST-1 | Add three lines to `CLAUDE.md` §5: live always starts in Dry Run and Go Live is an explicit, re-authenticated command that does not survive a restart (ADR-0015); every adapter declares its capabilities and the engine never emulates a missing one (REQ-A-031); a ContractId is the only identity of an option, and an account is venue, environment and number (05) | `CLAUDE.md` §5 |
| ST-2 | From M0, every session that works on engine code also loads the authority laws (06) and the identities (05). This is done by two pointer files that include those spec files, with no copied text: one scoped steering file for Kiro and one `CLAUDE.md` inside `crates/`. One copy of each rule stays the rule (ADR-0034) | A new M0 task; to verify: the include syntax of both tools |
| ST-3 | The owner's review rule: an independent review of every milestone task list and every exit report before the owner signs | `CLAUDE.md` §4 |

## 5. What approval of this register does

1. Task M0-01 finishes as planned: the pull request of the frozen state, unchanged.
2. Task M0-02 writes ADR-0036 with the sixteen readings, the fixes of RV-01 … RV-08, the three
   "now" rows and ST-1 … ST-3, and updates the M0 task list to match. The owner reads it and
   renews the freeze.
3. The rows marked "M1 planning" wait in this register until the M1 task list is written.

## 6. Second review: the change set of ADR-0036 and the updated M0 list

On 2026-12-23, after the owner approved this register, two fresh Opus 5.6 readers checked the
uncommitted change set: one the specification edits and `CLAUDE.md`, one the M0 task list, the CI
file and the tool behaviour the tasks rely on. Every finding was checked against the text before
it was acted on. All are settled in the text; none needed a requirement changed.

**Verdict of both readers:** the architecture is sound and M0 is buildable; do not renew the
freeze on the first draft; yes after the corrections below.

| # | Finding | Settled in |
|---|---|---|
| 2R-01 | Blocker. The first draft refused a reused key that came with a different body. REQ-A-017 says a reused key always returns the first answer, and the rule needed every command body stored | The refusal is removed (05 §1, 19 §1); ADR-0036 point 13 |
| 2R-02 | Blocker. The spike M0-37 needs the Rust toolchain, which its task did not require | M0-37 needs M0-57 |
| 2R-03 | Blocker. The first generated contract files would fail the UI's dead-file and style rules before the task that exempts the generated folder | M0-43 runs before M0-31 and names the exempted rules |
| 2R-04 | Blocker. M0-28 tested a refusal with a reason code that M0 does not register | M0-28 tests the shape with a code of M0 |
| 2R-05 | The checkpoint rule had two thresholds that contradicted each other, and a forced mode that waits for readers | One threshold, passive mode, never fails a commit (10 §2); M0-21, 22, 51, 52, 54 |
| 2R-06 | The rollback correction refused the whole operation where 12 §9.7 refuses one strategy version | 19 §4 matches 12 and 26 |
| 2R-07 | 19 §2 still named `research` as owner of two operations that moved to `runtime` | 19 §2 |
| 2R-08 | The M1b exception was missing from the "one milestone at a time" rules | 27 intro, §1 and §2; `CLAUDE.md` §2 |
| 2R-09 | The id rule also banned security randomness and left out the random part of a scanner or strategy id | 05 §1, 02 |
| 2R-10 | The six-decimal rule would have refused a broker's own values | 05 §2 covers the owner's input only |
| 2R-11 | No code for an apply of an unknown draft, and none for a journal failure before the safety states exist | `UNKNOWN_ID`; `HALTED_RESUME_REQUIRED` until restart (05 §5, 19 §4, 27 §2) |
| 2R-12 | No task built the injected clock; the seeded id source would repeat ids after a restart | M0-16 (clock), M0-12 and M0-33 (the source continues where the journal ended) |
| 2R-13 | Nothing said which configuration version exists before the first apply | Version 1 with the manifest defaults (19 §4, 10 §3a; ADR-0036 §F) |
| 2R-14 | Ten tasks missed a prerequisite, and two enums were defined twice | "Needs" columns and §8; M0-16 owns every enum of 05 §4 |
| 2R-15 | The allowlist test could pass on any error; app commands come under Tauri's access control only when declared in the build | M0-37 (d), M0-39, M0-42 with a declared, ungranted probe command |
| 2R-16 | A badly typed argument is refused by Tauri before the handler, so it would not answer `INVALID_SHAPE` | M0-39: handlers take the raw body |
| 2R-17 | Clippy has no test allowance for float arithmetic; lints reach a crate only through a line in its manifest | M0-04, M0-05, M0-09 |
| 2R-18 | `ts-rs` writes 64-bit integers as `bigint` unless configured | M0-28 |
| 2R-19 | The `rust` CI job needs Node once the shell joins; the two tools were never installed locally; the manual measurement workflow must be on `main` before it can start | M0-07, M0-57, M0-53 |
| 2R-20 | Branch protection: a matrix job reports one check per system; the owner's own pushes must not bypass | M0-08 |
| 2R-21 | The measurement could not name thresholds that a later task sets, and missed records that wait behind a checkpoint | M0-51 declares the thresholds; M0-52 measures each |
| 2R-22 | M0-19 had no catalogue entry to test against and used an unregistered reason code | M0-19 tests an entry it builds and returns a typed error |
| 2R-23 | ADR-0036 miscounted the register rows, left out reading R16, and did not flag the points that go beyond the two approvals | ADR-0036 rewritten, with section F |
| 2R-24 | The reserved name `DUPLICATE_COMMAND` has no use under REQ-A-017 | Kept as frozen; input for the M1 planning |

Tool behaviour the second reader confirmed in documentation is listed in ADR-0036 under
"Verification". It stays "to confirm" until the task that depends on it runs (M0 list, rule 7).

**Confirmation read.** A third fresh reader then checked only the corrected text for
consistency. It found the decisions consistent across the record, the specification and the
list, and eleven points in the wording and the task order, all settled:

| # | Finding | Settled in |
|---|---|---|
| 3R-01 | The UI tasks used the generated contract without needing the task that generates it, and nothing said what the contract version is | M0-44 needs M0-31; the version is the hash of the generated files (19 §1, M0-31, M0-45; ADR-0036 §F) |
| 3R-02 | Rule 3 asked for `cargo xtask check` from tasks that run before it exists; engine tasks could start before the CI job | Rule 3; M0-11, 12, 16, 17 and 20 need M0-07 |
| 3R-03 | More missing prerequisites (the architecture test before M0-36 and M0-38; the generated version before M0-33) | "Needs" columns and §8 |
| 3R-04 | No task put the measured checkpoint threshold into the code, and the measurement needs to vary it | M0-22 (a parameter), M0-52, M0-54 |
| 3R-05 | 10 §2 counted the frames in the file, the task the frames not yet checkpointed | 10 §2 and ADR-0036 point 18 use the task's wording |
| 3R-06 | The first configuration record had no rule for its mandatory idempotency key | A content hash of the cause and the body hash (19 §4, M0-18) |
| 3R-07 | Three wrong section numbers into 27 | This register and ADR-0036 §F |
| 3R-08 | The lock and request files were in one of three data-directory listings | 10 §1, 25 §7 |
| 3R-09 | Removing the request file was in no task | M0-27, M0-40 |
| 3R-10 | `topic.research` still names `research` as publisher of run progress | Left as frozen; input for the M3 list (ADR-0036) |
| 3R-11 | The indicator number type was not on the list of decisions before M1 | ADR-0036 "Left for the M1 planning"; M0 list §10 |
