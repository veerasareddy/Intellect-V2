## What this changes

<!-- The task or decision this belongs to (for example M0-04) and what changes. One task, one pull request. -->

## Review checklist (REQ-TEST-011)

The questions are in `docs/spec/quality/20-invariants.md`, section "Review checklist". Answer every one. Any "yes" means changes are required.

Numbers answered "yes", each with the reason:

<!-- Write "none" when every answer is "no". -->

## Gates that ran

<!-- Only what ran, each with its result. List a gate that did not run as "not run", with the reason. -->

- `node scripts/check-spec.mjs`:
- `cargo xtask check`:
- In `ui/`, when a file under `ui/` changes, `npm run check` and `npm run test:e2e`:
