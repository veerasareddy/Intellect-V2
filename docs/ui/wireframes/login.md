# Wireframe — Login and first run (REQ-UI-010)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


```
┌──────────────────────────────────────────────────────────────┐
│                         ▮▮                                   │
│                     I N T E L L E C T                        │
│                    FINANCE LAB · V2                          │
│                                                              │
│   Username  [ veera                     ]                    │
│   Password  [ ••••••••                  ]                    │
│   Code      [ 123 456 ]   (only when TOTP is on)             │
│                                                              │
│   [            Sign in            ]                          │
│   ⚠ 5 failed attempts — try again in 30 s                    │
│                                                              │
│   This install has one owner · local engine 127.0.0.1        │
└──────────────────────────────────────────────────────────────┘

First run (once):
┌ Welcome · 2/5 Mode ───────────────────────────────────────────┐
│ ● Owner ── ● Mode ── ○ Brokers ── ○ Alerts ── ○ Starter pack  │
│ Environment  (●) Paper  ( ) Live                              │
│ Dry Run for live is ON until you turn it off.                 │
│                                    [Back]  [Next]             │
└───────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Username / Password | Required; Enter submits | empty, filled, error | Tab, Enter | REQ-UI-010 |
| TOTP code | Shown only when TOTP is enabled; 6 digits | hidden, shown, wrong | Enter | REQ-UI-010 |
| Sign in | Submits; shows "Signing in…" | idle, busy, failed | Enter | REQ-UI-010 |
| Lockout notice | After 5 failures: countdown before the next try | hidden, counting | — | REQ-UI-010 |
| First-run stepper | Owner → Mode → Brokers → Alerts → Starter pack; Back/Next; finish opens Dashboard | step 1–5 | Enter, Esc = Back | REQ-UI-010 |
| Broker step | Link IBKR, Tastytrade, Schwab, Tradier (credentials go to the OS keychain) or Skip | linked, skipped | Enter | REQ-UI-010 |
| Alerts step | Pair Telegram (one-time code), verify email, or Skip | paired, skipped | Enter | REQ-UI-010 |

Errors name the cause: "Wrong username or password", "Code expired", "Engine not running — start the Intellect service".
