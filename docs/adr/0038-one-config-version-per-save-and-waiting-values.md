# ADR-0038 — One configuration version per save, and values that wait to take effect

> **Amended by ADR-0044 on 2026-12-24**: section B, CR-115; reading D17 on `mode.rth_restart_blackout`; its two notes on the state of the ModeController. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.
> **Amended by ADR-0047 on 2026-12-24**: the check of a draft gets its answer. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-52 (2026-12-24): rows CR-114 and CR-115 of
`docs/proposals/2026-12-24-ui-and-controls-register.md` as recommended, by the way "Before
M0-21" of its §7 point 4. This record and its edits were read by Claude Opus 5.6 on
2026-12-24: a first read (one blocker, five major and seven minor points), a confirming
read (two major and six minor points) and a final read (four minor points), all worked in
(Verification). **The owner renewed the freeze with this record on 2026-12-24** (decision
D-56).
**Changes the wording of one requirement:** REQ-CFG-009 (CR-115). No requirement is added or
retired.
**Amends:** ADR-0016 (what a ConfigReceipt holds); ADR-0036 (the correction RV-15 is written
here, for the three fields only the mode commands write, and no longer waits for the M1
planning); the
M0 task list approved by D-45 and confirmed by D-47.
**Keeps unchanged:** every other row of the register, none of whose text is written here; the words
"when no exposure" of the class `NEXT_FLAT`; the body and the answer of `config.validate`; the
class of every field of 18.

## Context
The owner asked on 2026-12-24 whether the built pages are well connected to the specification.
The answer is a change register of 41 rows (CR-98 … CR-138). Two of its rows touch what M0
builds, so the register gave them a date:

- **CR-114.** REQ-UI-040 asks for one Review & save step "that the engine checks as a whole and
  saves as one new version or none". The frozen contract applied one section at a time: 19 §4
  sent `config.apply` with a `section`, the M0 list had `config.save_draft` hold "a draft for
  the section", and 08 ran the version machine "per section". Edits in three sections were
  three applies and three versions, and a refusal of the second left the first in force.
- **CR-115.** REQ-CFG-011 asks the screen to show saved, effective and open-trade versions
  apart. The frozen text had no place for a value that is saved and not yet in force: 08 had no
  state for it, the `config` topic said only APPLIED or REJECTED, and 10 kept "the one effective
  version number". Read together, a change that waits for a flat book or for a restart was not
  journaled while it waited: a restart lost it, and a change of the class `RESTART` could never
  arrive.

M0 builds both: the operation types (M0-29), the read of `config.section` (M0-30), the
ConfigAuthority (M0-32) and the table `config_effective` (M0-21, M0-23). The register was
written before any Rust code existed. When this record was written, three tasks that the two
rows touch were built (section E).

The owner accepted the two rows as recommended and chose to settle them before task M0-21
(D-52). No other row of the register was accepted then. D-54 later accepted the open rows by
delegation; their text is not written, and this record relies on none of them. This record
therefore writes only what the
two rows say, leaves every sentence that needs an open row as frozen (sections B and C), and
names each point where it had to go a step further (section D).

## Decision

### A. Applied with this record

The text of this section binds once the owner renews the freeze.

**Terms.** The **latest version** is the configuration version applied last; there is one
version number for the whole configuration. A value is **in force** when the engine uses it. A
value **waits** when its version is applied and the value is not yet in force.

#### CR-114: one draft, one version or none

1. **A draft is one set of edits across any sections.** `config.save_draft` carries the edits
   by field id and names no section (19 §4).
2. **`config.validate` checks the draft as a whole, and `config.apply` makes one version or
   none.** When any value of the draft is refused, no version is made and no value of the draft
   is applied (19 §4, 08 T-FSM-102 … T-FSM-104, 26 scenario 20).
3. **`section` leaves the apply command.** `config.apply` names the draft only, by its
   `draft_hash`, a hash of the draft's content (19 §4; section D, D10).
   `QUERY config.section` stays as the read of one section (19 §4).
4. **The version machine of 08 is one machine for the configuration.** No section has a machine
   or a version number of its own (08, 10 §3a).
5. **A draft that carries `mode.environment` or a `mode.dry_run.*` field is refused** with the
   existing reason code `CONFIG_VALIDATION_FAILED`, the field named in the evidence, and no
   version is made. These are three fields of the manifest: `mode.environment`,
   `mode.dry_run.paper` and `mode.dry_run.live`. Only the ModeController writes them, through
   the mode commands (REQ-A-005), so a draft across sections can never carry a change of the
   environment or of Dry Run past the Go Live checks (19 §3, §4, 08 T-FSM-103, 18, 26
   scenario 81).
6. **This writes the confirmed finding RV-15 more narrowly than D-46 accepted it** ("it refuses
   any mode field"). `mode.auto_dry_run_after_live_trade`, `mode.fee_final_timeout_min` and
   `mode.operating_mode` stay settings. CR-114 said so, and D-52 accepts it. RV-15 leaves the
   rows of ADR-0036 that wait for the M1 planning. The row names five settings that stay: these
   three and the two manual routes. It does not name `mode.rth_restart_blackout`; the text
   says "the two manual routes aside, every other field of this table stays a setting",
   because only the three named fields are refused (section D, D17).
   **The two manual routes are the exception: this record writes nothing about a manual route
   in a draft or a rollback.** The row gives one reason for its five settings: they "have no
   command of their own". That is not true of the live manual route, which Go Live sets
   (16 §4a). So the one clause of CR-114 that names the manual routes among the settings is
   held open (section C), and 18 and 19 §4 say only that the question is not written and that
   the frozen rules on the routes stand.
7. **A rollback or an import leaves the three refused fields as they are**, whatever the
   earlier version or the bundle holds for them, so a version saved in another environment is
   not refused whole. The new version of a rollback takes them from the latest version and has
   no change line for them; the draft an import makes does not carry them (19 §4,
   08 T-FSM-106, 18; section D, D18). What a rollback or an import does with a manual route is
   not written by this record (section C).

#### CR-115: applied is not yet in force

8. **An apply journals the new version at once, whatever the classes of its fields**, as one
   `ConfigVersionApplied` record (19 §4, 08 T-FSM-104).
9. **Each changed field then takes effect by its own class** (18 §Activation, 08 T-FSM-235 …
   T-FSM-239). `HOT` and `NEXT_TRADE` never wait. `NEXT_FLAT` waits while its condition does not
   hold. `RESTART` waits for the next engine start.
10. **For a field that waits, the engine keeps the value in force and the value waiting**, and
    uses the value in force (18, 10 §3a `config_effective`).
11. **The moment a waiting value takes effect is a journal record of its own**,
    `ConfigFieldsActivated`, which 10 §2 names (10 §2, §3a).
12. **Both values are published**, on the `config` topic and by `QUERY config.section` (19 §4,
    §5).
13. **A waiting change survives a restart**, because its version was journaled when it was
    applied (18, 08 T-FSM-238, 26 scenario 80).
14. **A later version replaces a waiting value that has not taken effect, and the journal says
    so**: the change line of the later version records that the old value was still waiting
    (10 §3a, 08 T-FSM-239). The contract has no delta of its own for it: the `APPLIED` delta of
    the later version carries the whole waiting list, and 19 §4 says how a screen reads the
    replacement from that list (section D, D9).
15. **A rollback is a new version** whose fields take effect by their class like those of any
    other version (08 T-FSM-106, 18, 19 §4).
16. **A trade's ConfigReceipt holds the values in force at its entry decision**, not the body
    of the version it names, and names the fields that were waiting (REQ-CFG-009, 10 §2, §3,
    12 §4 "Strategy fidelity", 26 scenarios 46 and 80).
17. **10 replaces "the one effective version number" by the latest version and its waiting
    fields.** The table `config_effective` is defined: one row per field whose applied value is
    not yet in force (10 §3a).

#### The requirement whose words change

| | Words |
|---|---|
| **REQ-CFG-009, old** | Every trade SHALL persist a ConfigReceipt written in the same journal record as its entry decision: the config version and hash, the resolved value of every setting that influenced the decision, sizing and exits (lane rules, strike tolerance, VOG settings, shield, target with its source, risk capital, risk fraction, loss per unit, caps, windows, cooldown), and the observed value each gate compared against it. |
| **REQ-CFG-009, new** | The old words, unchanged, followed by: The resolved values SHALL be the values in force at the entry decision, not the body of that version, and the receipt SHALL name every field whose applied value was still waiting to take effect at that moment (18). |

REQ-UI-040, REQ-CFG-003, REQ-CFG-004, REQ-CFG-005, REQ-CFG-007, REQ-CFG-011, REQ-A-005 and
REQ-API-006 were read against this record. Their words stand: REQ-UI-040 already asks for one
save "as one new version or none" and for a change that waits to be "shown as saved but not yet
in force"; this record makes the contract able to do it.

#### Changed text, file by file

**01, scope and requirements**

| Place | Old words | New words |
|---|---|---|
| REQ-CFG-009 | As above | As above |

**04, architecture**

| Place | Old words | New words |
|---|---|---|
| §6, step 1 | "… and replay `emergency.log` into the journal. Failure → HALTED." | The same, followed by: before step 2 the engine journals `ConfigFieldsActivated` for every waiting value of the class `RESTART`, so those values are in force before any component reads the configuration; the records of `emergency.log` come first; if that record cannot be committed, the engine is HALTED and the values in force stay |

The other steps of §6 are unchanged.

**05, identities**

| Place | Old words | New words |
|---|---|---|
| §5, `CONFIG_VALIDATION_FAILED`, the remark after the evidence schema | "`target` is the config section or the definition id" | "`target` is the definition id, or the text `config` for a settings draft: such a draft can span sections (19 §4), so each problem names its field" |

The code, the category, the text and the evidence schema of the entry are unchanged.

**08, state machines**

| Place | Old words | New words |
|---|---|---|
| Heading | "Config version (ConfigAuthority, per section)" | "Config version (ConfigAuthority, one machine for the configuration; ADR-0038)", with two sentences below it: a draft is one set of edits across any sections, a version is one version of the whole configuration, and no section has a machine or a number of its own |
| T-FSM-102 | "Validation passes (schema, bounds, cross-field, venue capability)" | "Validation of the whole draft passes (schema, bounds, cross-field, venue capability)" |
| T-FSM-093, in the platform-mode machine | "Integrity fails" | "Integrity fails, or a record of start-up step 1 cannot be committed (04 §6)". The result, HALTED, is unchanged |
| T-FSM-103 | "Validation fails" → "REJECTED(reason)" | "Validation fails for any value of the draft, or the draft changes nothing. A draft that carries `mode.environment`, `mode.dry_run.paper` or `mode.dry_run.live` fails it: only the mode commands write these fields (REQ-A-005)" → "REJECTED(reason): no version is made and no value of the draft is applied" |
| T-FSM-104 | "Apply at atomic boundary" → "APPLIED (effective, new version)" | "Apply: one `ConfigVersionApplied` record for the whole draft, journaled at once whatever the classes of its fields" → "APPLIED: a new version, the latest. Each field it changes takes effect by its class (the table below)" |
| T-FSM-106 | "APPLIED (as a new version number)" | "APPLIED as a new version number. Its fields take effect by their class like those of any other version; `mode.environment` and the `mode.dry_run.*` fields stay as they are: the new version takes them from the latest version (19 §4). What a rollback does with a manual route is not written here (18). A rollback whose new version would differ from the latest version in no value makes no version and ends REJECTED, as a draft that changes nothing does" |
| A second table in the same section, new | — | A field of the latest version is IN_FORCE or WAITING: T-FSM-235 (a change that does not wait: in force once the version's record is committed), T-FSM-236 (a change that waits: both values kept and published), T-FSM-237 (the moment comes: IN_FORCE once the journaled `ConfigFieldsActivated` is committed), T-FSM-238 (a restart with the condition of `NEXT_FLAT` still not met: still WAITING, rebuilt from the journal), T-FSM-239 (a later version changes the field again: the value that waited never takes effect, and the record says so) |

T-FSM-101 and T-FSM-105 are unchanged. The refusal of the three mode fields has no transition
of its own: it is the same state, the same result and the same code as T-FSM-103, so it is
written there. The new ids are T-FSM-235 … T-FSM-239; the number 234 is not used. The config
machine never named a draft by a number, so the name of a draft (section D, D10) changes no
row of it. T-FSM-093 belongs to the platform-mode machine: 04 §6 step 1 as written here can
end the start in HALTED, and the machine had no trigger for it.

**10, storage**

| Place | Old words | New words |
|---|---|---|
| §2, the list of event families | "`ConfigVersionApplied`, the definition lifecycle events of §3b" | "`ConfigVersionApplied`, `ConfigFieldsActivated` (a waiting value of the configuration took effect, §3a), the definition lifecycle events of §3b" |
| §2, the ConfigReceipt paragraph | "… commit together or not at all (REQ-CFG-009). A later adjustment …" | One sentence added between the two: "Its resolved values are the values in force at that decision, not the body of the version it names, and it names the fields that were waiting then (18 §Activation)." |
| §3, `config_receipts` | "`resolved_json TEXT NOT NULL, -- every setting that mattered, with value and source`" | The comment reads "every setting that mattered, with the value in force at the entry decision and its source", and a column follows: "`waiting_json TEXT NOT NULL, -- [field id]: the fields whose value in config_version was still waiting then`" |
| §3a, row `config_effective` | "The one effective version number", built from `ConfigVersionApplied`, content defined in 18 | "One row per field whose applied value is not yet in force: the value in force, the value waiting, the version that holds it and what it waits for. Empty when nothing waits (defined below)", built from `ConfigVersionApplied` and `ConfigFieldsActivated`, content defined in 18 §Activation |
| §3a, row `config_audit` | "Per change: field, old value, new value, time, reason" | "Per change of a version: field, old value, new value, time, reason, what the new value waits for (nothing, `NEXT_FLAT` or `RESTART`), and whether the old value was itself still waiting" |
| §3a, after the paragraph on the instrument registry, new | — | The paragraph "The latest version and its waiting fields": one version number for the whole configuration; the latest version is the highest number in `config_versions`; the `CREATE TABLE config_effective` (columns `field` as the key, `in_force`, `waiting`, `version`, `waits_for`); and the two records that write it, with the rule for each, so that a rebuild replays them to the same rows. The values of the latest version are in force with two exceptions: a field with a row uses the row's `in_force` value, and the state the ModeController holds (16 §1) is not read from a version (section D, D18). The key of `ConfigFieldsActivated` hashes the listed fields in the order of their field ids; its byte form is fixed with the event's registry entry, in M1 |

**12, rules and signals**

| Place | Old words | New words |
|---|---|---|
| Opening paragraph | "the effective config version and the active evaluation plan" | "the configuration in force (18 §Activation) and the active evaluation plan" |
| §4 "Strategy fidelity", the ConfigReceipt bullet | "… what each gate observed against it. Trade Story shows it …" | One sentence added between the two: "The resolved values are the values in force at that moment, not the body of the version, and the receipt names the fields that were waiting (18 §Activation)." |
| §4 "Strategy fidelity", the bullet "Saved ≠ effective." | "The UI shows the saved version, the engine's effective version and the version each open trade runs under; a setting is shown as active only after the engine acknowledges it (REQ-CFG-011, REQ-CFG-003)." | "**Saved ≠ in force.** The UI shows the latest saved version, which of its values still wait beside the values in force (18 §Activation), and the version each open trade runs under; a setting is shown as active only after the engine says it is in force (REQ-CFG-011, REQ-CFG-003)." |

**18, config manifest**

| Place | Old words | New words |
|---|---|---|
| After the entry format, new section "Activation: when an applied value takes effect" | — | A table of the four classes (when the new value is in force, and whether it waits). One paragraph: "from the record on" means a committed record, one that `durable_seq` covers, and until then every decision uses the earlier version and its values. Seven rules for a field that waits: two values; the moment it takes effect is a journal record of its own; it survives a restart; a later version replaces it; a rollback is a new version; the ConfigReceipt holds the values in force; a `NEXT_FLAT` value never takes effect under new exposure. One paragraph: the state the ModeController holds is not read from a version, and `QUERY config.section` returns that state as the value in force; for the two manual routes the table's "in force from the version's journal record on" is not asserted either |
| Under the Mode table, two new paragraphs | — | `mode.environment`, `mode.dry_run.paper` and `mode.dry_run.live` are written only by the ModeController; a settings draft that carries one is refused; a rollback or an import leaves them as they are, which means the new version takes them from the latest version and has no change line for them. The two manual routes aside, every other field of the table stays a setting. Of the manual routes the second paragraph says only this: whether a settings draft or a rollback may carry a manual route, how such a change reaches the ModeController and what its value is compared with are not written by this record (section C), and the frozen rules on the routes stand (16 §1, 16 §4a, 21 §5, REQ-DRY-009) |

The entry format, every field row and every class are unchanged.

**19, UI contract**

| Place | Old words | New words |
|---|---|---|
| §2, `QUERY config.section` | "Return effective values with version" | "Return one section's values in force with its waiting values and the latest version" |
| §2, `COMMAND config.save_draft` | "Save a draft" | "Save a draft: one set of edits across any sections" |
| §2, `COMMAND config.validate` | "Validate a draft" | "Validate a draft as a whole" |
| §2, `COMMAND config.apply` | "Apply a validated draft as a new version" | "Apply a validated draft as one new version or none" |
| §2, `COMMAND config.import` | "Import a config bundle as drafts" | "Import a config bundle as one draft" |
| §2, `EVENT topic.config` | "Publish effective versions per section" | "Publish the latest version with every waiting field" |
| §3, `CONFIG_VALIDATION_FAILED` | "A config or Studio draft fails validation", REQ-CFG-003 | "A config or Studio draft fails validation. A settings draft that carries `mode.environment` or a `mode.dry_run.*` field fails it (§4)", REQ-CFG-003, REQ-A-005 |
| §4 "Config apply", the command | "`COMMAND config.apply` `{ "section": "shields", "draft_version": 43 }` → accepted `{ "command_id": … }`" | "`COMMAND config.apply` `{ "draft_hash": "9f1c…" }` → accepted `{ "command_id": "01JD…" }`", with the rule of one version or none. The field `draft_version` leaves the command (section D, D10). Before it, new: the body of `config.save_draft`, `{ "values": { field id: value } }`, and its accepted answer, `{ "command_id": "01JD…", "draft_hash": "9f1c…" }`; the paragraph "The name of a draft", which defines `draft_hash`; and one sentence for `config.validate` |
| §4 "Config apply", the outcome | "`{ "section": "shields", "version": 43, "state": "APPLIED", "effective_ts_ns": … }` or `{ "state": "REJECTED", "reason_code": "CONFIG_VALIDATION_FAILED", "evidence": { … } }`" | Three deltas: `APPLIED` with `version`, `applied_ts_ns` and the `waiting` list, whose items are the waiting item (`field`, `in_force`, `value`, `version`, `waits_for`); `REJECTED` as before, with its evidence written out; `IN_FORCE` with the fields whose waiting values took effect. The `APPLIED` bullet says how a screen reads a replaced waiting value from the list. Before them, new: the waiting item and the snapshot `{ "version", "waiting" }`. Every example is one object in a code span on one line, and an ellipsis stands only for a value or for the end of an id, as in the frozen examples, so the built test of this section can read each of them |
| §4 "Config apply", new | — | The request of `QUERY config.section`, which names a section by its heading in 18, as M0 names it, and its answer: `version`, `values` (the values in force) and `waiting`, without the section it was asked for; for the state the ModeController holds, the value in force is that state. The paragraphs on the fields the mode commands own: the three refused fields, and for the manual routes the same sentences as in 18 (not written by this record; the frozen rules stand). The paragraph on rollback and import, with what "leaves them as they are" means for each, and with the rule that a rollback which changes nothing makes no version and ends `REJECTED` |
| §4, the draft sentence | "A settings draft is held in memory by the ConfigAuthority and is lost when the engine stops; only an applied version is journaled. An apply that names a draft the ConfigAuthority does not hold is refused with `UNKNOWN_ID`." | The same facts, kept, in a new list, "The life of a draft": the ConfigAuthority holds one draft, in memory; a new `config.save_draft`, or the draft a `config.import` makes, replaces it; when another version is applied the held draft is dropped, because its base is no longer the latest version; an apply that names a hash the ConfigAuthority does not hold is refused with `UNKNOWN_ID`; an accepted apply ends the draft, applied or rejected, and an apply refused before it is accepted leaves it held; a draft that fails `config.validate` is no longer held; a field id the manifest does not hold fails the check; a change line is written only for a value that differs from the latest version, and a draft that changes nothing makes no version and ends `REJECTED` with `CONFIG_VALIDATION_FAILED`. The last rule does not speak for the two `mode.manual_route.*` fields (section D, D10; section C) |
| §5, topic `config` | Snapshot "effective versions per section"; deltas "applied, rejected" | Snapshot "the latest version, and every waiting field with its value in force and its value waiting"; deltas "applied, rejected, a waiting value took effect" |

The paragraphs on `reauth` and on version 1 at the first start are unchanged.

**21, security**

| Place | Old words | New words |
|---|---|---|
| §5 | "A `config.import` only makes drafts; applying them is a `config.apply`." | "A `config.import` only makes a draft; applying it is a `config.apply`." |

**26, testing**

| Place | Old words | New words |
|---|---|---|
| Scenario 20, `CONFIG_APPLY_REJECT_ROLLBACK` | "Invalid hard stop rejected; valid one applied; rollback restores; open trade keeps its version" | "One draft with edits in two sections, an invalid hard stop among them → refused whole: no version is made, no value of the draft is applied, and the draft is no longer held, so a second apply of its `draft_hash` is refused with `UNKNOWN_ID`; the edits saved again with a valid hard stop get another `draft_hash` → one new version that holds the edits of both sections; rollback restores both as one new version; open trade keeps its version". REQ-UI-040 joins its requirements |
| Scenario 46, `CONFIG_RECEIPT_TRUTH` | Ends "… the UI shows saved, effective and open-trade versions apart" | The same, followed by: "with a changed `instrument.SPX.strike_window` still waiting at the entry decision, the receipt holds the value in force, not the value of the version it names, and names the field as waiting" |
| Scenario 80, new | — | `CONFIG_WAITING_VALUES`: one draft with a `HOT`, a `NEXT_FLAT` and a `RESTART` field while a position is open; one version; two fields wait; the receipt names them; a restart; a later version replaces a waiting value; the rebuild gives the same rows |
| Scenario 81, new | — | `CONFIG_MODE_FIELDS_REFUSED`: each of the three mode fields in a draft is refused whole, with no version; a rollback to a version saved in the other environment is not refused, and the environment and Dry Run in force are unchanged after it (the scenario asserts on the state, not on the body of a version); the draft an import makes does not carry them. The scenario says nothing of the manual routes |
| §5, new rows | — | T-CFG-003, T-CFG-004 and T-CFG-009, the tests of REQ-CFG-003, REQ-CFG-004 and REQ-CFG-009. T-CFG-003 includes the draft and the rollback that change nothing, and the name of a draft: an apply that names a replaced or dropped draft is refused `UNKNOWN_ID`; T-CFG-004 includes the committed record and the rule that a `NEXT_FLAT` value never takes effect under new exposure |

**28, pages and flows**

| Place | Old words | New words |
|---|---|---|
| F6 | "Configuration draft → validate → apply. The new version applies to the next trade; open trades keep their entry version (REQ-CFG-005)." | "Configuration draft → validate → apply: one draft, one new version. Each changed setting takes effect by its class (18 §Activation); open trades keep their entry version (REQ-CFG-005)." |

**00, index**

One status line is added under the line of D-51. It names this record, says who read it and
says that the freeze is not yet renewed. The architect replaces it at the freeze.

**The M0 task list** (`docs/proposals/2026-12-23-m0-task-list.md`)

| Place | What changed |
|---|---|
| Head | A dated note: corrected by this record, read twice by Claude Opus 5.6, the freeze not yet renewed. The three correction tasks, M0-21 and every task after it start only once the freeze is renewed |
| §2 | T-A-007 names the rows of `config_effective`; T-CFG-003 (M0 part) is added for M0-32 |
| §5 | The four config rows say: values in force, the waiting list and the latest version; one draft with no section; an apply that names no section and journals one version or none; a snapshot of the latest version and the waiting list. A new paragraph says what M0 builds of the waiting values and what M1 builds |
| M0-21 | `config_effective` exactly as its `CREATE TABLE` in 10 §3a; `config_audit` with the two added pieces; the check of `waits_for` and the key are tested |
| M0-22 | Needs M0-59 |
| M0-23 | The projection follows rule 1 of 10 §3a for a line that waits, tested with records a test builds by hand |
| M0-25 | The fixture journal holds lines that wait and lines that replace a waiting value |
| M0-30 | The read returns the values in force, the waiting items and the latest version; the M0 manifest holds no field whose value in force is the ModeController's state; needs M0-60 |
| M0-32 | One draft with no section, named by its `draft_hash`, with the life of a draft of 19 §4; the task fixes the bytes that are hashed and commits a test vector; one version or none; a change line only for a value that differs; every change line says what it waits for; a new value is used only after the commit. The tests check that a refusal makes no version, that an unknown field id is refused, that a draft which changes nothing makes no version, that two saves of different edits give different hashes and an apply of the first hash after the second save is refused with `UNKNOWN_ID`, that the same edits saved twice on the same base give the same hash, that the hash is no longer held after another version is applied, and that an applied draft cannot be applied again; needs M0-60 |
| M0-35 | The contract tests run on the shapes of 19 §4 as written here |
| M0-46 | The two commands carry no section; the apply carries the `draft_hash` of the save's answer, which the screen passes on and never computes; the waiting list is passed on unread; needs M0-61 |
| M0-17, M0-18, M0-29, M0-31, M0-44 | Finished tasks: one sentence each that points to its correction task. The rows are otherwise as approved |
| §7 L, new | The correction tasks M0-59, M0-60 and M0-61 (section E), and the one exception to rule 1 of the list: the text of this record, M0-60 and M0-61 are one pull request. It holds the text first, the two corrections join it once the freeze is renewed, and it is merged only with all three in it and the checks green |
| §8, the count, §9, §10 | The order places the three tasks; 61 tasks; two risks; the M1 list builds what M0 leaves; RV-15 leaves the rows that wait for M1 |

M0 still serves four operations and one topic, with one field, `backups.keep`.
`config.validate` is not added to M0.

**The register** (`docs/proposals/2026-12-24-ui-and-controls-register.md`): its status line,
and one dated line. No row is changed.

**ADR-0016 and ADR-0036** carry a dated note at their top.

### B. Accepted, text not yet written

**Until a row's text is written and frozen, the frozen specification stands. No code and no
test may rely on a row of this section.**

| Row | The accepted words that are not written | Waits for | What stands until then |
|---|---|---|---|
| CR-115 | "'No exposure' is the flat of CR-102, in the field's scope: its venue, its instrument, or the platform." | The written and frozen text of CR-102, which defines "flat" once | The words of 18, "`NEXT_FLAT` (when no exposure)", with no further definition. The new text of 18 and 08 speaks of "its condition" and adds nothing to it. Scenario 80 of 26 uses one position on one instrument and a field of that instrument, so it holds under either reading |

### C. Open, and left as frozen

No text of another row of the register is written. The text of section A relies on none of them.

| Open row | What it would change | What this record leaves as frozen |
|---|---|---|
| CR-102 | What "flat" means | Section B |
| CR-116 | Broker fields apply without a restart | Every class of 18. The ten `RESTART` rows stay `RESTART` |
| CR-117 | `HOT` settings that act on an open trade | Every class of 18, and "`affects_open_trades`: always `false`". The new table of 18 says when a `HOT` value is in force and does not say which `HOT` field may act on an open trade |
| CR-118 | Where the label and the help of a setting live | The entry format of 18 |
| CR-119 | The answer of `config.validate`: per field accepted or refused, when it takes effect, whether it needs the password | 19 gives `config.validate` one sentence, "takes the draft and checks it as a whole", and no body and no answer, as before |
| CR-121 | A standing list on the Config screen of what waits | The screens. The contract now publishes what such a list would show |

Frozen sentences that were read for this record and left as they are:

- 16 §7, the row "Config apply": "Refused, except turning Dry Run ON and engaging the kill
  switch" in HALTED. Neither exception is a settings draft after this record, so the row now
  names two things that are not config applies. It is not touched: it is a row of the
  permitted-actions table, which no accepted row changes.
- 06 "Allowed paths", "Config change: UI command → ConfigAuthority → new EffectiveConfig
  version / new plan", and 04 §2, "Effective config versions". Both name the type and the
  authority, not a rule.
- REQ-CFG-011, "saved, effective and open-trade versions". After this record "effective" reads
  as the values in force, which the latest version and its waiting fields give.
- 19 §4, the paragraph on rollback, import and an ARCHIVED scanner (RV-18). A rollback still
  makes one new version; the strategy version that is refused is listed in its evidence.
- 26, AT-08, "The effective version is the applied one", for an alert template.
- 33 §1, "The same session, config version, fill-model settings and seed give byte-identical
  journals". It stays true with this reading: a run starts with every value of its version in
  force, so nothing waits when it begins.
- 17 §1, "the effective alert config version". It reads as the alert settings in force.
- The manual routes: REQ-DRY-001, REQ-DRY-009, 16 §1, 16 §2 (DRY-9), 16 §4a, 21 §5 and
  REQ-UI-040. None is changed. They say: the ModeController holds the manual route per
  environment (16 §1); at every start with a live account linked the live route is set to SIM,
  whatever was saved (16 §4a, REQ-DRY-001); Go Live sets it to the owner's choice (16 §4a); a
  change to `ACCOUNT` in live needs re-authentication, and the first live manual order after a
  route change is refused until the owner confirms the route (REQ-DRY-009, DRY-9); a
  `config.apply` or a `config.rollback` whose result sets the live route to `ACCOUNT` is a
  re-authenticated command (21 §5); and the live manual route is not listed as a field of the
  Config form (REQ-UI-040). The new text of 18 and of 19 §4 names these rules by their place
  and adds none.

**A question not decided by this record: may a settings draft or a rollback carry
`mode.manual_route.live`?** The frozen text allows a settings change of the live manual route
to `ACCOUNT` with re-authentication, and the first live manual order after it still needs the
route confirmation (21 §5, REQ-DRY-009). REQ-DRY-001 can be read as allowing the way out of
the start state through Go Live only. The row CR-101 of the register of this record keeps the
settings way in its words ("through Go Live or through a settings change"), and the row CR-168
of `docs/proposals/2026-12-24-first-use-register.md` concerns the route confirmation. CR-114
as accepted names the manual routes among the settings, and this record holds that one clause
open. On 2026-12-24, after this record was drafted, the owner delegated the open rows
(decision D-54). The answer recommended for this question on the decision sheet
(`docs/proposals/2026-12-24-decision-sheet.md`, part B1), the live route only through Go Live,
is thereby accepted, and it replaces the sentence of CR-101 quoted above. Its text is written
with the mode rows in a later record, before the M1 list. This record relies on neither
reading.

So this record does not write three things: whether a settings draft or a rollback may carry a
manual route, how such a change reaches the ModeController, and what the value of a manual
route in a draft is compared with. 18, 19 §4 and 08 T-FSM-106 say so where the question would
arise, and the no-change rule of 19 §4 and the class table of 18 §Activation do not speak for
the two `mode.manual_route.*` fields. Until the later text is written and frozen, the frozen
words stand, and M0 builds none of it: the M0 manifest holds no mode field.

### D. Points beyond the owner's answer

These were needed to write the two rows without leaving a gap, or they choose one of two
readings. The owner confirms them by renewing the freeze.

| # | Point | What this record writes | The other reading |
|---|---|---|---|
| D1 | Which classes wait | Only `NEXT_FLAT` and `RESTART`. A `NEXT_TRADE` value is in force from the version's record on, for every entry decision after it; an open trade keeps its receipt | `NEXT_TRADE` also waits, until the next entry decision. Nothing could observe that wait, and it would add a record per setting per trade |
| D2 | The reason code for the three refused mode fields | The existing `CONFIG_VALIDATION_FAILED`: the draft fails validation, and the evidence names the field. 19 §3 says so | A new code, with its entry in 05 §5 first. Not needed: the existing meaning fits |
| D3 | `target` in the evidence of `CONFIG_VALIDATION_FAILED` | The text `config` for a settings draft, because a draft no longer belongs to one section | The list of the sections the draft touches. That would change the evidence schema |
| D4 | When a `RESTART` value takes effect | At the next engine start, before any component reads the configuration; the engine journals `ConfigFieldsActivated` at that start (D21) | — |
| D5 | A later value equal to the value in force | Nothing waits for that field any more; the change line still records that a waiting value was replaced | The field waits again with an equal value |
| D6 | The new event | `ConfigFieldsActivated`, stream `config`: the fields whose waiting values took effect at one moment, each with the version that holds the value. Its key is a content hash of that list (05 §1), the fields in the order of their field ids; the byte form is fixed with the event's registry entry, in M1 | One record per field |
| D7 | The change line of `ConfigVersionApplied` | Two pieces added after the reason: what the new value waits for, and whether the old value was itself still waiting. The old value of a line is the field's value in the version before. `config_audit` holds both pieces | A second event beside `ConfigVersionApplied` for "a waiting value was replaced" |
| D8 | The receipt | A column `waiting_json` in `config_receipts`. REQ-CFG-009 says "every field" that was waiting, not only the fields the receipt resolves | Only the waiting fields among the settings that influenced the trade |
| D9 | Names in the contract, and three deltas | `values`; the waiting item `field`, `in_force`, `value`, `version`, `waits_for`; one new state, `IN_FORCE`; `applied_ts_ns` in place of `effective_ts_ns`, because the time of the record is when the version was applied, not when each value took effect. The topic has three deltas: applied, rejected, a waiting value took effect. A replaced waiting value has none of its own: the `APPLIED` delta already carries the whole waiting list, and the journal records the replacement in the change line | Keep `effective_ts_ns`. A fourth delta, `REPLACED`: it tells a screen nothing the `APPLIED` delta before it has not told. A `replaced` list inside the `APPLIED` delta: the same facts twice in one delta |
| D10 | The name of a draft, and its life. **This point goes beyond CR-114**, which does not say how a draft is named; the frozen 19 §4 names it by `draft_version` | **A draft is named by a hash of its content, never by a number.** `config.save_draft` gets a body and an answer in 19 §4, which it did not have, and `section` leaves it as it leaves the apply. Its accepted answer carries `draft_hash`, and `config.apply` carries `draft_hash` and nothing else; the field `draft_version` leaves both. `draft_hash` is the SHA-256, in lower-case hex, of the draft: the number of the latest version when the draft was saved, then the draft's values in the order of their field ids. The engine computes it; a screen treats it as a name and never computes it. An equal base and equal values give the equal hash; any difference gives another. The bytes that are hashed are fixed, with a test vector, by M0-32. `studio.apply` already names its draft so (19 §4, "Scanner and Strategy Studio"). The reason: an apply, or a password typed for it, must land on the edits the owner reviewed and on no others. The life of a draft is written, because M0-32 builds it. The ConfigAuthority holds one draft, in memory. A new `config.save_draft`, or the draft a `config.import` makes, replaces it. When another version is applied, the held draft is dropped, because its base is no longer the latest version: a stale review is refused. An apply that names a hash the ConfigAuthority does not hold is refused with `UNKNOWN_ID`. An accepted apply ends the draft, applied or rejected. An apply refused before it is accepted, for example with `REAUTH_REQUIRED`, leaves it held, so the owner can give the password and send the apply again. A draft that fails `config.validate` is no longer held either: the owner corrects the edits and saves again. A field id the manifest does not hold fails the check. A change line is written only for a value that differs from the latest version, and a draft none of whose values differs makes no version: `CONFIG_VALIDATION_FAILED`, each field named with the problem that it changes nothing. A rollback that changes nothing ends the same way. The no-change rule does not speak for the two manual routes (section C) | **The latest version plus one**, which the frozen example showed (draft 43 becoming version 43). One number then names different edits: a second save, the draft an import makes, and a save after a restart all carry the same number. An apply sent again after a restart, or a password typed for one review, could land on edits the owner did not review. **A counter of drafts**, with no tie to the version number. It tells a replaced draft from the one that replaced it, but it starts again when the engine starts, so a number from before a restart can name a later draft; and it does not say on which version the review rests. Also not written: several drafts held at once; every apply ends the draft, also one refused before it is accepted; a draft that changes nothing makes a version with no change line |
| D11 | `config.import` | "as one draft", where 19 §2 and 21 §5 said "drafts": a bundle is one configuration, checked as a whole (REQ-CFG-007) | One draft per section, which CR-114 removes |
| D12 | Tests | T-FSM-235 … T-FSM-239, the reworded T-FSM-103, scenarios 80 and 81, and the rows T-CFG-003, T-CFG-004 and T-CFG-009 in 26 §5 | A transition of its own for the three refused fields: it would have the same state, result and code as T-FSM-103 |
| D13 | The schema version of `ConfigVersionApplied` stays 1 | The journal writer is not built (M0-22), so no record of the earlier form exists. The rule that a changed payload gets the next version starts with the first build that writes a journal | Version 2 now, with version 1 kept readable for records that do not exist |
| D14 | What M0 builds | The table, the change line, the projection of a line that waits, and the empty waiting lists. The rules for a waiting value arrive in M1 with the first field that can wait | Build nothing of it in M0 and migrate in M1, which is the cost the owner chose to avoid |
| D15 | The text of this record, M0-60 and M0-61 land in one pull request | Each alone turns `main` red (section E): the text fails one built `api` test, and the regenerated types fail the `ui` type check. Each part is written by its owner and reviewed by its reviewer. The pull request holds the text first, so the owner can read it; the two corrections join it once the freeze is renewed; it is merged only when all three are in it and the checks are green. M0-59 is a pull request of its own | Three pull requests, two of them red |
| D16 | Wording that follows | 12 (the opening paragraph and the bullet "Saved ≠ in force"), 28 F6 and the status line of 00 | — |
| D17 | `mode.rth_restart_blackout` | It stays a setting, with every field of the Mode table that is neither one of the three refused nor a manual route. CR-114 lists five settings that stay and does not name this one. The two manual routes are the exception: this record does not write whether a draft or a rollback may carry them (section C) | Refuse it too, which the row does not say |
| D18 | The state the ModeController holds, and the three refused fields in a rollback or an import | The rule "a field with no waiting value has the value of the latest version in force" does not hold for the environment, Dry Run per environment and the manual route per environment (16 §1). Their value in force is the ModeController's state, and `QUERY config.section` returns that state: the engine forces two of them at every start (16 §4a), and the mode commands change them without making a version (10 §3a, 18 §Activation, 19 §4). For the two manual routes this record asserts no more than that: what a version does to a manual route, and with it the class table's "in force from the version's journal record on", is not written (section C). "Leaves them as they are" means: the new version of a rollback takes the three refused fields from the latest version and has no change line for them, and the draft an import makes does not carry them | Read these fields from the body of the latest version: after a start the screen would show a saved value the engine does not use. In a rollback, copy the three from the earlier version, which would change the environment or Dry Run without a mode command |
| D19 | "From the record on" | It means a committed record, one that `durable_seq` covers. Until then every decision uses the earlier version and its values, and its receipt names them (18 §Activation, 08 T-FSM-235 and T-FSM-237, M0-32) | From the moment the record is built: a decision could use a value that a failed commit never made durable |
| D20 | A `NEXT_FLAT` value and new exposure | One invariant in 18 §Activation: between the moment the condition of a `NEXT_FLAT` field is found to hold and the commit of the record that puts the value in force, no new exposure in the field's scope is approved. No component is named. The mechanism is M1 work; M0 has no such field | Leave it unsaid: an entry approved in that gap would be decided under one value and held under the other |
| D21 | The start sequence | 04 §6, step 1: after the replay of `emergency.log` and before step 2, the engine journals `ConfigFieldsActivated` for every waiting value of the class `RESTART`. If that record cannot be committed, the engine is HALTED and the values in force stay; 08 T-FSM-093 gains this trigger beside "Integrity fails". Rule 3 of the emergency log in 10 §2 holds: its records come first | Journal it after the state is loaded, when components have already read the earlier values |

### E. Built work that must change

Three tasks were built on the text before this record (M0-18, M0-29, M0-44); one more has a
comment to correct (M0-17), and one has to run again (M0-31). The table below is written from
the code: the three files of `crates/core/src/` it names, `crates/api/src/ops/config.rs`
(M0-29), `ui/src/contract/types.ts` (the output of M0-31) and `ui/src/data/bridge.ts` (M0-44).
The rows for `crates/api/src/contract.rs` and `crates/api/src/contract_version.rs` come from
the architect's read of `main` after the independent review named the two files.

**The text of this record, M0-60 and M0-61 land in one pull request.** The architect ran every
Rust test against the changed text on top of `main`. Exactly one fails:
`ops::config::tests::an_apply_and_its_outcomes_have_the_shapes_of_19` in
`crates/api/src/ops/config.rs`. It reads the examples of 19 §4 "Config apply" and expects the
four of the earlier text, with the earlier body of the apply. Every other test that reads 05,
10, 18 or 19 passes. The types M0-60 regenerates in turn fail the type check of `ui`, because a
`zod` schema written for the bridge is bound to its generated type in both directions. So the
three land together, each part written by its owner and reviewed by its reviewer, and `main` is
never red. M0-59 is a pull request of its own.

| Built by | File | What must change | Correction task |
|---|---|---|---|
| M0-18 | `crates/core/src/event.rs` | `ConfigChange` gains two fields after `reason`, in this order: what the new value waits for (nothing, `NEXT_FLAT` or `RESTART`), and whether the old value was itself still waiting. The comment on `ConfigVersionApplied`, "A configuration version took effect", becomes false: the version was applied. The test of the event's bytes pins the old field list and gets the new one. The comment above the registry ends "A changed payload gets the next version"; it is reworded to say from when that rule holds: from the first build that writes a journal (D13). The registry entry (`ConfigVersionApplied`, number 1, schema version 1), the cause list, the baseline key and `Stream::Config` do not change | M0-59 |
| M0-18 | `crates/core/src/config.rs` | Nothing. The manifest entry, the four classes and their comments agree with 18 as it now reads. Its tests read the entry format and the row `backups.keep` of 18, which this record does not touch | — |
| M0-17 | `crates/core/src/reason.rs` | One comment: "`target` is the config section or the definition id" takes the words of 05 §5. The registry entry is unchanged, and its test reads the code, the category, the text and the first code span of the schema, none of which changed | M0-59 |
| M0-29 | `crates/api/src/ops/config.rs`, the types | `ConfigSaveDraft { section, values }` loses `section`; it already has `values`. `ConfigDraftSaved`, the accepted answer with `draft_version` as a number, holds `draft_hash`, a text, in place of it. `ConfigApply { section, draft_version }` holds `draft_hash` and nothing else (D10). `ConfigSection { section, version, values }`, the answer of `config.section`, loses `section` and gains `waiting`: a query's answer does not repeat its request, and `version` is now the latest version of the configuration. `ConfigSnapshot { versions }`, a map of section to version, becomes `{ version, waiting }`. `ConfigOutcome::Applied { section, version, effective_ts_ns }` becomes `{ version, applied_ts_ns, waiting }`. One new type, the waiting item: `field`, `in_force` and `value` as `SettingValue`, `version`, and `waits_for`, which is `NEXT_FLAT` or `RESTART`. Two comments become false and are reworded: "The effective values of a section and the version they belong to" and "The snapshot of the topic: the effective version of each section". Unchanged: `ConfigSectionRequest { section }`, `SettingValue`, `ConfigOutcome::Rejected { reason_code, evidence }`. The three request types refuse an unknown field, so after the change a body that still carries `section`, or an apply that still carries `draft_version`, is refused | M0-60 |
| M0-29 | `crates/api/src/ops/config.rs`, the tests | `an_apply_and_its_outcomes_have_the_shapes_of_19` is rewritten first (see above): its reader takes every code span of 19 §4 "Config apply" that starts with `{`, puts a number where an ellipsis stands, and expects exactly four objects. The section now holds more, each written so that this reader still reads it, and one of them is the `IN_FORCE` delta, which M0 does not serve. Five more tests pin the earlier shapes and follow: the section answer with `"section": "Updates & Backups"`, the draft body with `section` and its answer with `"draft_version": 43`, the snapshot `{ "versions": { … } }`, the TypeScript declarations of the eight types, and the bodies read through the command envelope. The test of the value of each manifest type stays. The operation list and its test against 19 §2 stay: no name, kind, owner or test id changed | M0-60 |
| M0-31 | `crates/api/src/contract.rs` | The generator's logic does not change. Its list of types gains one: the file holds that list by hand, `declarations()` with 18 types and a `use` of each config type, and a test that every public contract type is generated once. The waiting item makes it 19 | M0-60 |
| M0-31 | `ui/src/contract/types.ts`, and the contract version in `crates/api/src/contract_version.rs` and in `ui/src/contract/` | Generated files, written by the generator only: M0-60 runs it again. In `types.ts` the declarations of `ConfigSection`, `ConfigSaveDraft`, `ConfigDraftSaved`, `ConfigApply`, `ConfigSnapshot` and `ConfigOutcome` change and the waiting item is added; the envelope types, the two `system.version` types, `SettingValue`, `ConfigSectionRequest` and the topic types stay. The contract version changes with them, on both sides | M0-60 |
| M0-44 | `ui/src/data/bridge.ts` | The module holds no schema of a config type. Its own schemas are the refusal, the accepted answer and the event envelope, none of which changed. It names the config types in three tables, `Queries`, `Commands` and `Topics`, and M0-60 keeps those names, so the tables and the table of call names stay. Its `contractSchema` binds a caller's `zod` schema to the generated type in both directions and asks for `z.strictObject`. So every schema and fixture written for the earlier shapes stops compiling when the types are regenerated, and an answer that still carries `section`, or a saved draft that still carries `draft_version`, is a malformed answer. Those schemas follow the new types | M0-61 |

Untouched by this record: the envelope types of M0-28. `CommandEnvelope`, `Accepted`, `Refusal`
and `EventEnvelope` are generated into `types.ts`, and no shape of theirs changed. By their
task rows, M0-43 (the rules for the generated folder) and M0-45 (the contract check at start)
depend on no config type. The unit tests of the bridge module are not among the files this
section was written from. M0-61 therefore starts with the type check on the regenerated types,
which names every schema to correct.

The correction tasks, as the M0 list now holds them (§7 L):

| ID | Owner | Files | Needs | Comes before |
|---|---|---|---|---|
| M0-59 | Opus | `crates/core/src/event.rs`, `crates/core/src/reason.rs` | M0-17, M0-18 | M0-22 |
| M0-60 | Opus | `crates/api/src/ops/config.rs`, `crates/api/src/contract.rs`; generator output: `crates/api/src/contract_version.rs`, `ui/src/contract/` | M0-29, M0-31 | M0-30, M0-32 |
| M0-61 | Sonnet | `ui/src/data/bridge.ts` and its unit tests | M0-44, M0-60 | M0-46 |

M0-60 and M0-61 are one pull request with the text of this record. It holds the text first, so
the owner can read it. No task starts before the freeze is renewed.

### F. What the renewed freeze will cover

- This record, its section D included.
- The changed text of 01, 04, 05, 08, 10, 12, 18, 19, 21, 26 and 28, and the status line of 00.
- One reworded requirement, **REQ-CFG-009**, which the question to the owner names.
- The corrected M0 task list, with its three new tasks.
- The dated notes on ADR-0016 and ADR-0036, the index row and decision D-52 in
  `docs/adr/README.md`, and the status line of the register.
- `CLAUDE.md` §2, which the architect changes at the freeze. This record does not touch it.

Not covered: section B, every open row of the register, and the question on the manual routes
at the end of section C, which this record does not decide.

## Consequences
- The contract of M0 changes before any screen uses it. Three small correction tasks replace a
  rework of one built interface and one built table in M1.
- `config_effective` has its final columns in the first migration, so the first field that can
  wait needs no migration for it.
- No field of M0 can wait: `backups.keep` is `HOT`. In M0 the waiting lists are empty, and the
  code for a waiting line is reached only by tests that build a record by hand. The rules
  themselves, the event `ConfigFieldsActivated`, the delta `IN_FORCE` and the refusal of the
  mode fields are M1 work, proven by scenarios 80 and 81.
- The text of this record cannot land alone: with M0-60 and M0-61 it is one pull request
  (section E).
- The version number alone no longer says which values the engine uses. Anything that needs the
  values a trade was decided under reads the trade's ConfigReceipt, which now says so itself.
- The TypeScript mock is frozen (ADR-0028) and keeps saving per section until the Config screen
  moves to the contract.

## Alternatives rejected
- **Settle both rows after M0.** The frozen commands and table would be built first and
  reworked in M1. The owner chose the other way (register §7 point 4).
- **A version per section, with one command that applies several.** A refusal in the second
  section would leave the first applied, which REQ-UI-040 forbids.
- **Journal a version only when all its values are in force.** A value of the class `RESTART`
  could then never arrive, and a restart would lose every waiting change. This is the fault
  CR-115 names.
- **One version per class, or a version when each value takes effect.** One save would make
  several versions, and a trade's version would no longer name one saved state.
- **Refuse every mode field** (RV-15 as first accepted). The settings that no command writes,
  such as `mode.operating_mode` and `mode.fee_final_timeout_min`, would have no way to be
  changed.
- **Write "no exposure" now.** It needs the definition of flat, which is the owner's to give
  (CR-102).
- **Name a draft by a number** (the latest version plus one, or a counter of drafts). One
  number can name different edits, so an apply or a password could land on edits the owner did
  not review (section D, D10).

## Found while writing this record
- **The preflight token and waiting values.** REQ-API-006 binds a preflight token to "the
  config version". When a waiting value takes effect, the values in force change and the
  version number does not. Whether such a moment must void an open token is not said. The
  question goes to the M1 planning, which builds the token.
- **`draft_version`.** The frozen apply named a `draft_version` and no text said where the
  number comes from or how it relates to the version an apply makes. M0-32 builds the draft, so
  the name of a draft is now written in 19 §4, as a hash of its content and not as a number
  (section D, D10). `studio.validate` keeps a `draft_version` of its own in 19 §4, "Scanner and Strategy Studio"; that
  section is Studio's and is not touched.
- **The ModeController's state has no table to be read from.** REQ-API-003 has queries read
  projections only, and 10 defines no projection of `ModeChanged`. So the state the
  ModeController holds, which `QUERY config.section` returns as the value in force of the mode
  fields (D18), has no table to be read from. `QUERY mode.get` has the same gap. It is for
  the M1 list, which builds the first mode field.
- **`QUERY mode.get` and the manual route.** 19 §2 says the query returns "environment, Dry
  Run and kill switch". The manual route per environment is also state the ModeController
  holds (16 §1), and the row does not name it. The row is left as it is; `QUERY config.section`
  returns the route in force (D18).
- **Other actions that change the configuration.** Connect and the Wealth page set fields that
  REQ-UI-040 keeps off the Config form. The text does not say that each such action makes one
  version through the same machine. Nothing here depends on it.
- **The audit and the moment a value takes effect.** `config_audit` is built from
  `ConfigVersionApplied` only. The moment a waiting value took effect is in the journal and on
  the topic, and not in that table. CR-121 would show it; the table can gain it then.
- **An unknown field in a request.** The built types refuse it: the request types of M0-29
  refuse a field they do not name, and their tests check it, so a body that still carries an
  old `section` is refused. On the other side, the bridge of M0-44 asks for strict schemas, so
  an answer with a field the contract does not name is a malformed answer. 19 still does not
  say either. This record does not add the sentence: no accepted row asks for it.

## Verification
- `node scripts/check-spec.mjs` passes on the changed text (2026-12-24).
- The architect ran every Rust test against the changed text on top of `main`, before the
  independent review. One fails, the test of the examples of 19 §4 that section E names; M0-60
  rewrites it first, in the same pull request. The tests that read 05, 10 and 18 and the test
  that reads 19 §2 passed. The run was repeated on the final
  text on 2026-12-24: 150 tests passed and the same one failed.
- No UI gate was run on the changed text: no file outside `docs/` is changed by this record.
- Claude Opus 5.6 read this record and its edits on 2026-12-24, read-only, three times: a
  first read (one blocker, five major and seven minor points), a confirming read (two major
  and six minor points) and a final read (four minor points), all worked in. The owner renewed
  the freeze after them (D-56).
- The first read. The blocker: the text gave the manual routes a reason that is untrue of the
  live route ("no command of its own"), and its rule for the value in force did not hold for
  the state the ModeController holds. The major ones: M0-60 and section E left out two built
  files of the generator; "from the record on" did not say a committed record; a `NEXT_FLAT`
  value could take effect while new exposure was approved; the start sequence did not say when
  a `RESTART` value takes effect; and the life of a draft, which M0-32 builds, was not written.
- The confirming read closed eleven of those thirteen points and found eight in the rework:
  - N1 (major): the text still listed the two manual routes among the settings a draft may
    carry. This record now writes nothing about a manual route in a draft or a rollback
    (A.6, section C).
  - N2 (major): "the latest version plus one" let one number name different edits. A draft is
    now named by `draft_hash`, a hash of its content (D10).
  - N3, with N1: rules written for every setting spoke for the manual routes too: the
    no-change rule, the class table and the rollback. Each now exempts them (19 §4,
    18 §Activation, 08 T-FSM-106, D17, D18).
  - N4: a draft that changes nothing had no trigger in 08, and a rollback that changes nothing
    had no rule. T-FSM-103, T-FSM-106, 19 §4 and T-CFG-003 now hold both.
  - N5: the HALTED start of 04 §6 step 1 had no transition. T-FSM-093 gains the trigger.
  - N6: the ModeController's state has no projection to be read from. It is recorded under
    "Found while writing this record", for the M1 list.
  - N7: scenario 81 asserted on the body of a version. It now asserts on the state: the
    environment and Dry Run in force are unchanged after the rollback.
  - N8: section C named CR-168 without its file. It now names
    `docs/proposals/2026-12-24-first-use-register.md`, which joins the same pull request.
- The final read closed all eight and found four minor points, each worked in with the words the
  reader proposed: scenario 81 could meet the no-change rule and now rolls back to a version
  that differs in another setting too; D10 quoted CR-114 for words that stand in the frozen
  19 §4; the record did not say that D-54 later accepted the open rows; and two references to
  the Studio text named a section that does not exist. These four were not read again.
