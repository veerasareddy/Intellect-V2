# Wireframe — Analytics (REQ-UI-023)

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Analytics   [Today][7 Days][30 Days][All]      Book [LIVE][PAPER][DRY 🧪]                  │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ OPERATOR SUMMARY  top pattern · worst pattern · top blocker      TODAY'S STRATEGY P/L      │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ STRATEGY PERFORMANCE  lane trades win% PF avg net total                                   │
├──────────────────────────────┬───────────────────────────────────────────────────────────┤
│ TIMING HEATMAP (hour × day)  │ CONVERSION FUNNEL Signals → VOG → Submitted → Filled → Profitable │
├──────────────────────────────┼───────────────────────────────────────────────────────────┤
│ BLOCKER ANALYSIS (reason, n) │ ATTRIBUTION  By VIX · By hour · By regime                  │
├──────────────────────────────┴───────────────────────────────────────────────────────────┤
│ TRADE LEARNING  [search][instrument][exit type][direction][env][broker][book][page size] [clear] │
│ table 65%                                            │ donuts WIN/LOSS · EXIT TYPE · DIRECTION │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ DAILY REPORT                         │ EXCURSIONS (MFE / MAE scatter)                      │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Date presets | Today, 7 Days, 30 Days, All Time | selected | Enter | REQ-UI-023 |
| Book filter | LIVE, PAPER, DRY (🧪) multi-select | selected | Enter | REQ-UI-023 |
| Operator summary | Top pattern, worst pattern, top blocker | — | — | REQ-UI-023 |
| Today's strategy P/L | Per lane today | — | — | REQ-UI-023 |
| Strategy performance table | Lane, trades, win %, profit factor, avg, net | rows, empty | — | REQ-UI-023 |
| Timing heatmap | Win rate by hour × weekday, legend 80%+ … < 25% | — | — | REQ-UI-023 |
| Conversion funnel | Counts and % per stage from Decision records | — | — | REQ-UI-023 |
| Blocker analysis | Reason code, count, share; click filters decisions | — | Enter | REQ-UI-023 |
| Attribution | By VIX bucket, hour ET, market regime | — | — | REQ-UI-023 |
| Trade learning filters | Search, instrument, exit type, direction, environment, broker, book, page size, clear | — | Tab | REQ-UI-023 |
| Trade learning table | Row opens timeline drawer | rows, empty | Enter | REQ-UI-023, REQ-UI-034 |
| Donuts | WIN/LOSS, exit type (target/stop/manual/other), direction | — | — | REQ-UI-023 |
| Daily report | Session summary from ledger, as-of time | — | — | REQ-UI-023 |
| Excursions | MFE / MAE per trade | — | — | REQ-UI-023 |
