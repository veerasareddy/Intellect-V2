---
inclusion: fileMatch
fileMatchPattern: "crates/**"
---
# Engine crates

This file holds no rule. A session that works on engine code also needs the identities (05) and
the authority laws (06), so this file includes both. The specification stays the one copy of
each rule (ADR-0034, ADR-0036 point 25). The rules for every session are in the root `CLAUDE.md`.

#[[file:docs/spec/architecture/05-identities.md]]
#[[file:docs/spec/architecture/06-authority-laws.md]]
