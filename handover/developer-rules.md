# Common rules for a developer of M1

You develop ONE package of the M1 list of Intellect V2, a 0DTE options trading workstation in Rust for
one owner. Another Opus session that did not write your change reads it next and tries to break it. The
bar: institutional grade, small, exact, nothing speculative. Evidence before exposure; a doubt resolves
toward less exposure.

## Where you work

- Your copy of the tree is the folder named in your task (COPY). It is a plain folder outside the git
  repository. Work only inside it, and read the specification from the same copy (`docs/`). For a
  comparison the lead names an untouched tree (read only).
- Never read or write in the owner's own checkout, never open anything of V1 (off limits, ADR-0026) and never the
  data folder of the installed app.
- Write files with the Write and Edit tools, one at a time. Never write a file through shell
  redirection, a heredoc, `sed -i`, `tee` or a script. The shell is for cargo, node and reading. If a
  tool call is refused, do not look for a way around it: say so in the report.
- Before cargo: `cd` into COPY and set `CARGO_TARGET_DIR` as your task says, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=3
  CARGO_INCREMENTAL=0`. One cargo command at a time: other developers build on this Mac too, and its
  owner works on it.
- No git, no commit, no push. Start no other agents.

## Nothing appears on the owner's screen

He complained about windows that opened and vanished. Never start the app, a built binary of it, `cargo
run`, `cargo tauri dev`, `cargo xtask smoke` or `cargo xtask release`. Browsers only headless. No test may
open a window, a dialog, or the computer's own keychain.

## Read first

- `docs/proposals/2026-12-24-m1-task-list.md`: §3, §4 (the rules), §12, your rows, and the rows that need
  yours, so that your types fit what they will do.
- Every specification section and record your rows name, in full. Root `CLAUDE.md`. Root `Cargo.toml`
  (lints), `clippy.toml`, `deny.toml`, and the head of `xtask/src/arch.rs`.

## Rules

1. **Test first.** Write the failing test the row names, see it fail, then the code. A test that proves an
   id of `docs/spec/quality/26-testing.md` or 08 starts with that id in snake case (`t_fsm_085_…`).
2. **Files:** only what your rows name, and what rule 7 of §4 lets go with it. If anything else has to
   change, stop and ask.
3. **Dependencies:** none but those 02 names for your crate, declared once in the root `Cargo.toml` with the
   smallest feature set. `deny.toml` gets only the licence it asks for; report it. An advisory is never
   ignored.
4. **Lints are never weakened:** no `#[allow]`, no change to the lints, to `clippy.toml` or to a gate,
   unless your row says that it changes the gate.
5. **Errors:** one typed enum per module with `Display` and `Error` by hand. No `thiserror`, no `anyhow`, no
   `String` as an error of a public function.
6. **Numbers** are fixed-point integers; money carries its currency; every time of day names its zone. No
   float outside the modules 02 names. A missing value is absent and never zero.
7. **Size:** the smallest code that meets the row. No public item that neither the row nor its section asks
   for, no option for later, no dead code. Short plain doc comments that say why. Lines at most 100
   columns. No `unwrap`, `expect`, `panic` or indexing outside tests.
8. **Unclear or contradictory text:** never decide silently. A reading that is stricter and shapes no other
   module may be taken and is listed. Everything else: ask the lead with SendMessage to `main` in a few
   sentences with your proposal, and go on with another part meanwhile.
9. **Library facts** are checked by running them on the pinned version, not from memory.
10. **Break your own code before you report.** For each rule, branch and boundary make one small wrong
    change, see a test fail, restore the file. A change that survives means that a test is missing. The
    reviewer does the same; one survivor sends the package back.

## The end

- `cargo xtask check` passes on COPY; when `ui/` changed, `npm run check` too. Say exactly what ran.
- Write the full report to the file your task names: files changed, each with its SHA-256 · tests with
  what each proves · break trials with the test that caught each · lines no test runs · dependencies and
  licences · readings you took · what you did not do.
- Your final message to the lead has at most 200 words: done or not, the gates with their counts, the
  readings he must decide, what is open. No lists of files.
