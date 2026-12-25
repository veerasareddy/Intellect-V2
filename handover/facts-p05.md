# Facts P05 — calendars, fees, price steps (read 2026-12-24)

Status: **C** = confirmed on an official page I opened. **S** = confirmed only from a search-result summary of an official page (re-check before shipping). **NC** = not confirmed.
All times are US Eastern (America/New_York). USD per contract. "—" = no valid-from date shown.

## Sources
| Id | Address |
|---|---|
| H | https://www.cboe.com/about/hours/us-options/ |
| N | https://www.nyse.com/trade/hours-calendars |
| T26 | https://www.cboe.com/notices/content?id=62500 (notice for 2026-11-26/27) |
| SPXspec | https://www.cboe.com/tradable-products/sp-500/spx-options/spx-specifications/ (snapshot dated 2024-03-19) |
| SPXW | https://www.cboe.com/tradable_products/sp_500/spx_weekly_options/specifications/ |
| SPXspec2 | https://www.cboe.com/tradable_products/sp_500/spx_options/specifications/ |
| FINRA | https://www.finra.org/rules-guidance/rulebooks/finra-rules/2360 |
| VIXFAQ | https://www.cboe.com/tradable_products/vix/faqs |
| IBKR | https://www.interactivebrokers.com/en/pricing/commissions-options.php (refused page reading, HTTP 403; values are from search results) |
| IBKRcboe | https://www.interactivebrokers.com/en/accounts/fees/CBOEoptfee.php (403; search results) |
| TTp | https://tastytrade.com/pricing/ |
| TTc | https://tastytrade.com/commissions-and-fees/ ("Last updated December 17th, 2026"; redirects to a PDF; search results only) |
| CBOEfee | https://www.cboe.com/us/options/membership/fee_schedule/ |

## A1. SPX / SPXW hours
| Fact | Value | St | Source |
|---|---|---|---|
| Regular (RTH) | 09:30–16:15 | C | H, SPXspec |
| Curb | 16:15–17:00 | C | H |
| Global (GTH) | 20:15 (prior evening)–09:25 | C | H, SPXW |
| Expiring SPXW last trade, normal day | 16:00 | C | SPXspec |
| Expiring SPXW last trade, early close | 13:00 | C | SPXspec |
| Non-expiring SPX/SPXW close, 2026-11-27 | 13:15, no Curb | C | T26 (see contradiction 1) |
| Early-close close of SPX on 2026-12-24 | 13:00 on H's table; 13:15 by the pattern of T26 and N | NC | H, N, T26 |
| Early-close close of SPX on 2027-11-26 | 13:15 (N "eligible options"); no Cboe notice yet | NC | N |
| SPXW settlement | PM, cash, European; S&P 500 closing value (last sale in each stock's primary market) | C (PM/cash/European), S (method) | SPXW; SPX fact sheet |
| SPXW cash delivery | next business day, (difference) × 100 | S | SPXspec2 |
| SPX (standard, AM-settled) | last trade the business day before (usually Thu) 17:00; value from opening prices (symbol SET) | C / S | SPXspec |

## A1/A2. Full closing days (SPX regular session, SPY, QQQ)
| Year | Dates | St | Source |
|---|---|---|---|
| 2026 rest | 12-25 | C | H, N |
| 2027 | 01-01, 01-18, 02-15, 03-26, 05-31, 06-18, 07-05, 09-06, 11-25, 12-24 | C | H, N |
| 2028 (NYSE only; Cboe not published) | 01-17, 02-21, 04-14, 05-29, 06-19, 07-04, 09-04, 11-23, 12-25 (01-01 is a Saturday, not observed) | C (NYSE) | N |

## A1/A2. Early closes
| Date | Stocks | Options | St | Source |
|---|---|---|---|---|
| 2026-12-24 (today) | 13:00 | SPY/QQQ 13:00 or 13:15, see above and A2 | C (date) | H, N |
| 2027-11-26 (the only one in 2027) | 13:00 | 13:15 eligible, else 13:00 | C (date, N) | N, H |
| 2028-07-03, 2028-11-24 | 13:00 | 13:15 eligible | C (NYSE only) | N |

SPX GTH around holidays (H, C): on MLK, Presidents', Memorial, Independence (07-05-2027), Labor days GTH runs Sun 20:15–Mon 11:30. Juneteenth 2027-06-18: Thu 20:15–Fri 11:30. Thanksgiving: Wed 20:15–Thu 11:30, then Thu 20:15–Fri 09:25. No GTH: 2027-01-01, 03-26, 12-24; 2026-12-25.

## A2. SPY and QQQ options
| Fact | Value | St | Source |
|---|---|---|---|
| Regular session, normal day | 09:30–16:15 for late-close ETF options; H: those ETF options "continue" to 16:15, no Curb | C (rule), NC (SPY/QQQ by name) | H, N (symbol list is a separate file, not read) |
| Expiring contract last trade, normal day | 16:15 | NC | secondary sources and a Cboe filing on "certain ETF options" only |
| Close, early-close day | 13:15 for eligible options | C (rule), NC (SPY/QQQ by name) | N |
| Expiring contract, early close | 13:00 RTH + 13:15 Curb is stated only for "GTH-eligible multi-listed equity options" (from 2026-11-16); whether SPY/QQQ are in that group is not shown | NC | https://cdn.cboe.com/resources/techspec/technical-specifications-equity-options-extended-trading-hours-faq.pdf (search result) |
| Exercise cut-off (holder's decision) | 17:30 on expiration day | C | FINRA |
| Cut-off on an announced early close | 1 h 30 min after the close (notice by 17:30 the day before) | C | FINRA |
| IBKR's own exercise deadline | 17:25 | S | https://www.interactivebrokers.com/campus/trading-lessons/exercise-and-assignment/ (page attribution from search) |
| Automatic exercise | in the money by $0.01 or more (OCC Rule 805) | S | IBKR, SEC filings |

## A3/A4. Index and share hours
| Fact | Value | St | Source |
|---|---|---|---|
| VIX calculated, normal day | 03:15–09:25 and 09:30–16:15 (methodology PDF says 09:31) | S | VIXFAQ |
| VIX on early-close days | — | NC | — |
| SPX index value hours, regular session | — | NC (S&P DJI page not found) | — |
| SPX index value overnight | a 2024 Cboe filing text mentions about 03:00–09:25 | NC | SR-CBOE-2024-031 (search result) |
| SPY (NYSE Arca) early / core / late | 04:00–09:30 / 09:30–16:00 / 16:00–20:00 | C | N |
| SPY early-close day core / late | ends 13:00 / late ends 17:00 | C | N |
| NYSE Arca overnight session | 21:00–04:00, Sun–Thu nights; none the evening before a holiday | C | N |
| QQQ (Nasdaq) pre / regular / after | 04:00–09:30 / 09:30–16:00 / 16:00–20:00 | S | https://www.nasdaq.com/market-activity |
| QQQ early-close extended end | — | NC | — |

## A5. Expiry weekdays
| Fact | Value | St | Source |
|---|---|---|---|
| SPXW | Mon–Fri, plus third Friday / month end; no SPXW on a standard SPX or EOM expiry date | C | SPXW |
| SPXW holiday rule | moves to the preceding business day; a Monday expiry moves to Tuesday | C | SPXW |
| SPY, QQQ | Mon–Fri (daily short-term series; none listed where a monthly/quarterly expires) | S | https://www.sec.gov/files/rules/sro/nyseamer/2026/34-105111-ex5.pdf |
| SPY/QQQ holiday rule | Monday → next business day; other days → preceding | S | SEC exchange filings (same search) |

## B1. Interactive Brokers
| Item | Value | Valid from | St | Source |
|---|---|---|---|---|
| Tiered, ≤10,000 contracts/month: premium <0.05 / 0.05–<0.10 / ≥0.10 | 0.25 / 0.50 / 0.65 | — | S | IBKR |
| Tiered 10,001–50,000: <0.05 / ≥0.05 | 0.25 / 0.50 | — | S | IBKR |
| Tiered 50,001–100,000 / >100,000 | 0.25 / 0.15 | — | S | IBKR |
| Minimum per order | 1.00 | — | S | IBKR |
| Fixed | 0.65 flat; FAQ: Fixed for US options is for IBKR Lite only and includes third-party fees | — | S, contradicted | https://www.interactivebrokers.com/support/faq/content/much-charge-options-35789237 |
| Separate commission table for SPX/SPXW | SPX page says 0.70–2.51 all in; no band table | — | NC | https://www.interactivebrokers.com/en/trading/cboe.php |
| Exercise / assignment | no commission (US stock and index options) | — | S | https://www.interactivebrokers.com/support/faq/content/there-commissions-associated-option-exercise-1112364377 |
| Charge on worthless expiry / cash settlement | none found; IBKR lists US index options with no fee | — | S | IBKR other-fees page |
| ORF pass-through | pages show 0.02345 and 0.0401 | — | NC | IBKR |
| CAT pass-through | pages show 0.0003 and 0.0022 | — | NC | IBKR |
| SPY/QQQ exchange fee | depends on the exchange and on add/remove liquidity; no single band table | — | NC | IBKR |

## B2. tastytrade
| Item | Value | Valid from | St | Source |
|---|---|---|---|---|
| ETF options commission open / close | 1.00 / 0.00 | — | C | TTp |
| ETF options cap per leg (opening) | 10.00 | — | C | TTp |
| Broad-based index options open / close | 1.00 / 0.00 | — | C | TTp |
| Cap on SPX/VIX | none (caps do not apply to single-listed index options) | — | S | https://support.tastytrade.com/support/s/solutions/articles/43000521134 |
| Clearing fee, buy and sell | 0.10 | 2026-12-17 page | S | TTc |
| SPX exchange fee (open and close) | 0.60, no premium band shown; SPXW not listed separately | 2026-12-17 page | S, contradicted | TTc |
| ORF | charged; amount unreadable in the result | — | NC | TTc |
| Exercise / assignment (incl. cash-settled index example) | 5.00 per event (equity spread article: per leg, any quantity) | — | S | https://support.tastyworks.com/support/solutions/articles/43000435308-settlement-and-expiration-of-cash-settled-index-options |
| Worthless expiry | no fee | — | S | https://support.tastytrade.com/support/s/solutions/articles/43000435302 |

## B3. Exchange and regulatory fees (both brokers pass these on)
| Item | Value | Buy / sell | Valid from | St | Source |
|---|---|---|---|---|---|
| Cboe customer SPX/SPXW, premium <1.00 | 0.36 | both | page effective 2026-12-14 | C (SPX), S (SPXW) | CBOEfee, IBKRcboe |
| Cboe customer SPX/SPXW, premium ≥1.00 | 0.45 | both | 2026-12-14 | C (SPX), S (SPXW) | CBOEfee, IBKRcboe |
| Execution surcharge, public customer | 0.00 (0.21 SPX / 0.14 SPXW is for other capacities per the same sources) | — | — | NC | IBKRcboe; SR-CBOE-2026-085 |
| OCC clearing | 0.025 | both | 2025-01 | S | IBKR; https://www.federalregister.gov/documents/2026/11/19/2026-23547/ |
| OCC clearing holiday | 0.00 for trades 2026-12-01 to 12-31; 0.025 again from the first trading day of 2027 | both | 2026-12-01 | S | https://infomemo.theocc.com/infomemos?number=59970 |
| FINRA TAF | 0.00329 | sells only | 2026; listed unchanged for 2027 and 2028 | S | https://www.finra.org/rules-guidance/rule-filings/sr-finra-2024-019/fee-adjustment-schedule |
| TAF holiday | 0.00 for 2026-10-01 to 12-31; resumes January 2027 | sells | 2026-10-01 | S | SR-FINRA-2026-021; TTc |
| SEC Section 31 on SPY/QQQ options | 20.60 per 1,000,000 of sale value | sells only | 2026-04-04, until 60 days after the FY2027 appropriation | C | https://www.sec.gov/rules-regulations/fee-rate-advisories/2026-2 |
| SEC fee on SPX/SPXW (index options) | exempt (17 CFR 240.31, any option on a security index) | — | — | S | govinfo CFR 240.31 (2021 edition) |
| ORF, Cboe (C1), customer, per side | 0.01248 (was 0.0023); only on trades executed on that exchange | both | 2026-07-01 | S | https://www.federalregister.gov/documents/2026/07/17/2026-14398/ |
| ORF, other exchanges | differs: PHLX 0.0080, NYSE Arca 0.0080 (from 2026-09-01), MIAX 0.0170, Emerald 0.0220, Pearl 0.0240, MEMX 0.0200 | both | 2026-07 to 09 | S | SEC filings 34-105886, 34-105892, 34-105952, 34-106032; FR 2026-12258 |
| CAT fee 2026-1 | 0.000001 per equivalent share = 0.0001 per contract | both | 2026-05 to 12 | S | FINRA/exchange CAT filings |
| CAT fee 2027-1 | 0.000008 per equivalent share = 0.0008 per contract (executing broker, each side) | both | January 2027 activity | S | https://www.federalregister.gov/documents/2026/12/23/2026-26132/ |

At expiry (worthless or cash settled): no exchange, OCC, TAF, ORF or CAT fee was stated as charged; these are per executed trade. **NC** as an explicit statement, except the broker rows above.

## C. Minimum price steps
| Product | Single leg | St | Source |
|---|---|---|---|
| SPX and SPXW, price <3.00 | 0.05 | S | SPXspec2; https://cdn.cboe.com/resources/spx/spx-fact-sheet.pdf |
| SPX and SPXW, price ≥3.00 | 0.10 | S | same |
| SPY, QQQ, all series and prices | 0.01 | S | SEC Penny Interval Program filings (e.g. https://sec.gov/files/rules/sro/nms/2019/34-87681.pdf) |
| SPX/SPXW multi-leg, net price | 0.05 (boxes/rolls 0.01); legs may fill in 0.01 | S | Cboe Rule 5.4(b); SPXspec2 |
| SPY/QQQ multi-leg | — | NC | — |

## Contradictions
1. Early-close SPX close: H's table shows RTH to 13:00 (2026-11-27 and 12-24; 2027-11-26); T26 gives 13:15 for SPX/VIX/XSP on 2026-11-27, and N says 13:15 for eligible options. SPXspec's 13:00 is for expiring SPXW only.
2. tastytrade SPX fee: 0.60 (TTc) against 0.65 (https://tastytrade.com/learn/trading-products/other-products/indices/).
3. Cboe's customer SPX fee (0.36/0.45) is not tastytrade's flat 0.60; how the broker derives it is not stated.
4. IBKR surcharge page shows SPX weekly 0.49 (<1.00) / 0.58, against 0.36/0.45 on IBKRcboe (https://investors.interactivebrokers.com/en/accounts/fees/options-surcharge-fees.php).
5. IBKR pages disagree on ORF (0.02345 / 0.0401), CAT (0.0003 / 0.0022), and an older page shows 0.70 where the current one shows 0.65. None matches the per-exchange ORF now in force.
6. SEC 2002 release exempted only non-narrow-based index options; the later CFR text exempts all index options.

## Open
- Expiring SPY/QQQ last trade (normal and early-close day); SPY/QQQ membership of the late-close list.
- SPX close today (13:00 or 13:15) for non-expiring series; VIX early-close hours; SPX index hours.
- IBKR ORF/CAT pass-through and SPY/QQQ exchange fees: take from a paper/live commission report or the account fee page.
- tastytrade ORF amount and CAT pass-through; whether it passes the SEC and TAF amounts unrounded.
- SPY/QQQ multi-leg step. Cboe 2028 calendar.
