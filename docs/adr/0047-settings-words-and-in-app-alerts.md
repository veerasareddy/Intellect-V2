# ADR-0047 — Settings, words and in-app alerts

**Status:** Accepted — owner decision D-54 (CR-118, CR-119, CR-126, CR-127, CR-158, CR-181, CR-189 and the
first half of CR-197). **The owner renewed the freeze with this record on 2026-12-24** (decision D-66).
**Also writes** a rule that no row asked for and M1 cannot do without: what happens to the stored
settings when a new build changes the manifest (point 9).
**Changes the wording of three requirements:** REQ-UI-026, REQ-UI-036 and REQ-UI-047. **Adds one:**
REQ-UI-061.
**Amends:** ADR-0037 (one sentence of its consequences, point 6), ADR-0038 (the check of a draft gets
its answer), and the texts of six reason codes of ADR-0040 and ADR-0042.
**Keeps unchanged:** every setting with its type, default, bounds and class, every evidence schema, every
severity, the three alert lanes, and which commands need the password (21 §5).

## Context

People without technical knowledge will use the settings page. It must be easy and accurate, and what is
applied must hold as the page said. Today the specification has no home for the words of a setting. The
engine does not say which change raises a risk, so the screen would have to guess. Its refusals name
fields and invariants. And no text says who hears a CRITICAL alert before Telegram and email exist, or
what a new build does with settings that an older one stored.

## Decision

1. **The words of a setting stand in one data file (CR-118).** `content/config/words.json` holds for each
   field its label, help, level, widget, the words of a choice, and for a number the unit with the factor
   between the stored and the shown value. The tables of 18 keep the rest.
   The generator reads both and stops when something is missing. 18 holds the rule for the texts, with
   three examples. The full pass over all texts is a task of M1.
2. **The engine says what a change would do before it is made (CR-119).** `config.validate` answers for each
   changed field: old and new value, the problem if there is one, when it takes effect, and whether it needs
   the password and why. Apply, Rollback and Import use the same answer, which then also names the fields
   left out and the strategy versions that come back. A rollback names the version the owner compared with,
   so a stale confirmation is refused. An earlier version with a value outside today's bounds is not closed:
   the owner corrects that value and restores the rest (19 §4).
3. **The market context (CR-126)** is on the Options page and on the Decisions tab of Trade Story. The
   Dashboard keeps option-data readiness and one link. **Working orders (CR-127)** are a panel of their own
   above the positions, because an entry that has not filled has no position to stand under.
4. **A refusal says what to do next (CR-158).** 05 §5 has the writing rule, with no new field. The five
   texts of M0 get new words, which stand beside the built ones until the first M1 task that touches the
   registry changes the table and the code together. The six texts of ADR-0040 and ADR-0042 are rewritten
   in place, because no code holds them yet. One code is new: `BUNDLE_NOT_READABLE`, for a damaged file.
5. **Every time is shown in ET (CR-189).** `owner.timezone` sets the alert schedules and the backup time and
   nothing that is shown. One exception: a field that sets a time in another zone shows that zone by name.
6. **The alerts in the app are built in M1 (CR-181).** The inbox has a table of its own, `alert_inbox`. The
   sentence of ADR-0037 that `alert_outbox` is created in M6 stays true for Telegram and email only. The
   rules are in 17 §1a:
   - An alert names a state, which can end, or an event, which cannot.
   - A CRITICAL alert waits until the owner acknowledges it, also when its cause is gone, and waits again
     when its state gets worse. Acknowledging changes nothing but the alert. `alerts.critical.ack_required`
     steers only the repeats on Telegram and email.
   - A locked app shows how many alerts wait and nothing of what they say.
   - Nobody is told outside the app before M6. So the owner is at the screen while a certification order of
     M5 lives (27 §3).
7. **A value that keeps crossing its limit does not fill the list.** There is one open alert per cause and
   scope. After it has closed, the same cause and scope make at most one new entry every 5 minutes, and none
   while the last one still waits for the owner: the return then opens the last entry again and counts on. A
   CRITICAL alert that opens again waits for the owner again.
8. **The in-app retention is a window of the query (CR-197).** Nothing is deleted. The other half of the row,
   the two tables of `market.db`, is not written here.
9. **An update never changes a setting of the owner by itself.** A stored value stays, also when the shipped
   default has changed; the page shows that default beside it. When the stored version does not fit the
   build, the start journals one version with the cause `UPDATE` and one line for each difference: a new, a
   renamed or a dropped field, or a value outside new bounds. For the last one the record that narrows the
   bounds names what it becomes, or the update is undone (18, 25 §5).
10. **The password that was set again with the recovery code raises CRITICAL** `owner.password_recovered`, on
    every channel, in M1 in the app. ADR-0045 asks for the key.

## Why this way

- **A file and not columns for the words.** 18 has more than 180 fields, and two sentences of help in a
  table cell cannot be read or reviewed. Other records change the same rows. A file adds no second source:
  no key stands in both, and the build stops when they do not match.
- **JSON,** because the workspace already reads it. No dependency is added.
- **A table of its own for the inbox.** `alert_outbox` has one row per channel and recipient with a delivery
  state. The inbox needs one row per alert with a count, an end and an acknowledgement. One table for both
  would leave half its columns empty and would have to be migrated in M6.
- **The canonical keys from the first day,** so that no stored alert is renamed in M6.

## Readings, each named so that the owner can refuse it

1. **The facts of the instruments follow the build.** The multiplier, strike step, tick grid and calendar are
   stored with the settings, but no page edits them. If a stored one stayed, a wrong one could never be
   corrected. So an update takes the shipped value with a change line, and no draft, bundle or Restore
   changes one.
2. **A field that comes back takes its last stored value,** not the default. An earlier build that is
   installed again would otherwise start with the shipped limits in place of the owner's.
3. **What counts as raising a risk limit** is written in 19 §4. It includes four settings outside Risk Rails
   that make trades larger or allow more of them: the hard stop of a shield and the choice of a strategy's
   shield, both while sizing on the full premium is off, and a strategy's risk per trade and number of open
   trades. What cannot be compared counts as
   raised, so the page asks for the password once too often rather than once too seldom.
4. **A CRITICAL alert opens a closed or minimized window once each time it starts to wait.** M1 has no other way to reach the owner. It
   uses the step a second start already takes and changes nothing when the window is open.
5. **There is no "read" state.** 17 §4 named one, but no operation sets it, and the only question that matters
   is whether the owner has acknowledged a CRITICAL alert.
6. **The 5 minutes are a fixed value and no setting.** `alerts.dedup.normal_window_seconds` (18) paces the
   messages to the outside and does not reach the inbox. The time counts from the moment the last entry
   first opened, so the list grows by at most 12 entries an hour for one cause and scope.
7. **A trading window keeps its zone on the screen.** CR-189 names only the owner's schedules. A window in
   `America/Chicago` shown as ET would hide the zone that 05 §3a makes the owner choose.
8. **`scope` of a field follows from its id,** so it needs no column and no word.

9. **Settled when the four records were joined.** A value that the receipt of an open trade lacks, because an
   earlier build wrote it, comes from the `UPDATE` version (18). While a session is played, the inbox and its
   count are those of the run (17 §1a).

## Consequences

- **M1 changes code that M0 built.** The labels and helps in `core::config` move to the words file. The five
  registry texts change with the tests that hold them in `core`, `api` and `runtime`, and `scope.rs` and
  `enums.rs` give a plain noun in place of a type name. The texts of a config `problem` follow the rule of
  05 §5. The ConfigAuthority, which today refuses a stored body that does not fit the manifest, makes the
  `UPDATE` version instead. `ConfigCause` gets `ROLLBACK`, `IMPORT` and `UPDATE`.
- One migration adds `alert_inbox`; `AlertClosed` and `AlertAcknowledged` join the event types.
- The mock's catalogue of settings (`ui/src/mock`) is the starting material for the words and is then deleted.
- New tests: T-CFG-001, T-CFG-008, T-CFG-010, T-UI-026, T-UI-036, T-UI-047, T-UI-061 and the scenarios 111 to
  113. AT-06 and AT-29 run from M1. T-CFG-003 also covers the check.
- No crate, dependency, service or setting is added.

## What stays open

- Whether a settings draft may carry the live manual route, and what the check says about it (ADR-0038,
  section C).
- Telegram, email, pairing, recipients, escalation, quiet hours, digests, rate limits, template versions and
  the delivery audit: M6.
- The words of the alerts of M2, M4 and M6, and which of them name a state: with the task that raises them.
- A person who does not see the screen is not reached before M6. That is a known limit and no fault.
