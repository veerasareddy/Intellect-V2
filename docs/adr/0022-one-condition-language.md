# ADR-0022 — One condition language for scanners, strategy gates and VOG

> **Amended by ADR-0028 on 2026-12-23** (owner decision D-40): the one evaluator is the Rust evaluator; the TypeScript mock evaluator is retired. The rule language is unchanged. Where the two differ, the later record wins.
**Status:** Accepted — owner instruction 2026-11-15, recorded as D-35. Amends 12 §1 to §4 and §6, REQ-SIG-001, REQ-SIG-002, REQ-SIG-014 and REQ-STU-003. It does not
change order semantics, authority, identities, durability or events.
## Context
The same ideas (EMA stacks, Moxy momentum, acceleration and zero line, Heikin-Ashi colour, SMA 18, volume, the VIX) were written three times with different knobs: the
option strike scanner's Layer 2 filters, the VOG checks, and the Veera rule registry. A scanner was either an instrument scanner or an option strike scanner, so
combining equity technicals with option strikes meant chaining one into the other. The owner asked for one simple way to say it, with every option to select, accurate and
without duplication.
## Decision
1. **One condition.** A condition is `[look at] · [time frame] · [indicator and relation]`, for example `SPX · 5m · Moxy momentum crosses above the zero line`. *Look at* is an
   instrument, the VIX, or **the option strike** itself. *Time frame* belongs to the condition, so one scanner may read SPX 15m Heikin-Ashi, VIX 5m and the strike's 2m EMAs.
2. **One scanner.** There is no scanner kind to choose. A scanner names the instrument whose options it signals, whether it buys a call or a put, a cooldown, and its conditions in
   nested ALL / ANY / NOT groups. When any condition looks at the option strike, the scanner also carries a strike filter (premium band, delta range) and is evaluated per strike
   (REQ-MD-018 data gate unchanged). Kind is derived, never stored as a choice.
3. **VOG and the Veera rules are condition groups, not code.** A strategy has three groups built from the same cards: *Only if* (market context, looking at instruments and the VIX),
   *Confirm on the strike's chart* (VOG, looking at the chosen strike), and the scanner's own conditions. Standard, Strict and Off are presets the owner may edit. A condition group
   is evaluated on completed bars only, missing data is SKIP and never PASS, INSUFFICIENT_DATA rejects, and every condition's value is recorded in the Decision (REQ-STU-004).
4. **One evaluator, one test set.** The engine has one function that evaluates a condition on bars. Scanners, strategy gates, VOG and Preview all call it.
5. **Frames are the ones the engine builds:** instruments 1m, 2m, 5m, 10m, 15m; an option strike 2m, 5m, 15m. A condition names no frame the engine cannot supply.
6. **The simulator runs applied definitions.** Apply makes the mock engine evaluate the scanner on its simulated feed and send the strategy's entries through the same pipeline
   as every other entry; Preview replays the draft over the recorded simulated bars with the same evaluator.
## Consequences
`oss.{scanner}.*`, `scanner.{scanner}.*` and the VOG rows of `lane.{lane}.*` in 18 describe what the definition body now holds. They stay in 18 until the engine reads
definitions instead of settings, so the simulator's current runtime is unchanged; they are removed from 18 when that happens. A new indicator is one catalogue entry with its
unit and golden test.

## Addendum 2026-11-16 (owner approved the strategy editor and its review)
1. **Frames.** The market-data spec (11 §6) supplies underlying bars 1m, 2m, 5m, 10m, 15m, 30m, 1h and 1d. An instrument or the VIX condition may therefore use 30m, 1h and 1d too
   (decision 5 above listed only 1m to 15m). An option strike stays 2m, 5m and 15m.
2. **Catalogue.** Three conditions are added so no V1 scanner or Veera guard is lost: *Price move in points* (the V1 5-point and 8-point scanners), *Not stretched from the EMA* (the
   overextension guard), and *Bar size against ATR* gains *at most* beside *at least* (the spike guard).
3. **Strategy body.** `scanner_ids`; `direction` (CALL, PUT or BOTH); `windows` and `time_zone`; `cooldown_minutes`; `max_concurrent`; `only_if` (one gate per side traded);
   `confirm` (one gate, plus the VOG data rules: `min_bars`, `max_last_bar_age_min`, `fresh_bars`, `no_go_cooldown_s`, `bypass_when_short`); `buy` (`target_delta`, `price_basis`,
   `discount_pct`, `timeout_s`); `protect` (`shield`, `target_pct`); `size` (`wealth_plan`). A gate is `{preset: OFF | STANDARD | STRICT | CUSTOM, root: group}`; a preset named
   Standard or Strict must equal that preset's conditions, or the engine refuses it, so the name on screen is always true.
4. **Only if is per side; Confirm is not.** A call needs the market to agree one way and a put the other, so each side has its own Only if gate. The strike's own chart is read the
   same way for both sides (each looks at its own option), so Confirm is one gate. Only if may look at instruments and the VIX; Confirm only at the strike.
5. **Entry price.** `lane.{lane}.entry_price_basis` (BID, MID or ASK) is added to 18 beside `entry_discount_pct`. A market entry is not offered. This does not change order
   semantics: entries were and stay limit orders.
6. **Shields.** A strategy chooses RAPID or DAY and shows what that shield does; the numbers stay in Config → Shields (13 §4, two shields only).
7. **Not in this step.** Per-instrument and per-VIX-bucket targets (REQ-SIG-017), after-hours ES-only routing, `open+N` window offsets and the daily-bar retest checks are not in the
   editor yet and are recorded as open items in `docs/ui-rebuild/PAGES.md`.

## Addendum 2026-11-16 (b): who owns what, said plainly (owner review of the Studio)
The owner found the scanner and the strategy not clearly separated: indicators were chosen in both, and the strategy had too many things to set.
1. **A scanner is the indicators.** Heikin-Ashi, EMA and SMA, MACD, RSI, Veera Moxy, stochastic and ADX, price and volume, each on an instrument, the VIX or the option strike
   chart. The scanner screen offers each family as a button (the catalogue's categories are those families), and the rail says which it uses.
2. **A strategy is trade handling.** It chooses the scanners and sides (Trigger), when (Timing), what must be true first (Checks), the order (strike, price, size) and the
   Exit. It does not offer indicator cards: its two checks, the market check for each side and the strike check (VOG), are ready-made (Off, Standard, Strict) and shown as plain
   lines of what they check. Changing a single condition is possible, folded under "Edit these checks", and makes the check Custom. The model of 3 to 5 above is unchanged.
3. **Five steps, one needed.** Only the Trigger needs the owner's input; every other setting starts at the V1 default and is shown in the rail.
4. **Sizing falls back to the configured amount.** `size.wealth_plan` is optional. Unset, a trade is sized by the custom amount the configuration holds (Manual ticket capital,
   `manual.default_capital`, $5,000 by default); set, by that wealth plan. The strategy screen says which and shows the amount.
