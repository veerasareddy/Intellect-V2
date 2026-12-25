# P01: the owner and the session check (M1-01), and the recorder (part of M1-07)

Working report, kept current while the work runs. Whoever goes on from here needs only this file,
`common.md` beside it, the row M1-01 of `docs/proposals/2026-12-24-m1-task-list.md`, and 21 §2, §5.

- Copy: `<old scratch folder>/m1/p01`
- Build folder: `CARGO_TARGET_DIR=<old scratch folder>/m1/target-a`
- Everything ran on one Mac (macOS, arm64) only. Nothing ran on Linux or Windows.

## Where the work stands

| Piece | State |
|---|---|
| Recorder for the browser tests | Done and accepted by the lead. It merges with P04 |
| 1. The owner's profile and the password check in the engine | Reading is done, no code yet |
| 2. The session check in front of every operation | Not begun |
| 3. The five operations on both hosts, the keychain, the stand-in | Not begun |

**Next step:** write piece 1, test first, in `crates/runtime/src/owner`.

## The recorder

`crates/runtime/tests/recordings.rs` records what the engine answers and compares it with
`ui/tests/fixtures/config-apply.json`, `config-refused.json` and `config-rejected.json`.
To write the files anew: `cargo test -p runtime --test recordings -- --ignored`. This is needed after
every change of the contract, because `system.version` with its `contract_version` is in each file.

Trials, each caught by `t_ui_057_the_browser_tests_replay_what_this_engine_answers`: a changed byte in a
file; a file that no scenario records; the engine's `seq` grows by 2; the files missing.

Once `config.*` needs a session, the recorder must create the owner before it starts to record, so
that no recovery code and no password comes into a file.

## Slips of my own

- In P00 I sent the output of cargo with `>` into
  `<old scratch folder>/p00-check.log` and `p00-check2.log`, although the
  rules forbid writing files that way. Both files are still there. In P01 I do not do it.
