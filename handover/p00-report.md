# P00, task M1-104: the gates of M1 in place of those of M0

State: done. `cargo xtask check` passed on the final files (exit code 0).

## Files changed

| File | SHA-256 | Lines before → after |
|---|---|---|
| `xtask/src/arch.rs` | `84b7be7bd1e47c9dfc6104b759a91fb2fece419278270cbf26125bfa0f5f57a9` | 723 → 877 |
| `crates/api/src/ops/mod.rs` | `280b83ae5c8a851a538839d54a8cc9bfe29f24db0a836887341a0c100077f4d3` | 103 → 271, in the test module only |

Nothing else was changed; `Cargo.lock` is as in `base`. The build itself wrote `desktop/gen` and
`desktop/permissions` into COPY. They are not part of the change: take only the two files. The last 29 lines of
`arch.rs` are as in `base`, for the join with P03.

## What was built

**1. The gate (`arch.rs`).** `m0_gate` and its tests for empty crates are gone. `m1_gate` refuses `ibapi`,
`reqwest`, `tokio-tungstenite` and `lettre` to every member, however deep. M2 deletes that module, its call and
its test `t_g_011_…`. The lasting rules of 04 §3 and 06 L2 are unchanged.

- All members except `desktop` are judged by `cargo metadata --all-features`: every target, optional and dev
  dependencies too. `xtask` is included, which is stricter than the task asks.
- `desktop` is judged by `cargo tree --package desktop --edges no-dev` for macOS arm64, Windows x64 and Linux x64.
  The metadata graph cannot serve here: Tauri 2.13.1 names `reqwest` for Android and iOS, so `desktop` would always
  fail. I tried it, and it does. A library that `desktop` names itself is still refused by the AT-02 rule.
- `tokio`: 02 §Engine and 04 §4 allow it at the edge, so the general refusal is gone. 02 §Engine ("no Tokio type in
  `trading`") and 06 L6 still need it for `trading`. That is now a lasting rule outside the gate, and it covers what
  `trading` takes from `core` and `market`.

**2. No test-only feature in the app (`arch.rs`).** The rule: **no crate of ours is in the shipped app with any
feature on**, `default` included. There is no name to follow and no list to keep, so a forgotten name cannot ship.
Later packages may call a test feature what they like, and switch it on only through `[dev-dependencies]`.

- It reads the features from `cargo tree`. `cargo metadata` cannot tell, even without `--all-features`: it shows
  `contract-suite` on in `runtime`, because the tests of `desktop` ask for it.
- `cargo tauri build` also switches on what `build.features` names in `tauri.conf.json` (read in the source of
  tauri-cli 2.13.1), and `cargo tree` does not see that. So the key is refused, and so are the nine files for one
  system that the bundler would merge (`tauri.macos.conf.json`, `Tauri.linux.toml` and so on).

**3. The operations (`ops/mod.rs`).** The test reads the table in §9 of the M1 list. An operation that is served and
has no row fails; so does one served twice, and an id that stands in the table twice. Listed and not served is fine.
The test against 19 is unchanged. The reader accepts only: the heading and the column line exactly once, six cells
in each row, numbers of three digits or rising ranges, and a task that is `M0` or has its row in §6. The ids are
counted against the sentence above the table ("107 get their"), so a row behind an empty line is not lost.

## Tests

| Test | Proves |
|---|---|
| `t_g_011_no_crate_reaches_a_broker_or_message_library` | Each library, in each crate: named, through another crate, in a circle; `desktop` by the app |
| `t_a_002_only_runtime_depends_on_adapters_and_no_other_crate_names_a_broker_library` | The part of 06 L2 that the graph shows |
| `trading_does_not_reach_tokio` | Directly and through `market`; every other crate may |
| `no_crate_of_ours_is_in_the_app_with_a_feature_on` | Every member, with a test feature, `default`, and two at once |
| `the_bundler_switches_no_feature_on` | `build.features`, the nine other files, a config that is not JSON or not there |
| `a_file_of_the_bundler_that_cannot_be_read_is_not_taken_as_absent` | Only "not found" counts as absent |
| `a_tree_that_cannot_be_read_is_never_taken_as_an_app_without_features` | Empty, without `desktop`, a strange line, not text |
| `a_cargo_that_does_not_show_the_app_fails_the_test` | A failed `cargo tree` fails the check; its arguments are pinned (Unix only) |
| `t_g_011_every_served_operation_has_its_row_in_the_m1_list` | The real list passes; five planted ids and one served twice fail |
| `t_g_011_a_table_that_cannot_be_read_is_never_taken_as_one_with_fewer_rows` | 25 planted changes of the real document, an empty one and a doubled one |

Removed with the M0 gate: four `t_g_011_…` tests in `arch.rs`, a fifth that read target fields, and the exact
comparison with the M0 list.

## Planted in the real manifests

A temporary test called the real `check` with the real cargo on COPY. It passed on the clean tree. Then five plants
stood at once, and all five were reported:

- `reqwest`, renamed to `http`, in `adapters`
- `tokio` in `trading`
- `contract-suite` in `[dependencies]` of `desktop`
- `default = ["measure"]` in `storage`
- `build.features` in `tauri.conf.json`

All were taken out again and the temporary test is deleted. `ibapi`, `lettre` and `tokio-tungstenite` are not in
`Cargo.lock` and I worked offline, so they were planted only in the sample of the unit tests, which run the same
`violations`.

## Break trials

Each change was caught, and each file was restored and compared byte for byte. Rows in one table were partly tried
together, where each had its own test or its own message.

| Change in `arch.rs` | Caught by |
|---|---|
| The Tokio rule is never called | `trading_does_not_reach_tokio` |
| `default` is allowed in the app | `no_crate_of_ours_…` |
| The wrong key of `tauri.conf.json` | `the_bundler_…` |
| `desktop` need not be in the tree | `a_tree_that_…` |
| Only one package of the app is looked at | `t_g_011_no_crate_…` |
| An unreadable file counts as absent | `a_file_of_the_bundler_…` |
| Only direct dependencies are followed | `t_g_011_no_crate_…`, `trading_…` |
| `Tauri.<system>.toml` misspelt | `the_bundler_…`, `a_file_of_the_bundler_…` |
| Strange lines of the tree are skipped | `a_tree_that_…` |
| `adapters` judged by the app and `desktop` by the metadata | `t_g_011_no_crate_…`, and the real tree |

| Change in `ops/mod.rs` | Caught by |
|---|---|
| Served twice is allowed; no row is allowed | `t_g_011_every_served_…` |
| An id twice in the table; any text as a task; a half-empty pair skipped; digits not checked; a range backwards; the count not compared | `t_g_011_a_table_…` |

After the trials one test of `arch.rs` moved further up, unchanged, so that the end of the file stays free for P03.

## The gate runs

`cargo xtask check` ran twice, both with exit code 0: once after the trials, and once more on the final files after
that move. It covers format; clippy without and with all features; the generated contract; tests without and with all
features (62 test runs, 910 passed, 0 failed, 0 ignored, the two passes added together); `cargo deny`; the
architecture test on the real tree; the spec check. `ui/` was not touched, so `npm run check` did not run. Only this
Mac was used: nothing ran on Windows or Linux.

## Lines no unit test runs

In `check`: the closure that reads real files, and the line that reports success. `cargo xtask check` runs both.

## Dependencies and licences

None added. `deny.toml` is unchanged.

## Readings

1. "A test-only feature" is read as any feature of our own crates. Stricter than the task; it also keeps `measure`
   out. A package that wants a feature in the shipped app has to change this rule openly.
2. "However deep" for `desktop` means what the app is built from on its three systems, for the reason given above.
3. A file of the bundler for one system is refused whatever it holds. A package that needs one has to teach the rule
   to read it.

## Not done, and notes

- **Test first was not kept strictly.** Tests and code were written together, so I did not see the new tests fail
  before the code existed. The break trials and the plants show that they can fail.
- T-A-002 is proven only as far as the graph shows. That adapter constructors are visible to `runtime` alone has
  nothing to test yet, because `adapters` is still empty.
- Who changes the table in §9 also changes the sentence that counts it, or the test fails.
- Root `CLAUDE.md` §2 still calls M0 the active milestone and four crates empty. Not my file.
- For the trials I kept copies of the two files in the scratchpad, outside COPY, made with `cp`. They are deleted.
- P01 (M1-01) and the texts it rests on were read; nothing of it is written.
