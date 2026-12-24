# ADR-0034 — Repository layout, governance and delivery order

> **Amended by ADR-0036 on 2026-12-23** (owner decisions D-45, D-46): the capability spike M1b may run beside M0; `research` and `runtime` hold what spec 04 §3 now says; the layout gains `testdata/perf/`; three rules return to the always-on file and engine sessions also load specs 05 and 06. Where the two differ, the later record wins.
> **Amended by ADR-0039 on 2026-12-24** (owner decision D-48): the layout gains `testdata/conformance/`, and evidence notes are committed beside fixtures, permanent tests and registered studies (point 6). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register rows CR-14 and CR-16).
**Supersedes:** the slice order S0 … S11 of 27 (installers last), the steering files as the place
of the rules, spec 24 as a second decision list, `docs/handoff/`, `docs/baseline/` and spec 29 as
working documents. **Amends:** ADR-0014 (what each crate holds).

## Context
The agent rules lived in `.kiro/steering/CLAUDE.md`, which Claude Code does not load, and were
repeated in five other files. Decisions were kept twice (spec 24 and the ADRs). The spec was a
flat list of thirty files with superseded text beside current text. Installers were the last
slice, though the final scope wants an installable build from the first milestone. Nothing said
which model owns which module.

## Decision
1. **One rules file.** Root `CLAUDE.md` holds the behaviour rules, the change checklist, the
   ownership table and the pointers. `.kiro/steering/` holds one file that includes it.
2. **Repository layout** (spec 04 §9 has the full map; root `README.md` shows the top level):
   `crates/` (eight engine crates: `core`, `market`, `trading` with `signal`, `risk`, `account`,
   `wealth`; `adapters` with `ibkr`, `tastytrade`, `sim`, `replay`, `messaging`; `storage` with
   its migrations; `research`; `api`; `runtime`), `desktop/`, `xtask/`, `ui/`, `content/`,
   `testdata/`, `research/`, `docs/`, `scripts/`. No ninth engine crate and no new dependency
   without an ADR. `desktop` and `xtask` hold no business logic.
3. **One concept, one place:** an indicator in `market`, the evaluator in `trading/signal`,
   sizing in `trading/risk`, a database schema in `crates/storage/migrations/`.
4. **Documents.** `docs/spec/` holds current truth only, grouped by domain; a file's two-digit
   number is its stable id. `docs/adr/README.md` is the one decision index and absorbs the
   D-register. `docs/proposals/` holds open change requests and is empty when none is pending.
   `docs/ui/` is the page record.
5. **Kept in git, removed from the tree:** `docs/baseline/`, spec 29 and its two generator
   scripts, `docs/handoff/`. Tag `pre-rescope-2026-12-23` holds them.
6. **Outside the repository:** experiments, scratch scripts, raw datasets, databases, recordings.
   Only fixtures, permanent tests and registered studies are committed.
7. **Ownership.** One implementer per module; nobody else edits it without that owner's review.
   The table is in root `CLAUDE.md`.
8. **Delivery order.** Milestones M0 … M7 (27). M0 is an installable app on macOS arm64, Windows
   x64 and Linux x64 with CI building each installer and running a smoke test on it
   (REQ-REL-015). Atomic tasks are written for the next approved milestone only.
9. **Gates.** `main` is protected by CI and the owner's review. Nothing is committed unless the
   owner asks. A change to authority, order semantics, identities, durability, events or crates
   needs an ADR and a new freeze.

## Consequences
- Path references to spec files change; requirement, test and section numbers do not.
- `scripts/check-spec.mjs` finds spec files by number, so a later rename cannot break it.

## Alternative not taken
Keep the flat spec folder and add an index. The superseded text would still sit beside the
current text.
