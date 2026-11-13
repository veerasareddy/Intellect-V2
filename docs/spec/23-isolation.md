# 23 — V1 Isolation

V1 (`/Users/veera/Intellect-FinLab-Dev`) is a production system and runs indefinitely.
V2 must never disturb it (REQ-G-008).

| Area | V1 | V2 | Rule |
|---|---|---|---|
| Source folder | `/Users/veera/Intellect-FinLab-Dev` | `/Users/veera/Intellect-V2` | V2 work never writes in the V1 folder and never runs git there |
| Git repository | V1 repo | Separate repo | No submodule, no shared remote branch |
| UI dev port | 5173 | 5273 (`strictPort`) | V2 refuses to start if 5273 is taken rather than move to another port |
| Engine port | 8000 | 8710 | Bound to 127.0.0.1 |
| Data directory | `databases/` inside the repo | `~/Library/Application Support/IntellectV2` (and OS equivalents) | No V1 database is read or copied |
| Secrets | `.encryption_key`, `intellect.env` | OS keychain | Never copied |
| Services | `com.intellect.finlab`, `com.intellect.kiroguardian` | `com.intellect.v2.engine`, `com.intellect.v2.updater` | Different labels; V2 installer never touches V1 plists |
| IBKR client IDs | V1's IDs | 700–799 (configurable 500–999) | Never collides with V1 |
| Broker accounts | Accounts V1 trades | Same accounts possible only with explicit owner opt-in | V2 detects V1 activity (V1 order references and client IDs) and refuses with `ACCOUNT_IN_USE_BY_V1` |
| Shadow mode | Trades normally | Reads the same market data and logs decisions; places no orders | Decision diff report (REQ-TEST-008) |

What V2 may take from V1: behaviour, rules, numbers, UI look, and plain business data such
as the wealth-plan ladder CSVs — always reimplemented or copied as fixtures, never imported
as running code.
