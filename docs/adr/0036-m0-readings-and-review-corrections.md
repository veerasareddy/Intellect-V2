# ADR-0036 — M0 readings and corrections after the independent reviews

> **Amended by ADR-0038 on 2026-12-24** (owner decision D-52): a settings draft is one set of edits across any sections and an apply makes one version or none; reading 4 stands. The correction RV-15 is written there, for the three fields only the mode commands write (`mode.environment`, `mode.dry_run.paper`, `mode.dry_run.live`), and no longer waits for the M1 planning. Where the two differ, the later record wins.
> **Amended by ADR-0046 on 2026-12-24**: point 17, and three inputs of its section "Left for the M1 planning": RV-20, the number type of indicators and the backtest path of T-TEST-014. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.

**Status:** Accepted — owner decisions D-45 ("Approve M0 list": the sixteen readings of the M0
task list) and D-46 ("Approve register": `docs/proposals/2026-12-23-m0-review-findings.md`),
both on 2026-12-23. Section F holds the points that go beyond those two approvals; the owner
confirmed them by renewing the freeze. **The owner renewed the freeze on 2026-12-23 by typing
`DESIGN_FROZEN`, after the reviews of this record (decision D-47).**
**Amends:** ADR-0014 and ADR-0034 (what `research` and `runtime` hold; the dependency set; M1b
may run beside M0, which changes the delivery order of ADR-0034), ADR-0027 (where the backtest
runner lives), ADR-0031 (checkpoint of the journal file).
**Keeps unchanged:** every requirement of 01. None is added, changed or retired.

## Context
Planning the first milestone showed sixteen points that the frozen text left open or that could
not be met as written. The owner approved one reading for each (D-45). The owner then asked for an
independent review of the frozen specification and the M0 plan by another model (Claude Opus 5.6)
before any code. It judged the architecture sound and reported eight points to settle before the
first Rust code, more to settle before M1, and notes. The register holds them as 21 rows. Each was
checked against the text: nineteen were confirmed there, and two (RV-08, RV-16) rest on tool or
operating-system behaviour. The owner approved the register of fixes (D-46). The owner also asked
where the old always-on rule files went, which showed three rules that had dropped out of the
always-on file.

A second independent review (two Opus 5.6 readers, on the uncommitted change set) then checked
this record, its edits and the updated M0 task list, and read the tool behaviour the tasks rely
on in current documentation. It found four blockers: a refusal rule that the first draft of this
record had added against REQ-A-017, and three tasks that could not pass as written. It also found
edits that were half applied or contradicted another file. All are corrected in the text this
record now describes. RV-08 is now confirmed by Tauri's documentation and source; the first spike
still proves it by running.

## Decision

### A. Readings for M0 (D-45)

1. **Dependencies.** M0 adds `serde_json`, `uuid` (version 7 only), `sha2`, `tracing-subscriber`
   and the UI package `@tauri-apps/api`, beside the crates 02 and 10 §2 already name (`postcard`,
   `crc32c`). The tools `tauri-cli` and `cargo-deny` are run, not linked. Nothing else: no async
   runtime in an engine crate, no Tauri plugin, no WebDriver package, no TOML parser, no
   random-number crate.
2. **Smoke test.** The installer smoke test (25 §4) is a self-check mode of the shipped app, with
   no WebDriver and no listening socket. A spike proves first that the shell can read the banner
   from its own window; if it cannot, work stops and the owner chooses.
3. **What the self-check does not click.** It saves the setting through the command handler, not
   the Save button. The button is covered by UI tests and once by hand at sign-off.
4. **A settings draft** is held in memory by the ConfigAuthority and is lost on a restart. Only
   an applied version is journaled.
5. **The commit measurement** runs on a declared synthetic day until recorded sessions exist, with
   stand-in projection rows so that a commit carries a realistic write. It is repeated in M2.
6. **Backup size** in that measurement is the consistent copy of `intellect.db`. Compression and
   encryption are chosen by an ADR when the backup feature is built.
7. **Single instance** is an exclusive operating-system lock on a file in the data directory,
   with the standard library. A second start leaves a request file and exits; the running app
   raises its window. No plugin and no socket.
8. **Measurements are stored** under `testdata/perf/`.
9. **A number with more than six decimals** in a UI command or a configuration value is refused
   with `INVALID_SHAPE`, never rounded.
10. **Nanosecond time on the wire** stays a JSON integer (19 §1). A browser cannot read it
    exactly, so the UI shows times from the ISO string, never sends a `ts_ns` back and never uses
    one as a key.
11. **Owners.** Opus implements `xtask` and the CI workflows; Fable reviews. Fable writes the
    pull-request template. Only the generator writes `ui/src/contract/`.
12. **The first spike runs on the developer's Mac, outside the repository.** macOS is the one
    system with no other test tool. Windows and Linux are proven by the first CI run of the
    self-check from the built binary.

### B. Corrections before the first Rust code (D-46)

13. **Idempotency of owner commands (RV-01).** An owner command carries a random key made by the
    UI once per user action and reused only to send that same action again. A deliberate repeat
    is a new action with a new key, so it takes effect. A key that was already processed always
    returns the first answer, as REQ-A-017 says. Content keys stay for what the engine produces.
14. **`research` holds no wiring (RV-02).** The backtest runner is part of `runtime` and builds
    the engine from the same components as the app, with the replay feed, the SimBroker, a
    virtual clock and a seeded id source. `research` keeps statistics, reports and the study
    workflow and may depend on `core`, `market` and `storage`. In the contract, `runtime` owns
    `research.start_run` and `studio.preview`.
15. **Identifiers are injected (RV-04).** Every identifier the engine creates comes from an id
    source injected beside the clock: random in production, seeded in replay, backtest and tests.
    A drawn id is journaled and never drawn again. The same input with the same seed gives the
    same journal bytes. Randomness for security comes from the operating system and is never
    seeded.
16. **Reason codes (RV-05).** 19 §3 uses the names of 05 (`ORDER_UNKNOWN`,
    `EXPOSURE_RECONCILING`). A code enters the registry only with its full entry written in 05 §5
    first. Entries are added milestone by milestone; M0 adds five: `INVALID_SHAPE`, `UNKNOWN_ID`,
    `OUT_OF_SCOPE`, `CONFIG_VALIDATION_FAILED`, `HALTED_RESUME_REQUIRED`.
17. **The float rule (RV-06).** Float arithmetic is denied in every crate and allowed only in
    tests and in the analysis modules the specification names: Greeks and IV (05 §2) and research
    statistics. The number type of indicators is decided before M1 with the definitions reviewer.
18. **Checkpoint of the journal file (RV-07).** SQLite's automatic checkpoint is off on the write
    connection, so no commit carries a checkpoint. The journal writer runs it itself, in a mode
    that never waits for a reader, after a commit and only when no record waits and more
    frames than a threshold are not yet checkpointed. A checkpoint that fails or cannot finish is not a
    journal failure. The threshold comes from the M0 measurement, which also shows whether the
    file needs a hard bound; the result is recorded with the storage decision of ADR-0031 §7.
19. **The bridge allowlist must be enforced, not only listed (RV-08).** A call that the allowlist
    does not name is refused by the shell before any handler, and a test proves it with a
    declared but ungranted probe command. A topic is carried so that the window needs no general
    event permission. The first spike proves both by running.
20. **The M0 task list (RV-03)** is corrected: each workspace member is added by the task that
    creates it, and a task installs the toolchain and the two tools. The lint configuration names
    the system clock and the UUID constructors as disallowed outside the injected clock and id
    source, so point 15 and REQ-A-012 are enforced by the build.

### C. Corrections taken now

21. **M1b may start beside M0 (RV-14).** The broker and data capability spike is outside the
    product code and its results shape the order rules of M1. Its gate is the freeze and its own
    approved task list, no longer "M0 done". It is the one exception to "one milestone at a time".
22. **Rollback and an archived scanner (RV-18).** One rule in 12, 19 and 26: a strategy version
    that a rollback or import would restore and that names an archived scanner is not restored.
    It is refused with `DEFINITION_ARCHIVED` and listed, and everything else is restored. 19 §4
    said such a version was applied without the scanner, and is corrected.
23. **IB Gateway ports (RV-21).** The defaults of `venue.ibkr.port_paper` and
    `venue.ibkr.port_live` are 4002 and 4001. The earlier values were TWS ports.

### D. Rules for agents

24. **Three always-on rules return to `CLAUDE.md` §5 (ST-1):** live starts in Dry Run and Go
    Live does not survive a restart (ADR-0015); adapters declare their capabilities and the
    engine never emulates a missing one (REQ-A-031); a ContractId is the only identity of an
    option, and an account is venue, environment and number (05).
25. **Engine work loads the laws (ST-2).** From M0, a session that works on engine code also
    loads the authority laws (06) and the identities (05), through pointer files that include
    those spec files. No rule text is copied.
26. **Independent review (ST-3).** Every milestone task list and every exit report is reviewed by
    a model that did not write it before the owner signs.

### E. Exceptions that hold for M0 only

27. **No owner login in M0.** 19 §1 says every handler checks the owner session; the login is M1
    work. M0 serves four operations and one topic, none of which can trade or read an account,
    and CI fails if it serves anything else. The session check is the first task of M1.
28. **The one setting, `backups.keep`,** is stored and served in M0 but nothing acts on it until
    the backup feature exists. The coverage test of REQ-CFG-002 starts in M1 and carries this
    field as its one named exception until then.
29. **Option classes.** In M0 an OptionClass is a checked text and a ContractId parses by shape.
    Refusals that need the option-series registry arrive with its data files in M1.
30. **The mock's network guard** may get one exception for the app's own bridge address, only if
    the first spike shows the bridge cannot work without it.
31. **A journal commit failure in M0.** The safety states and the Resume command are M1 work. In
    M0 a commit failure makes the engine refuse every later command with
    `HALTED_RESUME_REQUIRED` until the app is restarted and its boot checks pass.

### F. Points beyond the two approvals

These were needed to make the approved rows buildable, or were found while applying them. None
changes a requirement. The owner confirmed them by renewing the freeze (D-47).

| Point | What it says | Where |
|---|---|---|
| A third reason code had two names | 19 §3 said `NOT_READY` where 05 and 16 §7 say `PLATFORM_NOT_READY`; 19 now uses the name of 05 | 19 §3 |
| The form of the owner-command key | 32 random bytes, written as 64 hexadecimal characters, so the journal's 32-byte key field keeps one form | 05 §1, 19 §1 |
| Where a processed key is remembered | In the journal record of a command that changed state, also after a restart. For a command that journaled nothing, until the engine stops; its resend after a restart is a new command, which cannot apply an effect twice | 05 §1 |
| Security randomness | Salts, nonces and tokens come from the operating system, never from the seeded id source | 05 §1, 02 |
| The six-decimal rule covers the owner's input only | A venue's value is a broker fact and is always stored; its conversion is defined with the first adapter in M2 | 05 §2 |
| A trade's display id | The six characters come from the id's random part | 05 §1 |
| An apply that names a draft the engine does not hold | Refused with `UNKNOWN_ID` | 19 §4 |
| Evidence of `CONFIG_VALIDATION_FAILED` | One target (a section or a definition) and a list of problems, as the approved Config and Studio screens show them | 05 §5 |
| The first configuration version | At the first start on an empty data directory the engine journals version 1 with the manifest defaults and the cause `DEFAULTS`. The engine makes the record itself, so its key is a content hash of the cause and the body hash. Every version a trade names then has a stored body, also after an update changes a default (REQ-CFG-005) | 19 §4, 10 §3a |
| The form of the contract version | The SHA-256 of the generated type files, written by the generator as a constant for both sides, so no one has to remember to raise a number | 19 §1 |
| Journal failure in M0 | Point 31 | 27 §2 |
| The seed of a backtest run | Written with the run's results | 33 §1, §6 |
| Lock and request files | `instance.lock` and `raise.request` in the data directory; the headless binary takes the same lock | 04 §10, 21 §3 |
| The self-check after M0 | It never runs on the owner's data directory; the M1 task list states how it runs once a login exists | 25 §4 |
| The owner's `Work bench/` folder | A local playground the owner made on 2026-12-23. Git ignores it; no project code, test or CI job may use anything in it. It is the one exception to the rule that rough work stays outside the project folder | `CLAUDE.md` §5 |

## Left for the M1 planning
Rows RV-09 … RV-13, RV-15 … RV-17, RV-19 and RV-20 of the register (order and protection table
rows, Resume after a journal failure, the kill switch across a restart, what a live approval
binds, the mode flags and `config.apply`, timer throttling by the operating system, the
heartbeat watcher, the scope of DEGRADED for one bad quote, the scope of the risk budget) wait
there. Nine are confirmed in the text; RV-16 is not verified yet. They get their own decision
record before the M1 task list. The same record settles the number type of indicators
(point 17).

The second review added five inputs for that planning: the milestone that builds backups, which
the first migration after M0 needs (REQ-REL-012); the backtest path that the M1 exit test
T-TEST-014 needs while 27 places the runner in M3; what an app update does to the stored
configuration when it changes a default; how the self-check runs once a login exists; and
whether the reserved reason-code name `DUPLICATE_COMMAND` still has a use under REQ-A-017.
One point waits for the M3 task list: which module publishes the progress of a run on
`topic.research`, now that the runner is in `runtime` and the reports are in `research`.

## Consequences
- The frozen text changes in 02, 03, 04, 05, 10, 18, 19, 21, 25, 27 and 33, in the index `00`,
  in `CLAUDE.md` and in `README.md`. ADR-0014, 0027, 0031 and 0034 carry a dated note. The owner
  renewed the freeze on 2026-12-23 (D-47).
- The M0 task list is updated to match (58 tasks). The findings of the second review and where
  each was settled are in the register, under "Second review".
- The architecture test of M0 encodes the corrected crate table.
- The first spike gains three checks: allowlist enforcement, the topic stream, and the shell
  compiling with unsafe code forbidden.

## Alternatives rejected
- **Let `research` depend on `runtime`.** `runtime` depends on every crate, so this is a cycle.
- **A second, simpler wiring for backtests.** Two wirings can drift, and T-TEST-014 requires the
  same decisions through backtest, replay and Dry Run.
- **Keep content hashes for owner commands and add a time window.** A window is a guess; a key
  per action says exactly what the owner did.
- **Refuse a reused key that arrives with a different body.** REQ-A-017 has no such exception,
  and it would need the body of every command stored, passwords included.
- **A second, forced checkpoint threshold.** A forced checkpoint has to wait for readers, which
  would stall the only writer. Whether the file needs a hard bound is decided on the measurement.
- **Write the full entry of every reason code now.** Most have no refusal path yet; entries
  written without one would be guesses.
- **Separate always-on files for architecture, identities and engineering rules.** They would
  copy the specification, and two copies drift, which was a V1 fault (ADR-0034).
- **WebDriver for the smoke test.** The official driver does not drive macOS directly, and the
  route that does puts a WebDriver server inside the app, which is a listening socket.

## Found while writing this record
The CI workflow file has been invalid since its first push (a YAML error in its last step), so
no check has ever run on GitHub, on `main` or on any branch. The fix is one step rewritten, with
no change to what the jobs do. It belongs to task M0-01, whose check is "CI green on `main`".

## Verification
The first spike (task M0-37) and the check of the file lock (task M0-27) ran on 2026-12-24; their
notes are at the end of this section.

Read in documentation by the second review on 2026-12-23, not yet run: Cargo workspace lints and
clippy's test allowances (none exists for float arithmetic); the `uuid` constructor that takes
time and random bits from the caller; SQLite's checkpoint modes and `wal_autocheckpoint`; the
standard library's file lock (stable since Rust 1.89); Tauri's access control for an app's own
commands, its channel and its script evaluation with a result (from 2.11); `ts-rs` emitting
`bigint` for 64-bit integers unless configured; IB Gateway's ports. Run by that review: zod 4
refuses a nanosecond timestamp as an integer and accepts it as a number; a SQLite checkpoint
with a reader open moves almost nothing in passive mode and waits in the forcing modes. The
three Tauri points and, on macOS only, the file lock were run on 2026-12-24 (below).

### The first spike (task M0-37), run on 2026-12-24

Run on the developer's Mac (macOS 27.2, Apple Silicon), outside the repository, in a throwaway
window that loaded the built UI with its mock unchanged. Versions: rustc 1.100.1; tauri 2.13.1
with tauri-build 2.8.1, tauri-macros 2.8.1, wry 0.58.2 and tao 0.38.0. Claude Sonnet 5.6 built
and ran it. Claude Fable 5.2 then read the code, ran it again seven times, added controls and tried
to refute each result. All six hold on this system, so the work goes on.

| Check | Result | What was run and seen |
|---|---|---|
| (a) The shell reads the banner from its own page | Holds, with the first candidate | `WebviewWindow::eval_with_callback` evaluated the text of the banner element of the built UI and returned "SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT" in debug and release builds. No command was used for it. The process held no listening socket (`lsof`, sampled). The direct dependencies were `tauri`, `tauri-build`, `serde` and `serde_json` only |
| (b) A bridge call with the mock's network guard installed | Holds, by Tauri's second path | With `ui/src/mock/install.ts` unchanged, a call from the page reached the Rust handler and got its answer. The guard refuses Tauri's first path, a fetch to `ipc://localhost/…`. Tauri then logs a warning and uses its message path for the rest of that page load. No guard exception is needed, so by R15 the mock is not touched |
| (c) Web Crypto in the app's window | Holds | `crypto.getRandomValues` on 32 bytes gave different data in each of seven runs; `crypto.randomUUID` gave a version 4 identifier; `crypto.subtle.digest` gave the published SHA-256 of "abc". The page is a secure context |
| (d) A declared command that the capability does not grant | Holds | Three commands were declared in the build (`tauri_build::AppManifest::commands`) and registered; the capability granted two. The call to the third was refused by Tauri's access check ("Command probe not allowed by ACL" in a release build) and its handler did not run. Control: with the permission granted, the same call ran |
| (e) A topic through a channel, with no event permission | Holds | With only the two command permissions, messages sent on a channel inside `subscribe` reached the page and listening to events was refused. In a variant with a third command, `topic`, and its permission, messages sent from another thread after the command had returned also arrived, and listening and emitting were refused. Neither capability held an event permission |
| (f) `#![forbid(unsafe_code)]` with Tauri's macros | Holds | A shell crate with the attribute at its root and with `#[tauri::command]`, `generate_handler!` and `generate_context!` compiled from a clean state, in debug and release, without a warning. With an unsafe block added, the build failed |

What the later tasks take from it:

- **M0-38, M0-41.** A script evaluated before the page has loaded gets no callback, so the
  reader of the banner needs a timeout and a retry. The answer arrives as a JSON string. Checks
  (a) and (b) are run again under the product's own content security policy (21 §4); the spike
  used a policy of its own.
- **M0-38, M0-42.** The capability file governs the app's own commands only while the build
  declares them. In a second control, with no command declared and an empty capability, every
  registered command answered. The refusal test of M0-42 is what guards against that. The build
  tool does not delete the permission file of a command that was removed. A release build words
  the refusal of an unknown command and of an ungranted one alike, so a test matches "not
  allowed" and proves the declaration with a granted control. The capability cannot use
  `core:default`: in this version it includes the event permissions.
- **M0-39.** The channel of a topic must be kept for as long as the topic runs. In the spike
  the channel ended when the command dropped it on return.
- **M0-44.** A message of 8192 bytes or more travels by a second request. Read with a raw
  callback it arrived after later messages and after the end marker. The `Channel` class that
  ships inside the tauri crate delivered in send order. The npm package `@tauri-apps/api`,
  which M0-44 names, was not tested.
- **The mock's list of blocked requests.** Inside the app, every page load leaves one
  `ipc://localhost/…` entry in that list and one console warning for each bridge call started
  before the first refusal returns. A check that expects the list to be empty fails in the app.
- **What the attribute of (f) does not cover.** It does not reach code that a macro of another
  crate writes into the shell crate. In a build without Tauri's `custom-protocol` feature
  (development mode) on macOS, compiled but not run, Tauri's context macro adds a small unsafe
  block that comes from `embed_plist`, and the compiler says nothing. On the path a shipped build
  uses, none was found by reading the macro sources; the expanded code was not inspected. Check
  (f) holds as the row words it. `CLAUDE.md` §5 rule 10 and 02 do not say whether they cover code
  that a dependency's macro writes into our crate. The owner is asked to confirm that they cover
  only the code this project writes.

Not run: Windows and Linux, which the first CI run of the self-check proves (M0-41, R16); a
bundled or signed app; the page loaded from the development address (M0-38); the npm package
`@tauri-apps/api`; the second candidate of (a); the speed of the message path; whether
`eval_with_callback` exists from 2.11 (only 2.13.1 was run).

### The file lock (task M0-27), run on 2026-12-24

Run on the developer's Mac (macOS 27.2, Apple Silicon) with rustc 1.100.1, by Claude Opus 5.6: a
small program outside the repository, then the tests of `crates/storage/src/instance.rs`. The
standard library's lock does what R8 needs on this system, so no locking crate is added.

| Check | Result | What was run and seen |
|---|---|---|
| The lock exists without a feature | Holds | `File::try_lock` compiled on the pinned toolchain with no feature switched on |
| A second holder in the same process | Refused | The same file, opened a second time while the first handle held the lock, gave `TryLockError::WouldBlock` at once |
| A second holder in another process | Refused | While another process held the lock, the attempt gave `WouldBlock` |
| The lock after its holder ends | Free | It could be taken after the handle was closed, and after the other process was killed with SIGKILL. The lock file stayed where it was |

Read, not run: the documentation of 1.100.1 says that no other handle, in this or any other
process, may hold a second lock, and names `flock` on Unix and `LockFileEx` on Windows. Microsoft's
page on `LockFileEx` says that the system frees the locks of a closed file or an ended process, but
that the time this takes depends on system resources. A start right after a stop could therefore
be refused on Windows.

Not run: Windows and Linux. The tests of the module mean the same on the three systems, and the
`rust` CI job runs them on each. They take the lock twice in one process; two real processes are
tested by the smoke test (M0-48).
