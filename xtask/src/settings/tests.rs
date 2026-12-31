//! What the generator makes of the tables and the words, and what it refuses.

use super::*;
use crate::tests::Temp;
use serde_json::{Value, json};
use std::io::Write as _;
use std::process::{Command, Stdio};
use table::{Kind, Shipped};

const OF_18: &str = include_str!("../../../docs/spec/interface/18-config-manifest.md");

const ONE: &str = "`feed.late_s` | seconds | 15 | 5–60 | HOT | REQ-MD-002";

/// A document with these rows in one table.
fn tables(rows: &[&str]) -> String {
    let rows: String = rows.iter().map(|row| format!("| {row} |\n")).collect();
    format!(
        "## Feeds\n\nText with `feed.late_s`.\n\n\
         | Field id | Type | Default | Bounds | Activation | Req |\n|---|---|---|---|---|---|\n{rows}"
    )
}

fn entry(change: &[(&str, Value)]) -> Value {
    let mut entry = json!({
        "label": "Late after", "help": "It is late.", "level": "basic", "ui_widget": "number",
        "unit": "seconds", "factor": "1",
    });
    for (key, value) in change {
        let entry = entry.as_object_mut().unwrap();
        if value.is_null() {
            entry.remove(*key);
        } else {
            entry.insert((*key).to_owned(), value.clone());
        }
    }
    entry
}

fn file(fields: Value) -> String {
    let labels =
        json!({ "DEGRADED": "It waits.", "DRY RUN ONLY": "It plays.", "HALTED": "It ends." });
    file_with(&fields, &labels)
}

fn file_with(fields: &Value, labels: &Value) -> String {
    let file = json!({ "fields": fields, "labels": labels });
    serde_json::to_string_pretty(&file).unwrap() + "\n"
}

const fn with<'a>(settings: &'a [&'a str]) -> Build<'a> {
    Build {
        settings,
        remarks: &[],
        renamed: &[],
    }
}

fn refused(rows: &[&str], words: &str, settings: &[&str]) -> Vec<String> {
    refused_by(&tables(rows), "", words, &with(settings))
}

fn refused_by(spec: &str, modes: &str, words: &str, build: &Build<'_>) -> Vec<String> {
    match manifest(spec, modes, words, build) {
        Ok(_) => Vec::new(),
        Err(found) => found,
    }
}

/// The column and why it is refused, in the first row of the table of a document.
fn wrong(row: &str) -> String {
    let spec = tables(&[row]);
    let why = table::rows(&spec).unwrap()[0].read(&[]).unwrap_err();
    let place = "docs/spec/interface/18-config-manifest.md:7, ";
    why.strip_prefix(place).unwrap().to_owned()
}

#[test]
fn t_cfg_001_a_setting_without_words_and_words_without_a_setting_stop_the_build() {
    let good = file(json!({ "feed.late_s": entry(&[]) }));
    assert_eq!(refused(&[ONE], &good, &["feed.late_s"]), [""; 0]);
    assert_eq!(
        refused(&[ONE], &file(json!({})), &["feed.late_s"]),
        ["`feed.late_s`: it has no words"]
    );
    // It stands in 18, and no task of this build reads it yet.
    assert_eq!(
        refused(&[ONE], &good, &[]),
        ["`feed.late_s`: the words belong to no setting of this build"]
    );
    assert_eq!(
        refused(&[], &good, &["feed.late_s"]),
        ["`feed.late_s` stands in no table of 18"]
    );
}

#[test]
fn t_cfg_001_an_entry_with_a_missing_a_strange_or_an_empty_key_stops_the_build() {
    let null = Value::Null;
    for (change, why) in [
        (("label", null.clone()), "its words lack the key `label`"),
        (("help", null.clone()), "its words lack the key `help`"),
        (("level", null.clone()), "its words lack the key `level`"),
        (
            ("ui_widget", null.clone()),
            "its words lack the key `ui_widget`",
        ),
        (("unit", null.clone()), "its words lack the key `unit`"),
        (("factor", null), "its words lack the key `factor`"),
        (("help", json!(" ")), "`help` is not a text, or it is empty"),
        (
            ("factor", json!(1)),
            "`factor` is not a text, or it is empty",
        ),
        (
            ("level", json!("expert")),
            "`expert` is not one of: basic, advanced",
        ),
        (
            ("ui_widget", json!("toggle")),
            "`toggle` is not one of: number",
        ),
        (
            ("choices", json!({})),
            "its words have the key `choices`, which it does not take",
        ),
    ] {
        let words = file(json!({ "feed.late_s": entry(&[change]) }));
        let found = refused(&[ONE], &words, &["feed.late_s"]);
        assert_eq!(found, [format!("`feed.late_s`: {why}")]);
    }
}

/// "15 minutes" for a setting that holds 15 seconds is a sentence that nobody else would question.
#[test]
fn t_cfg_001_a_unit_or_a_factor_that_does_not_fit_the_type_stops_the_build() {
    const MS: &str = "`a.b_ms` | ms | 2000 | 250–15,000 | HOT | R";
    const SECONDS: &str = "`a.b_s` | seconds | 15 | 5–60 | HOT | R";
    const MINUTES: &str = "`a.b_min` | minutes | 15 | 5–60 | HOT | R";
    const COUNT: &str = "`a.keep` | int | 14 | 3–90 | HOT | R";
    const COUNTED_MS: &str = "`a.gap_ms` | int | 1000 | 200–5000 | HOT | R";
    const COUNTED_HOURS: &str = "`a.session_hours` | int | 12 | 1–24 | HOT | R";
    const SHARE: &str = "`a.stop_pct` | pct | 1.00 | 0.10–5 | HOT | R";
    const PERCENT: &str = "`a.gate_pct` | pct | 100 | 90–100 | HOT | R";
    const PRICE: &str = "`a.price` | px | 2.50 | 0.05–100 | HOT | R";
    const MONEY: &str = "`a.cap` | money or unset | unset | 1–5 | HOT | R";
    let found = |row: &str, unit: &str, factor: &str| {
        let id = row.split('`').nth(1).unwrap();
        let entry = entry(&[("unit", json!(unit)), ("factor", json!(factor))]);
        let found = refused(&[row], &file(json!({ id: entry })), &[id]);
        let start = format!("`{id}`: the unit `{unit}` with the factor `{factor}` does not show ");
        let end = |why: String| why.strip_prefix(&start).unwrap().to_owned();
        found.into_iter().next().map(end)
    };
    for (row, unit, factor) in [
        (MS, "milliseconds", "1"),
        (MS, "seconds", "0.001"),
        (SECONDS, "seconds", "1"),
        (MINUTES, "minutes", "1.0"),
        (COUNT, "backups", "1"),
        (COUNTED_MS, "seconds", "0.001"),
        (COUNTED_HOURS, "hours", "1"),
        (SHARE, "%", "100"),
        (PERCENT, "%", "1"),
        (PRICE, "USD", "1"),
        (MONEY, "USD", "1"),
    ] {
        assert_eq!(found(row, unit, factor), None, "{row}");
    }
    for (row, stored_in, wrong) in [
        (
            MS,
            "milliseconds",
            &[("seconds", "1"), ("minutes", "0.001"), ("ms", "1")][..],
        ),
        (
            SECONDS,
            "seconds",
            &[
                ("minutes", "1"),
                ("seconds", "100"),
                ("seconds", "0"),
                ("seconds", "-1"),
                ("minutes", "1/60"),
                ("%", "1"),
                ("backups", "1"),
            ],
        ),
        (MINUTES, "minutes", &[("seconds", "1"), ("hours", "1")]),
        (
            COUNT,
            "a count",
            &[
                ("backups", "10"),
                ("minutes", "1"),
                ("%", "1"),
                ("USD", "1"),
            ],
        ),
        (
            COUNTED_MS,
            "milliseconds",
            &[("seconds", "1"), ("steps", "1")],
        ),
        (COUNTED_HOURS, "hours", &[("days", "1"), ("minutes", "1")]),
        (SHARE, "a share of 1", &[("%", "1"), ("USD", "1")]),
        (PERCENT, "percent", &[("%", "100"), ("percent", "1")]),
        (PRICE, "USD", &[("USD", "100"), ("%", "1")]),
        (MONEY, "USD", &[("EUR", "1"), ("USD", "0.01")]),
    ] {
        for (unit, factor) in wrong {
            let why = format!("{stored_in} exactly");
            assert_eq!(found(row, unit, factor), Some(why), "{row}");
        }
    }
    for row in [
        "`a.b` | bool | true | — | HOT | R",
        "`a.b` | enum | mid | natural/mid | HOT | R",
        "`a.b` | time | 17:05 | read in `a.zone` | HOT | R",
    ] {
        let widget = row.split(" | ").nth(1).unwrap();
        let widget = [("bool", "toggle"), ("enum", "select"), ("time", "time")]
            .into_iter()
            .find_map(|(kind, name)| (kind == widget).then_some(name));
        let mut entry = entry(&[("ui_widget", json!(widget)), ("factor", Value::Null)]);
        if row.contains("enum") {
            entry["choices"] = json!({ "natural": "At the ask", "mid": "In the middle" });
        }
        let why = "`a.b`: its words have the key `unit`, which it does not take";
        assert_eq!(
            refused(&[row], &file(json!({ "a.b": entry })), &["a.b"]),
            [why]
        );
    }
}

/// The tables say "in percent" where 1.0 is 1 %. Everything else with a least value below 1 is a
/// share, where 0.20 is 20 % (18 §The words of a setting).
#[test]
fn each_percentage_of_18_is_known_as_a_share_or_as_percent() {
    let rows = table::rows(OF_18).unwrap();
    let remark = |id| (id, ", in percent of risk capital; owner decision D-41");
    let remarks = ["risk.per_trade_risk_pct", "risk.max_position_cost_pct"].map(remark);
    let mut in_percent = Vec::new();
    let mut shares = 0;
    for row in &rows {
        match row.read(&remarks) {
            Ok(meaning) if meaning.stored_in == Some("percent") => in_percent.push(row.id),
            Ok(meaning) if meaning.stored_in == Some("a share of 1") => shares += 1,
            _ => {}
        }
    }
    let of_18 = [
        "md.history.entry_gate_coverage_pct",
        "risk.per_trade_risk_pct",
        "risk.max_position_cost_pct",
    ];
    assert_eq!(in_percent, of_18);
    assert!(shares > 20, "{shares}");
}

/// `serde_json` keeps the last of two alike and says nothing.
#[test]
fn t_cfg_001_an_id_or_a_key_that_stands_twice_stops_the_build() {
    let good = file(json!({ "feed.late_s": entry(&[]) }));
    let label = "      \"label\": \"Late after\",\n";
    let twice = good.replace(label, &format!("{label}{label}"));
    let found = refused(&[ONE], &twice, &["feed.late_s"]);
    assert_eq!(
        found,
        [
            "content/config/words.json: line 7 (`\"label\": \"Late after\",`) is not where it \
          belongs: an id or a key stands twice, the keys are not in the order of the alphabet, or \
          the layout differs"
        ]
    );
    let (head, rest) = good.split_once("    \"feed.late_s\"").unwrap();
    let (one, end) = rest.split_once("    }\n").unwrap();
    let id = format!("    \"feed.late_s\"{one}    }}");
    let found = refused(
        &[ONE],
        &format!("{head}{id},\n{id}\n{end}"),
        &["feed.late_s"],
    );
    assert!(
        found[0].contains("line 10 (`},`) is not where it belongs"),
        "{found:?}"
    );

    assert_eq!(
        refused(&[ONE, ONE], &good, &["feed.late_s"])[0],
        "`feed.late_s` stands 2 times in the tables of 18"
    );
}

#[test]
fn t_cfg_001_a_label_that_stands_twice_in_a_section_stops_the_build() {
    let down = "`feed.down_s` | seconds | 60 | 15–300 | HOT | REQ-MD-002";
    let ids = ["feed.late_s", "feed.down_s"];
    let words = file(json!({
        "feed.down_s": entry(&[("label", json!("Late After"))]), "feed.late_s": entry(&[]),
    }));
    let why = "`feed.down_s`: its label is the one of `feed.late_s`, and both stand in `Feeds`";
    assert_eq!(refused(&[ONE, down], &words, &ids), [why]);
    let two = tables(&[ONE]) + &tables(&[down]).replace("## Feeds", "\n## Alarms");
    assert_eq!(refused_by(&two, "", &words, &with(&ids)), [""; 0]);
}

#[test]
fn t_cfg_001_a_field_id_or_a_name_from_the_inside_stops_the_build() {
    let price = "`feed.price` | enum | mid | natural/mid | HOT | R";
    let found = |help: &str, natural: &str| {
        let words = json!({ "feed.price": {
            "label": "Price", "help": help, "level": "basic", "ui_widget": "select",
            "choices": { "natural": natural, "mid": "In the middle" },
        }});
        refused(&[ONE, price], &file(words), &["feed.price"])
    };
    // A part of a word is no such name, and neither is a time of day or a number.
    let plain = "An alarm at 9:30 a.m. warns you, 1.5 % below the plane.";
    assert_eq!(found(plain, "At the ask"), [""; 0]);
    let inside = "a name from the inside of Intellect";
    for (text, held) in [
        ("See `feed.late_s`.", "the id `feed.late_s`".to_owned()),
        ("As (feed.limit) says.", "the id `feed.limit`".to_owned()),
        ("The late_s of it.", "the id `late_s`".to_owned()),
        ("One Lane waits.", format!("`lane`, {inside}")),
        ("The rungs wait.", format!("`rung`, {inside}")),
        ("It arms: arm it.", format!("`arm`, {inside}")),
        ("A shield-family.", format!("`shield family`, {inside}")),
        ("The ttl ends.", format!("`TTL`, {inside}")),
    ] {
        let why = format!("`feed.price`: its words hold {held}");
        assert_eq!(found(text, "At the ask"), [why.as_str()]);
        assert_eq!(found(plain, text), [why]);
    }
    let count = "`feed.kept` | int | 14 | 3–90 | HOT | R";
    for (label, unit) in [("One arm", "bars"), ("Bars kept", "arm")] {
        let words = entry(&[("label", json!(label)), ("unit", json!(unit))]);
        let words = file(json!({ "feed.kept": words }));
        let why = format!("`feed.kept`: its words hold `arm`, {inside}");
        assert_eq!(refused(&[count], &words, &["feed.kept"]), [why]);
    }
    let labels = json!({ "DEGRADED": "A rung.", "DRY RUN ONLY": "feed.late_s", "HALTED": "It." });
    assert_eq!(
        refused(&[ONE], &file_with(&json!({}), &labels), &[]),
        [
            format!("the label `DEGRADED`: its words hold `rung`, {inside}"),
            "the label `DRY RUN ONLY`: its words hold the id `feed.late_s`".to_owned(),
        ]
    );
}

/// A name that is added there is added here.
#[test]
fn the_names_from_the_inside_are_those_of_18() {
    let of_18: Vec<_> = OF_18.split_whitespace().collect();
    let list = words::INSIDE.join(", ");
    let list = format!("from the inside of the product ({list})");
    assert!(of_18.join(" ").contains(&list), "{list}");
}

#[test]
fn t_cfg_001_a_fixed_label_without_its_sentence_stops_the_build() {
    let modes = "## 6. UI labels (R)\n\nText with `NOTHING`.\n\n\
                 | State | Pill | Badge |\n|---|---|---|\n\
                 | on | `🛡 AUTO: DRY` | `🔴 LIVE ····1605 — REAL` or `🧪 SIM` |\n\
                 | off | `PAPER` (blue) | `🧪 SIM` |\n\n## 7. More\n\n| `LATER` |\n";
    let labels = [
        "AUTO: DRY",
        "DEGRADED",
        "DRY RUN ONLY",
        "HALTED",
        "LIVE",
        "PAPER",
        "SIM",
    ];
    let mut whole = json!({});
    for label in labels {
        whole[label] = json!("It is so.");
    }
    let refused =
        |labels: &Value| refused_by("", modes, &file_with(&json!({}), labels), &with(&[]));
    assert_eq!(refused(&whole), [""; 0]);
    for label in labels {
        let mut lacking = whole.clone();
        lacking.as_object_mut().unwrap().remove(label);
        let mut empty = whole.clone();
        empty[label] = json!(" ");
        let mut strange = whole.clone();
        strange[label] = json!(1);
        for wrong in [lacking, empty, strange] {
            let why = format!("the label `{label}`: it has no sentence");
            assert_eq!(refused(&wrong), [why]);
        }
    }
    whole["LATER"] = json!("It is so.");
    let why = "the label `LATER`: it has a sentence, and 16 §6 has no such label";
    assert_eq!(refused(&whole), [why]);
}

#[test]
fn t_cfg_008_more_than_12_basic_settings_in_a_section_stop_the_build() {
    let ids: Vec<_> = (0..14).map(|number| format!("a.b{number:02}")).collect();
    let rows = ids
        .iter()
        .map(|id| format!("`{id}` | seconds | 1 | 0–9 | HOT | R"));
    let rows: Vec<_> = rows.collect();
    let found = |basic: usize| {
        let mut fields = json!({});
        for (at, id) in ids.iter().enumerate() {
            let level = if at < basic { "basic" } else { "advanced" };
            let label = format!("Number {at}");
            fields[id] = entry(&[("label", json!(label)), ("level", json!(level))]);
        }
        let rows: Vec<_> = rows.iter().map(String::as_str).collect();
        let ids: Vec<_> = ids.iter().map(String::as_str).collect();
        refused(&rows, &file(fields), &ids)
    };
    assert_eq!(found(12), [""; 0]);
    let why = "`Feeds`: 13 of its settings are basic, and more than 12 are too many";
    assert_eq!(found(13), [why]);
}

#[test]
fn a_words_file_of_another_shape_stops_the_build() {
    for (text, why) in [
        ("[]", "it is not one object"),
        ("{}", "it has no object `fields`"),
        ("{\n  \"fields\": {}\n}", "it has no object `labels`"),
        (
            "{\n  \"fields\": {},\n  \"labels\": {},\n  \"other\": {}\n}",
            "nobody reads its key `other`",
        ),
    ] {
        let found = refused(&[], text, &[]);
        assert_eq!(found, [format!("content/config/words.json: {why}")]);
    }
    assert!(refused(&[], "{", &[])[0].contains("EOF while parsing"));
}

#[test]
fn a_part_in_braces_that_stands_for_nothing_is_refused() {
    let why = wrong("`alerts.recipients.{channel}` | int | 1 | 1–5 | HOT | REQ-ALR-008");
    let known = "{instrument}, {venue}, {shield}, {side}, {bucket}, {lane}, {scanner}";
    assert_eq!(
        why,
        format!("Field id: `{{channel}}` stands for nothing; known are {known}")
    );
    let why = wrong("`a.{venue.b` | int | 1 | 1–5 | HOT | R");
    let start = "Field id: `{venue` stands for nothing";
    assert!(why.starts_with(start), "{why}");
}

/// An item without a default has no such setting, so a slip of the pen would take one away.
#[test]
fn a_default_that_names_no_item_or_leaves_one_out_is_refused() {
    for (default, why) in [
        (
            "3000 (IBRK), 5000 (tastytrade)",
            "`3000 (IBRK)` names none of ibkr, tastytrade",
        ),
        ("3000 (IBKR), 5000", "`5000` names none of ibkr, tastytrade"),
        (
            "3000 (IBKR), 5000 (IBKR)",
            "`3000 (IBKR), 5000 (IBKR)` has not one default for `ibkr`",
        ),
        (
            "3000 (IBKR)",
            "`3000 (IBKR)` has not one default for `tastytrade`",
        ),
        ("1 / 2 / 3", "`1 / 2 / 3` names none of ibkr, tastytrade"),
        ("1 / 2 (at night)", "`2 (at night)` cannot be read"),
    ] {
        let row = format!("`venue.{{venue}}.wait_ms` | int | {default} | 1–9000 | HOT | R");
        assert_eq!(wrong(&row), format!("Default: {why}"));
    }
}

/// The steps of a tick grid come from `content/instruments`, where `TickGrid` refuses steps that do
/// not rise. No table of 18 holds them, and no list gets past this reader.
#[test]
fn a_list_and_every_other_row_that_a_person_has_to_read_are_refused() {
    let grid = "`instrument.{instrument}.tick_grid` | list | per seed | ascending tiers | RESTART";
    assert_eq!(wrong(&format!("{grid} | R")), "Type: `list` cannot be read");
    for (cells, column, cell) in [
        ("int | per seed | 1–5 | HOT", "Default", "per seed"),
        (
            "ms | open (§Open figures) | > 0 | HOT",
            "Default",
            "open (§Open figures)",
        ),
        ("money or unset | open | 1–5 | HOT", "Default", "open"),
        ("int | unset | 1–5 | HOT", "Default", "unset"),
        ("seconds | 1.5 | 1–5 | HOT", "Default", "1.5"),
        ("pct | 1,5 | 1–5 | HOT", "Default", "1,5"),
        ("bool | yes | — | HOT", "Default", "yes"),
        ("time | 24:00 | read in `a.zone` | HOT", "Default", "24:00"),
        ("time | 17:30 | — | HOT", "Bounds", "—"),
        ("int | 3 | — | HOT", "Bounds", "—"),
        ("int | 3 | 5–1 | HOT", "Bounds", "5–1"),
        // A price above zero has no least value that a person wrote.
        ("px | 3 | > 0 | HOT", "Bounds", "> 0"),
        ("enum | mid | one of two | HOT", "Bounds", "one of two"),
        ("int | 3 | 1–5 | SOON", "Activation", "SOON"),
        ("int | 3 | 1–5 | ", "Activation", ""),
    ] {
        let found = wrong(&format!("`a.b` | {cells} | R"));
        assert_eq!(found, format!("{column}: `{cell}` cannot be read"));
    }
    for (kind, default, bounds) in [
        ("int", "6", "1–5"),
        ("int", "0", "≥ 1"),
        ("enum", "low", "mid/high"),
    ] {
        let found = wrong(&format!("`a.b` | {kind} | {default} | {bounds} | HOT | R"));
        assert_eq!(found, format!("Default: `{default}` is outside `{bounds}`"));
    }
    // The default of every item is looked at, and not only that of the first one.
    for (default, id) in [
        ("0.20 / 6", "shield.{shield}.stop_pct"),
        ("6 / 0.20", "shield.{shield}.stop_pct"),
        ("SPX 1, SPY 2, QQQ 3, VIX 6", "a.{instrument}.place_pct"),
        ("1 (IBKR), 6 (tastytrade)", "venue.{venue}.part_pct"),
    ] {
        let row = format!("`{id}` | pct | {default} | 0–5 | HOT | R");
        assert_eq!(
            wrong(&row),
            format!("Default: `{default}` is outside `0–5`")
        );
    }
}

/// Such a remark can turn the meaning of the cell around: "0 = off" is a value that the bounds do
/// not have.
#[test]
fn a_remark_in_a_cell_is_refused_until_the_task_that_brings_the_setting_names_it() {
    const BOUNDS: [&str; 10] = [
        "seconds | 15 | 5–60, 0 = off",
        "seconds | 15 | 5–60; 0 turns it off",
        "seconds | 15 | 5–60 (at night 0)",
        "seconds | 15 | 5–60: an estimate",
        "seconds | 15 | ≥ 5; 0 is off",
        "seconds | 15 | > 0; set by a measurement",
        "bool | true | SPX only",
        "enum | mid | natural/mid: the VIX has no such field",
        "enum | mid | natural/mid, never both",
        "time | 17:30 | read in `a.zone`; 00:00 is never",
    ];
    for cells in BOUNDS {
        let cell = cells.rsplit(" | ").next().unwrap();
        let found = wrong(&format!("`a.b` | {cells} | HOT | R"));
        assert_eq!(found, format!("Bounds: `{cell}` cannot be read"));
    }
    for default in ["15 (30 at night)", "15; 30 at night", "15, 30 at night"] {
        let found = wrong(&format!("`a.b` | seconds | {default} | 5–60 | HOT | R"));
        assert_eq!(found, format!("Default: `{default}` cannot be read"));
    }

    let row = ONE.replace("5–60", "5–60, 0 = off");
    let words = file(json!({ "feed.late_s": entry(&[]) }));
    let found = |remarks| {
        let build = Build {
            remarks,
            ..with(&["feed.late_s"])
        };
        refused_by(&tables(&[&row]), "", &words, &build)
    };
    assert_eq!(found(&[("feed.late_s", ", 0 = off")]), [""; 0]);
    let why = "`feed.late_s`: docs/spec/interface/18-config-manifest.md:7, Bounds: \
               `5–60, 0 = off` cannot be read";
    // The remark belongs to its setting and is known word for word.
    let others = [("feed.down_s", ", 0 = off"), ("feed.late_s", ", 0 = on")];
    assert_eq!(found(&others), [why]);
    assert_eq!(found(&[]), [why]);

    // Behind a type a remark says what the number counts from.
    let row = ONE.replace("| seconds", "| seconds before the close");
    let found = |remarks| {
        let build = Build {
            remarks,
            ..with(&["feed.late_s"])
        };
        refused_by(&tables(&[&row]), "", &words, &build)
    };
    assert_eq!(found(&[("feed.late_s", " before the close")]), [""; 0]);
    let why = "`feed.late_s`: docs/spec/interface/18-config-manifest.md:7, Type: \
               `seconds before the close` cannot be read";
    assert_eq!(found(&[]), [why]);
}

/// Without this a row would vanish, and its setting would be the one of another row.
#[test]
fn a_line_of_a_table_that_is_no_row_is_refused_with_its_place() {
    let words = file(json!({ "feed.late_s": entry(&[]) }));
    for line in [
        "`feed.late_s` | seconds | 30",
        "`feed.late_s` | seconds | 15 | 5–60 | HOT | x | REQ-MD-002",
        "feed.late_s | seconds | 15 | 5–60 | HOT | REQ-MD-002",
        "`feed.late_s`, `feed.down_s` | seconds | 15 | 5–60 | HOT | REQ-MD-002",
        "Field id | Type | Bounds | Default | Activation | Req",
    ] {
        let why = format!(
            "docs/spec/interface/18-config-manifest.md:8: `| {line} |` is no row of settings"
        );
        assert_eq!(refused(&[ONE, line], &words, &["feed.late_s"]), [why]);
    }
    let twice = ONE.replace("5–60", "5–600");
    let found = refused(&[ONE, &twice], &words, &["feed.late_s"]);
    assert_eq!(found[0], "`feed.late_s` stands 2 times in the tables of 18");
}

/// Each of these would let a value of the owner go without a word.
#[test]
fn a_renaming_that_does_not_lead_from_each_old_id_to_its_one_setting_is_refused() {
    let words = file(json!({ "feed.late_s": entry(&[]) }));
    let found = |renamed| {
        let build = Build {
            renamed,
            ..with(&["feed.late_s"])
        };
        refused_by(&tables(&[ONE]), "", &words, &build)
    };
    const LATE: &str = "feed.late_s";
    assert_eq!(found(&[("a", LATE)]), [""; 0]);
    assert_eq!(found(&[("a", "b"), ("b", "c"), ("c", LATE)]), [""; 0]);
    assert_eq!(found(&[("c", LATE), ("b", "c"), ("a", "b")]), [""; 0]);
    let line = |old: &str, new: &str, why: &str| format!("`{old}` renamed to `{new}`: {why}");
    let nowhere = "the new id leads to no setting of this build";
    let same = "another line has the same old id or the same new one";
    assert_eq!(
        found(&[("a", "b"), ("b", "a")]),
        [line("a", "b", nowhere), line("b", "a", nowhere)]
    );
    assert_eq!(found(&[("a", "a")]), [line("a", "a", nowhere)]);
    assert_eq!(found(&[("a", "b")]), [line("a", "b", nowhere)]);
    assert_eq!(
        found(&[("a", LATE), ("a", "b"), ("b", LATE)])[0],
        line("a", "b", same)
    );
    assert_eq!(found(&[("a", LATE), ("b", LATE)]), [line("b", LATE, same)]);
    let is_there = "the old id is a setting of this build";
    assert_eq!(
        found(&[(LATE, "a"), ("a", LATE)]),
        [line(LATE, "a", is_there)]
    );
    let each = "the engine has no form yet for a renamed setting of each item";
    let (old, new) = ("venue.{venue}.a", "venue.{venue}.b");
    assert_eq!(found(&[(old, new)]), [line(old, new, each)]);
}

#[test]
fn every_form_of_18_is_read_as_it_is_meant() {
    use table::Value::{Flag, Number, Text, Time};
    let rows = table::rows(OF_18).unwrap();
    // The settings of this build bring theirs. That of `lane.{lane}.vog.bypass` is the whole cell.
    let mut remarks = BUILD.remarks.to_vec();
    remarks.extend([
        (
            "wealth.projection_min_trades",
            "; with fewer closed trades the Wealth page shows \"not enough trades\"",
        ),
        (
            "recorder.sample_ms",
            "; the shipped value is set from a measurement in the first live-data milestone \
             (ADR-0027)",
        ),
    ]);
    let read = |id: &str| {
        let row = rows.iter().find(|row| row.id == id).unwrap();
        row.read(&remarks)
            .unwrap_or_else(|why| panic!("{id}: {why}"))
    };
    let whole = |number: i64| Number(number * 1_000_000);
    let bounds = |min: i64, max: i64| Some((min * 1_000_000, Some(max * 1_000_000)));

    let quote = read("md.exec_quote_max_age_ms");
    assert_eq!((quote.kind, quote.bounds), (Kind::Ms, bounds(250, 15_000)));
    assert_eq!(quote.default, Shipped::One(whole(2000)));
    let hours = read("owner.session_hours");
    assert_eq!((hours.kind, hours.bounds), (Kind::Int, bounds(1, 24)));
    let stop = read("shield.{shield}.hard_stop_pct");
    let each = vec![("rapid", Number(200_000)), ("day", Number(600_000))];
    assert_eq!(stop.default, Shipped::PerItem(each));
    assert_eq!(stop.bounds, Some((10_000, Some(990_000))));
    let custom = read("shield.{shield}.max_hold_custom_pct");
    assert_eq!(custom.bounds, bounds(-1, 1));
    let wait = read("venue.{venue}.ack_timeout_ms");
    let each = vec![("ibkr", whole(3000)), ("tastytrade", whole(5000))];
    assert_eq!(wait.default, Shipped::PerItem(each));
    let place = read("instrument.{instrument}.display_order");
    let each = [("SPX", 1), ("SPY", 2), ("QQQ", 3), ("VIX", 4)];
    let each = each.map(|(item, place)| (item, whole(place))).into();
    assert_eq!(place.default, Shipped::PerItem(each));
    let off = read("risk.max_daily_loss_account");
    assert_eq!(
        (off.kind, off.default),
        (Kind::Money, Shipped::One(whole(0)))
    );
    // The least amount above zero is one cent.
    let cap = read("risk.capital_cap");
    assert_eq!((cap.kind, cap.bounds), (Kind::Money, Some((10_000, None))));
    assert_eq!(cap.default, Shipped::Unset);
    let age = read("venue.{venue}.account_summary_max_age_s");
    let each = vec![("ibkr", whole(200)), ("tastytrade", whole(30))];
    assert_eq!(age.default, Shipped::PerItem(each));
    assert_eq!(read("risk.intent_ttl_ms").bounds, Some((1_000_000, None)));
    assert_eq!(
        read("wealth.projection_min_trades").bounds,
        Some((1_000_000, None))
    );
    assert_eq!(
        read("instrument.{instrument}.default_target_pct").default,
        Shipped::Unset
    );
    let hold = read("shield.{shield}.max_hold_action");
    let values = ["market_sell", "breakeven_plus", "custom_pct"].map(str::to_owned);
    assert_eq!(hold.kind, Kind::Enum(values.into()));
    assert_eq!(hold.default, Shipped::One(Text("market_sell".to_owned())));
    let daily = read("backups.daily_time");
    assert_eq!(daily.kind, Kind::Time("owner.timezone".to_owned()));
    assert_eq!(daily.default, Shipped::One(Time(17 * 60 + 30)));
    assert_eq!(
        read("recorder.sample_ms").default,
        Shipped::One(whole(1000))
    );
    assert_eq!(
        read("lane.{lane}.vog.bypass").default,
        Shipped::One(Flag(false))
    );

    for (id, scope, activation) in [
        (
            "instrument.{instrument}.strike_window",
            "Instrument",
            "NextFlat",
        ),
        ("lane.{lane}.vog.min_bars", "Strategy", "Hot"),
        ("scanner.{scanner}.cooldown_seconds", "Scanner", "Hot"),
        ("venue.{venue}.enabled", "Venue", "Restart"),
        ("venue.ibkr.client_id_base", "Venue", "Restart"),
        ("venue.reconcile_interval_s", "Global", "Hot"),
        ("shield.{shield}.hard_stop_pct", "Global", "NextTrade"),
    ] {
        let read = read(id);
        assert_eq!((read.scope, read.activation), (scope, activation), "{id}");
    }
}

#[test]
fn a_setting_belongs_to_the_heading_above_its_table() {
    let rows = table::rows(OF_18).unwrap();
    for (id, section) in [
        ("backups.keep", "Updates & Backups"),
        ("owner.session_hours", "Owner Profile"),
        ("market.feed_down_s", "Instruments"),
        ("shield.{shield}.hard_stop_pct", "Shields"),
    ] {
        let row = rows.iter().find(|row| row.id == id).unwrap();
        assert_eq!(row.section, section);
    }
}

/// `cargo fmt` finds nothing to change in the manifest that has every row of 18 that is read.
#[test]
fn the_generated_code_stands_as_the_formatter_leaves_it() {
    let long = "A sentence with \"quotes\" that goes on for more than the hundred columns that a \
                line of the code may have, so that it is broken off and goes on in the next line.";
    let mut settings = Vec::new();
    for row in table::rows(OF_18).unwrap() {
        let Ok(meaning) = row.read(&[]) else {
            continue;
        };
        let words = Words {
            label: "A name".to_owned(),
            help: long.to_owned(),
            level: "Basic",
            ui_widget: "Number",
            shown: Some(("seconds".to_owned(), 1_000)),
            choices: match &meaning.kind {
                Kind::Enum(values) => values.iter().map(|_| long.to_owned()).collect(),
                _ => Vec::new(),
            },
        };
        settings.push(Setting {
            row,
            meaning,
            words,
        });
    }
    assert!(settings.len() > 70, "{}", settings.len());
    let labels = ["DRY RUN ONLY", "SIM"].map(|label| (label.to_owned(), long.to_owned()));
    let renamed = [("a.b", "a.c"), ("a.c", "a.long_name"), ("d.e", "d.other")];
    let code = [
        rust::manifest(&settings),
        rust::labels(&labels),
        rust::renamed(&renamed[..1]),
        rust::renamed(&renamed).replace("RENAMED", "MORE"),
        rust::renamed(&[]).replace("RENAMED", "NONE"),
    ];
    let code = code.join("\n");
    let mut rustfmt = Command::new("rustfmt");
    rustfmt.args(["--edition", "2024", "--emit", "stdout"]);
    rustfmt.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut started = rustfmt.spawn().unwrap();
    let mut stdin = started.stdin.take().unwrap();
    stdin.write_all(code.as_bytes()).unwrap();
    drop(stdin);
    let ended = started.wait_with_output().unwrap();
    assert!(ended.status.success());
    assert_eq!(String::from_utf8(ended.stdout).unwrap(), code);
}

#[test]
fn the_reference_page_shows_each_value_as_the_owner_sees_it() {
    let rows = [
        "`a.wait_ms` | ms | 2000 | 250–15,000 | HOT | R-1",
        "`a.share` | pct | 0.20 | ≥ 0.05 | NEXT_TRADE | R-2",
        "`a.on` | bool | true | — | NEXT_FLAT | R-3",
        "`a.price` | enum | mid | natural/mid | RESTART | R-4",
        "`a.daily` | time | 17:05 | read in `a.zone` | HOT | R-5",
        "`venue.{venue}.on` | bool | false / true | — | HOT | R-6",
        "`a.cap` | money or unset | unset | 1–5 | HOT | R-7",
        "`a.once_ms` | ms | 1000 | > 0 | HOT | R-8",
    ];
    let words =
        |unit: &str, factor: &str| entry(&[("unit", json!(unit)), ("factor", json!(factor))]);
    let of_type = |widget: &str| {
        let none = Value::Null;
        let widget = json!(widget);
        entry(&[
            ("ui_widget", widget),
            ("unit", none.clone()),
            ("factor", none),
        ])
    };
    let mut price = of_type("select");
    price["choices"] = json!({ "natural": "At the ask", "mid": "In the middle" });
    let mut words = json!({
        "a.wait_ms": words("seconds", "0.001"), "a.share": words("%", "100"),
        "a.on": of_type("toggle"), "a.price": price, "a.daily": of_type("time"),
        "venue.{venue}.on": of_type("toggle"), "a.cap": words("USD", "1"),
        "a.once_ms": words("seconds", "0.001"),
    });
    let spec = tables(&rows);
    let rows = table::rows(&spec).unwrap();
    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    for (number, id) in ids.iter().enumerate() {
        words[id]["label"] = json!(format!("Name {number}"));
    }
    let manifest = manifest(&spec, "", &file(words), &with(&ids));
    let manifest = manifest.unwrap_or_else(|found| panic!("{found:?}"));
    let page = page::write(&manifest.settings);
    let (head, lines) = page.split_once("|---|---|---|---|---|---|---|\n").unwrap();
    assert!(head.starts_with("# The settings\n\nGenerated by `cargo xtask gen-config`."));
    assert!(head.contains("\n## Feeds\n\n| Setting |"));
    let expected = [
        "2 seconds | 0.25 to 15 seconds | At once | `a.wait_ms` | R-1",
        "20 % | 5 % or more | For new trades | `a.share` | R-2",
        "on | on or off | When nothing is open | `a.on` | R-3",
        "In the middle | At the ask, In the middle | At the next start | `a.price` | R-4",
        "17:05 | a time of day in the zone of `a.zone` | At once | `a.daily` | R-5",
        "ibkr: off, tastytrade: on | on or off | At once | `venue.{venue}.on` | R-6",
        "not set | 1 to 5 USD | At once | `a.cap` | R-7",
        "1 second | 0.001 seconds or more | At once | `a.once_ms` | R-8",
    ];
    let expected = expected.iter().enumerate();
    let expected = expected.map(|(at, line)| format!("| Name {at} | It is late. | {line} |\n"));
    assert_eq!(lines, expected.collect::<String>());
}

/// Both sides are looked at: a table or a text that changes without the generated files, and a
/// generated file that somebody edits.
#[test]
fn t_cfg_001_a_generated_file_that_differs_from_its_sources_is_named() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let copy = Temp::new("settings");
    for path in [SPEC, MODES, WORDS] {
        let to = copy.0.join(path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(root.join(path), to).unwrap();
    }
    let generated = ["crates/core/src/config/manifest.rs", "docs/settings.md"];
    fs::create_dir_all(copy.0.join("crates/core/src/config")).unwrap();
    write(&copy.0).unwrap();
    assert_eq!(check(&copy.0), Ok(()));
    let of_the_copy = |path: &str| fs::read_to_string(copy.0.join(path)).unwrap();
    let line = |path: &str| format!("{path} is not what `cargo xtask gen-config` writes");
    for path in generated {
        let text = of_the_copy(path);
        fs::write(copy.0.join(path), text.clone() + " ").unwrap();
        assert_eq!(check(&copy.0), Err(failure(&[line(path)])));
        fs::write(copy.0.join(path), text).unwrap();
    }
    let row = "| `market.feed_stale_s` | seconds | 15 | 5–60 | HOT |";
    for (path, old, new) in [
        (SPEC, row, row.replace("15", "20")),
        (SPEC, row, row.replace("5–60", "5–90")),
        (SPEC, row, row.replace("HOT", "NEXT_TRADE")),
        (
            WORDS,
            "Price feed is late after",
            "Price feed is slow after".to_owned(),
        ),
    ] {
        let text = of_the_copy(path);
        assert_eq!(text.matches(old).count(), 1);
        fs::write(copy.0.join(path), text.replace(old, &new)).unwrap();
        assert_eq!(check(&copy.0), Err(failure(&generated.map(line))), "{new}");
        fs::write(copy.0.join(path), text).unwrap();
    }
    assert_eq!(check(&copy.0), Ok(()));
}

/// The code for these rows, without words.
fn code(rows: &[&str]) -> Result<String, String> {
    let spec = tables(rows);
    let settings = table::rows(&spec).unwrap().into_iter().map(|row| Setting {
        row,
        meaning: row.read(&[]).unwrap(),
        words: Words {
            label: String::new(),
            help: String::new(),
            level: "Basic",
            ui_widget: "Number",
            shown: None,
            choices: Vec::new(),
        },
    });
    rust::write(&Manifest {
        settings: settings.collect(),
        labels: Vec::new(),
        renamed: &[],
    })
}

#[test]
fn a_setting_that_the_engine_cannot_hold_yet_is_refused() {
    for (id, rest) in [
        ("a.b", "px | 1 | 0–5 | HOT | R"),
        ("a.b", "int | 0 | −1–5 | HOT | R"),
        ("venue.{venue}.wait_s", "seconds | 5 | 1–9 | HOT | R"),
        ("venue.{venue}.wait_ms", "ms | 5 / 6 | 1–9 | HOT | R"),
        ("shield.{shield}.wait_s", "seconds | 5 / 6 | 1–9 | HOT | R"),
        ("a.b", "seconds or unset | unset | 1–9 | HOT | R"),
        ("lane.{lane}.b", "money or unset | unset | 1–9 | HOT | R"),
    ] {
        let why = code(&[&format!("`{id}` | {rest}")]).unwrap_err();
        let expected = "the code has no form yet in which the engine reads such a setting";
        assert_eq!(why, format!("`{id}`: {expected}"));
    }
}

#[test]
fn each_form_has_its_type_and_its_reader() {
    for (id, rest, form) in [
        ("a.b", "bool | true | —", ("bool", "flag")),
        ("a.b", "money | 1 | 0–5", ("Money", "amount")),
        (
            "a.b",
            "money or unset | unset | 1–5",
            ("Option<Money>", "amount_or_unset"),
        ),
        (
            "venue.{venue}.b",
            "seconds | 5 (tastytrade), 6 (IBKR) | 1–9",
            ("[(VenueId, Duration); 2]", "seconds_by_venue"),
        ),
    ] {
        let code = code(&[&format!("`{id}` | {rest} | HOT | R")]).unwrap();
        let name = if id == "a.b" { "a_b" } else { "venue_b" };
        let (rust_type, reader) = form;
        assert!(code.contains(&format!("    pub {name}: {rust_type},\n")));
        let line = format!("            {name}: {reader}(values, \"{id}\")?,\n");
        assert!(code.contains(&line), "{line}{code}");
    }
}

/// Only definitions have settings of the types minutes and px so far.
#[test]
fn the_shipped_value_of_a_setting_of_a_definition_is_a_constant() {
    for (rest, constant) in [
        ("int | 8 | 0–50", "u32 = 8"),
        (
            "seconds | 300 | 30–3600",
            "Duration = Duration::from_secs(300)",
        ),
        ("pct | 0.30 | 0.05–0.70", "Pct = Pct::from_micros(300_000)"),
        ("minutes | 10 | 1–60", "Duration = Duration::from_secs(600)"),
        ("px | 2.50 | 0.05–100", "Px = Px::from_micros(2_500_000)"),
        ("bool | false | —", "bool = false"),
    ] {
        let code = code(&[&format!("`lane.{{lane}}.gate.wait` | {rest} | HOT | R")]).unwrap();
        let line = format!("pub const LANE_GATE_WAIT: {constant};\n");
        assert!(code.contains(&line), "{rest}: {code}");
        // No version of the configuration holds it.
        assert!(!code.contains("(values, "), "{rest}");
    }
}

/// 18 §Activation: their value in force is the state of the ModeController.
#[test]
fn a_field_of_the_mode_has_its_entry_and_no_value_that_the_engine_reads_from_a_version() {
    let of_18 = table::rows(OF_18).unwrap();
    for id in rust::MODE_FIELDS {
        assert!(of_18.iter().any(|row| row.id == id), "{id}");
        let code = code(&[ONE, &format!("`{id}` | bool | false | — | HOT | R")]).unwrap();
        assert!(code.contains(&format!("        id: {id:?},\n")), "{id}");
        let (_, settings) = code.split_once("pub struct Settings {").unwrap();
        assert!(settings.contains("feed_late_s: seconds(values, \"feed.late_s\")?"));
        assert!(!settings.contains("mode"), "{id}");
    }
}
