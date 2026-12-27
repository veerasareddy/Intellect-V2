//! Two laws that neither the compiler nor a test sees. Each golden vector says where its expected
//! values come from, and never from the older product (REQ-TEST-003). And one concept has one
//! implementation (06 L14).

use crate::arch::durable_command::{outside_tests, sources};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const GOLDEN: &str = "testdata/golden";

/// A concept of 06 L14, and how a second implementation of it would be called. The lint sees names
/// alone; one that hides behind another name is for the review to find.
struct Concept {
    what: &'static str,
    /// The module that implements it, without the ending of its file.
    home: &'static str,
    /// Such a name has all the words of at least one of these.
    names: &'static [&'static str],
    /// What else may stand in such a name. With any other word it is the name of something else:
    /// `ema_cross` is a condition, and `entry_vwap` a price that was paid.
    beside: &'static [&'static str],
    /// Whether a function counts. One that gives out a reason is no second list of them.
    functions: bool,
}

const CONCEPTS: [Concept; 4] = [
    Concept {
        what: "an indicator",
        home: "crates/market/src/indicators",
        names: &[
            "ema",
            "sma",
            "wma",
            "hma",
            "hull",
            "wilder",
            "average",
            // An average by another word. `mean` and `avg` alone are honest names of a statistic.
            "moving mean",
            "moving avg",
            "rolling mean",
            "rolling avg",
            "heikin ashi",
            "moxy",
            "macd",
            "macd signal",
            "rsi",
            "adx",
            "plus di",
            "minus di",
            "atr",
            "true range",
            "stochastic",
            "stochastic k",
            "stochastic d",
            "vwap",
            "relative volume",
            "roc",
            "opening high",
            "opening low",
        ],
        beside: &[
            "calc",
            "calculate",
            "close",
            "compute",
            "exponential",
            "line",
            "moving",
            "next",
            "open",
            "range",
            "rolling",
            "simple",
            "state",
            "update",
            "value",
            "volume",
            "weighted",
        ],
        functions: true,
    },
    Concept {
        what: "the tick grid",
        home: "crates/core/src/contract",
        names: &[
            "tick grid",
            "tick size",
            "tick tier",
            "tick round",
            "floor to tick",
            "ceil to tick",
            "nearest to tick",
            "snap",
        ],
        beside: &["down", "grid", "price", "tick", "to", "up"],
        functions: true,
    },
    Concept {
        what: "the reason codes",
        home: "crates/core/src/reason",
        names: &["reason"],
        beside: &["code", "codes"],
        functions: false,
    },
    Concept {
        what: "the terminal states of an order",
        home: "crates/trading/src/account/orders",
        names: &["terminal", "has ended"],
        beside: &["is", "order", "state", "states"],
        functions: true,
    },
];

pub fn check(root: &Path) -> Result<(), String> {
    let mut found = without_a_source(&root.join(GOLDEN))?;
    found.extend(second_implementations(root)?);
    if found.is_empty() {
        println!("xtask: the golden files and the one implementation of each concept passed");
        return Ok(());
    }
    let (list, count) = (found.join("\n"), found.len());
    Err(format!(
        "{list}\nxtask: the check of the golden files and the concepts failed: violations found: \
         {count}"
    ))
}

pub fn unreadable(path: &Path, error: &std::io::Error) -> String {
    format!("xtask: {} could not be read: {error}", path.display())
}

/// Every file of the folder is judged, also one in a shape that nobody expects here.
fn without_a_source(folder: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| unreadable(folder, &error))? {
        let path = entry.map_err(|error| unreadable(folder, &error))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // Such a file is one of the system.
        if name.starts_with('.') {
            continue;
        }
        let vectors = if path.extension().is_some_and(|ending| ending == "json") {
            let text = fs::read_to_string(&path).map_err(|error| unreadable(&path, &error))?;
            serde_json::from_str(&text).map_err(|error| error.to_string())
        } else {
            Err("a golden file is a JSON file".to_owned())
        };
        let wrong = vectors.and_then(|file| judge(&file));
        let wrong = wrong.unwrap_or_else(|error| vec![error]);
        found.extend(wrong.iter().map(|it| format!("{GOLDEN}/{name}: {it}")));
    }
    Ok(found)
}

/// Beside the text `about`, a golden file has lists of vectors and nothing else.
fn judge(file: &Map<String, Value>) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for (key, list) in file.iter().filter(|(key, _)| *key != "about") {
        let list = list.as_array();
        let list = list.ok_or_else(|| format!("\"{key}\" is no list of vectors"))?;
        for vector in list {
            let provenance = vector.get("provenance").unwrap_or(&Value::Null);
            let what = if !says_a_source(provenance) {
                "does not say where its values come from: `definition` with the steps `by_hand`, \
                 or `reference` with its `version` (REQ-TEST-003)"
            } else if texts(provenance).into_iter().any(names_the_older_product) {
                "has the older product as its source (ADR-0026)"
            } else {
                continue;
            };
            let name = vector.get("name").unwrap_or(&Value::Null);
            found.push(format!("{name} {what}"));
        }
    }
    Ok(found)
}

fn says_a_source(provenance: &Value) -> bool {
    let says = |key: &str| {
        let texts = provenance.get(key).map(texts).unwrap_or_default();
        !texts.is_empty() && texts.iter().all(|text| !text.trim().is_empty())
    };
    says("definition") && says("by_hand") || says("reference") && says("version")
}

fn texts(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text],
        Value::Array(list) => list.iter().flat_map(texts).collect(),
        Value::Object(fields) => fields.values().flat_map(texts).collect(),
        _ => Vec::new(),
    }
}

fn names_the_older_product(text: &str) -> bool {
    let text = text.to_lowercase();
    let mut words = text.split(|letter: char| !letter.is_alphanumeric());
    text.contains("finlab") || words.any(|word| ["v1", "intellectv1"].contains(&word))
}

struct Definition {
    /// Without its ending, so that a module and its folder have one path.
    file: PathBuf,
    kind: String,
    name: String,
}

fn second_implementations(root: &Path) -> Result<Vec<String>, String> {
    let mut defined = Vec::new();
    for folder in ["crates", "desktop"] {
        let folder = root.join(folder);
        for path in sources(&folder).map_err(|error| unreadable(&folder, &error))? {
            let file = path.strip_prefix(root).unwrap_or(&path).with_extension("");
            // The types of the contract say what a screen gets and compute nothing.
            if file.iter().any(|part| part == "tests") || file.starts_with("crates/api/src/types") {
                continue;
            }
            let text = fs::read_to_string(&path).map_err(|error| unreadable(&path, &error))?;
            for (kind, name) in outside_tests(&text).into_iter().filter_map(definition) {
                defined.push(Definition {
                    file: file.clone(),
                    kind: kind.to_owned(),
                    name: name.to_owned(),
                });
            }
        }
    }
    Ok(CONCEPTS
        .iter()
        .flat_map(|concept| concept.outside_its_home(&defined))
        .collect())
}

/// The kind and the name of what a line defines.
fn definition(line: &str) -> Option<(&str, &str)> {
    const KINDS: [&str; 9] = [
        "fn",
        "struct",
        "enum",
        "union",
        "trait",
        "type",
        "const",
        "static",
        "macro_rules",
    ];
    if line.trim_start().starts_with("//") {
        return None;
    }
    let words = line.split(|letter: char| !letter.is_alphanumeric() && letter != '_');
    let words = words.filter(|word| !word.is_empty());
    let mut words = words.skip_while(|word| ["pub", "crate", "super", "async"].contains(word));
    let kind = words.next().filter(|word| KINDS.contains(word))?;
    match words.next()? {
        // Of a `const fn`.
        "fn" => Some(("fn", words.next()?)),
        name => Some((kind, name)),
    }
}

impl Concept {
    fn outside_its_home(&self, defined: &[Definition]) -> Vec<String> {
        let mut found = Vec::new();
        for Definition { file, kind, name } in defined {
            if (kind == "fn" && !self.functions)
                || !self.is_named(&words(name))
                || file.starts_with(self.home)
            {
                continue;
            }
            // With the same strokes on every system.
            let file: Vec<_> = file.iter().map(|part| part.to_string_lossy()).collect();
            found.push(format!(
                "`{name}` in {}.rs looks like a second implementation of {}, whose place is {} \
                 (06 L14)",
                file.join("/"),
                self.what,
                self.home
            ));
        }
        found
    }

    /// `ema_signal` has the name of an average, and `signal` belongs to that of the MACD alone.
    fn is_named(&self, words: &[String]) -> bool {
        let has = |word: &str| words.iter().any(|it| it == word);
        let whole = self.names.iter().map(|name| name.split(' '));
        let own: Vec<&str> = whole.filter(|it| it.clone().all(has)).flatten().collect();
        let known = |word: &str| own.contains(&word) || self.beside.contains(&word);
        !own.is_empty() && words.iter().all(|word| known(word))
    }
}

/// `TickGrid`, `tick_grid` and `TICK_GRID` are the words tick and grid. A number says nothing.
fn words(name: &str) -> Vec<String> {
    let (mut words, mut word, mut small) = (Vec::new(), String::new(), false);
    for letter in name.chars() {
        if letter == '_' || (small && letter.is_uppercase()) {
            words.push(std::mem::take(&mut word));
        }
        if letter.is_alphabetic() {
            word.extend(letter.to_lowercase());
        }
        small = !letter.is_uppercase();
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Temp;
    use std::env;
    use std::fs;

    const BY_HAND: &str = r#"{"definition": "11 §5a", "by_hand": ["12.20 ÷ 3 = 4.066667"]}"#;

    /// A tree with these files, beside one sound vector and the folders of the code.
    fn checked(files: &[(&str, &str)]) -> Result<(), String> {
        let temp = Temp::new("golden");
        let sound = format!(r#"{{"about": "x", "vectors": [{{"provenance": {BY_HAND}}}]}}"#);
        let always = [
            ("testdata/golden/sound.json", sound.as_str()),
            ("crates/core/src/lib.rs", "pub mod contract;\n"),
            ("desktop/src/lib.rs", ""),
        ];
        for (path, text) in always.iter().chain(files) {
            let path = temp.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        check(&temp.0)
    }

    fn refused(files: &[(&str, &str)]) -> String {
        checked(files).unwrap_err()
    }

    #[test]
    fn t_test_003_and_t_a_011_the_tree_itself_is_in_order() {
        let folder = env::var_os("CARGO_MANIFEST_DIR").unwrap();
        assert_eq!(check(Path::new(&folder).parent().unwrap()), Ok(()));
        assert_eq!(checked(&[]), Ok(()));
    }

    fn vector(provenance: &str) -> Result<(), String> {
        let sound = format!(r#"{{"name": "sound", "provenance": {BY_HAND}}}"#);
        let judged = format!(r#"{{"name": "ema 3", "provenance": {provenance}}}"#);
        let text = format!(r#"{{"first": [{sound}], "second": [{sound}, {judged}]}}"#);
        checked(&[("testdata/golden/judged.json", &text)])
    }

    #[test]
    fn t_test_003_a_vector_says_where_its_values_come_from() {
        assert_eq!(vector(BY_HAND), Ok(()));
        let reference = r#"{"reference": "A published table of averages", "version": "2.1"}"#;
        assert_eq!(vector(reference), Ok(()));
        for provenance in [
            "null",
            "{}",
            r#""by hand""#,
            r#"{"definition": "11 §5a"}"#,
            r#"{"definition": "11 §5a", "by_hand": []}"#,
            r#"{"definition": "11 §5a", "by_hand": ["12.20 ÷ 3", " "]}"#,
            r#"{"definition": "", "by_hand": ["12.20 ÷ 3"]}"#,
            r#"{"by_hand": ["12.20 ÷ 3"]}"#,
            r#"{"definition": "11 §5a", "by_hand": 3}"#,
            r#"{"reference": "A published table"}"#,
            r#"{"definition": "11 §5a", "version": "2.1"}"#,
        ] {
            let message = vector(provenance).unwrap_err();
            let expected = "judged.json: \"ema 3\" does not say where its values come from";
            assert!(message.contains(expected), "{provenance}: {message}");
            assert!(message.contains("violations found: 1"), "{message}");
        }
    }

    #[test]
    fn t_test_003_the_older_product_is_no_source() {
        for source in [
            "V1",
            "the output of v1, captured",
            "Intellect-V1",
            "values of IntellectV1",
            "the INTELLECTv1 engine",
            "first line\nV1",
            "the FinLab engine",
        ] {
            let source = serde_json::to_string(source).unwrap();
            for provenance in [
                format!(r#"{{"reference": {source}, "version": "2.1"}}"#),
                format!(r#"{{"definition": "11 §5a", "by_hand": ["1 + 1", {source}]}}"#),
            ] {
                let message = vector(&provenance).unwrap_err();
                let expected = "\"ema 3\" has the older product as its source (ADR-0026)";
                assert!(message.contains(expected), "{provenance}: {message}");
            }
        }
        let other = r#"{"reference": "A table for CV10 and TV1x", "version": "1"}"#;
        assert_eq!(vector(other), Ok(()));
    }

    /// Whatever stands in the folder is judged, so nothing gets past in another shape.
    #[test]
    fn a_golden_file_of_another_shape_is_refused() {
        for (name, text) in [
            ("table.csv", "{}"),
            ("more/vectors.json", "{}"),
            ("text.json", "no JSON"),
            ("list.json", r#"[{"value": "4.066667"}]"#),
            ("object.json", r#"{"vectors": {"value": "4.066667"}}"#),
        ] {
            let message = refused(&[(&format!("testdata/golden/{name}"), text)]);
            let name = name.split('/').next().unwrap();
            let expected = format!("testdata/golden/{name}: ");
            assert!(message.contains(&expected), "{message}");
        }
        // Finder writes one into every folder that is looked at.
        assert_eq!(checked(&[("testdata/golden/.DS_Store", "x")]), Ok(()));
        let empty = Temp::new("empty");
        let message = check(&empty.0).unwrap_err();
        assert!(
            message.contains("testdata/golden could not be read"),
            "{message}"
        );
    }

    /// Whether the line may stand in this file.
    fn code(file: &str, line: &str) -> Result<(), String> {
        checked(&[(file, &format!("use x;\n\n{line}\n"))])
    }

    /// Those of the lines that may stand in this file.
    fn allowed<'a>(file: &str, lines: &[&'a str]) -> Vec<&'a str> {
        let mut lines = lines.to_vec();
        lines.retain(|line| code(file, line).is_ok());
        lines
    }

    const NOTHING: [&str; 0] = [];

    #[test]
    fn t_a_011_a_planted_second_average_fails() {
        const PLACE: &str = "crates/trading/src/signal.rs";
        let message = code(PLACE, "struct Average {").unwrap_err();
        for part in [
            "`Average` in crates/trading/src/signal.rs",
            "an indicator",
            "06 L14",
        ] {
            assert!(message.contains(part), "{message}");
        }
        let second = [
            "struct Average {",
            "pub struct Ema(i128);",
            "    pub(crate) fn ema(closes: &[Px], length: u32) -> Option<Px> {",
            "pub const fn ema21(closes: &[Px]) -> Px {",
            "fn exponential_moving_average(x: i128) -> i128 {",
            "pub(super) fn calc_sma_value() {",
            "async fn wilder() {",
            "trait MovingAverage {",
            "enum Hull {",
            "type Rsi = i128;",
            "static VWAP: i128 = 0;",
            "const MACD: i128 = 0;",
            "macro_rules! atr {",
            "fn heikin_ashi_close() {",
            "struct HeikinAshi {",
            "fn true_range() {",
            "fn relative_volume() {",
            "fn calculate_wma() {",
            "fn compute_hma() {",
            "fn update_adx() {",
            "fn next_roc() {",
            "union Stochastic {",
            "struct MoxyLine {",
            "fn heikin_ashi_open() {",
            "fn simple_average() {",
            "fn weighted_average() {",
            "fn average_true_range() {",
            "fn average_range() {",
            "fn average_volume() {",
            "fn moving_mean() {",
            "struct MovingAvg {",
            "fn rolling_mean() {",
            "fn rolling_avg() {",
            "struct RollingAverage {",
            "struct EmaState {",
            "struct SmaState {",
            "struct VwapState {",
            "fn macd_signal() {",
            "fn macd_signal_line() {",
            "fn stochastic_k() {",
            "fn stochastic_d() {",
            "struct PlusDi {",
            "fn minus_di() {",
            "fn opening_high() {",
            "fn opening_range_low() {",
        ];
        assert_eq!(allowed(PLACE, &second), NOTHING);
        let others = [
            // A condition reads the lines of the library.
            "fn ema_cross() {",
            "fn ema_signal() {",
            "fn moxy_momentum() {",
            "struct AtrExpansion;",
            // Statistics and the price that was paid have honest means.
            "fn mean() {",
            "fn avg() {",
            "fn average_price() {",
            "fn average_fill_price() {",
            "fn entry_vwap() {",
            // Parts of a name are not the name.
            "fn signal_state() {",
            "fn opening_price() {",
            "fn high_low() {",
            "struct Moving;",
            "    let ema = lines.newest();",
            "// fn ema() {",
            "/// struct Ema",
            "    side: fn(Ema) -> Px,",
        ];
        assert_eq!(allowed(PLACE, &others), others);
    }

    #[test]
    fn t_a_011_the_tick_grid_the_reasons_and_the_terminal_states_have_one_place_too() {
        const PLACE: &str = "crates/trading/src/risk.rs";
        for (line, concept) in [
            ("struct TickGrid;", "the tick grid"),
            ("struct Reason {", "the reason codes"),
            ("fn has_ended() {", "the terminal states of an order"),
        ] {
            let message = code(PLACE, line).unwrap_err();
            assert!(message.contains(concept), "{line}: {message}");
        }
        let second = [
            "struct TickGrid;",
            "const TICK_SIZE: i64 = 50_000;",
            "struct TickTier {",
            "fn round_price_to_tick() {",
            "fn snap_up() {",
            "fn snap_down() {",
            "fn snap_to_tick() {",
            "fn snap_to_grid() {",
            "fn round_to_tick() {",
            "fn floor_to_tick() {",
            "fn ceil_price_to_tick() {",
            "fn nearest_to_tick() {",
            "fn to_nearest_tick() {",
            "pub enum ReasonCode {",
            "static REASON_CODES: X = x;",
            "struct Reason {",
            "    const fn has_ended(&self) -> bool {",
            "fn order_has_ended() {",
            "    pub const fn is_terminal(self) -> bool {",
            "const TERMINAL_STATES: X = x;",
            "fn terminal_order_state() {",
        ];
        assert_eq!(allowed(PLACE, &second), NOTHING);
        let others = [
            // The clock of a loop, and a reason of the one list that is given out.
            "fn tick() {",
            "fn snapshot() {",
            "fn nearest_strike() {",
            "fn floor_to_strike() {",
            "const PRICE_OFF_TICK: X = x;",
            "pub fn reason(&self) -> Option<ReasonCode> {",
            "struct Refusal;",
            // What is said to a venue, and the codes that it gives, are lists of their own.
            "const ORDER_ENDED: X = x;",
            "const TERMINAL_CODES: X = x;",
        ];
        assert_eq!(allowed(PLACE, &others), others);
        // Beside the order machine is not in it.
        let ledger = code("crates/trading/src/account/ledger.rs", "fn has_ended() {");
        let place = "whose place is crates/trading/src/account/orders (06 L14)";
        assert!(ledger.unwrap_err().contains(place));
    }

    #[test]
    fn t_a_011_a_concept_may_stand_in_its_own_module_in_tests_and_in_the_contract() {
        const AVERAGE: &str = "struct Average;";
        for (file, line) in [
            ("crates/market/src/indicators.rs", AVERAGE),
            ("crates/market/src/indicators/average.rs", AVERAGE),
            ("crates/core/src/contract.rs", "struct TickGrid;"),
            ("crates/core/src/reason.rs", "struct Reason;"),
            ("crates/trading/src/account/orders.rs", "fn has_ended() {"),
            ("crates/trading/src/account/tests/a.rs", "fn has_ended() {"),
            ("crates/market/src/bars/tests.rs", AVERAGE),
            ("crates/runtime/tests/scenario/market.rs", AVERAGE),
            ("crates/api/src/types/market.rs", "struct HeikinAshi {"),
            (
                "crates/trading/src/signal.rs",
                "#[cfg(test)]\nmod tests {\nstruct Average;\n}",
            ),
        ] {
            assert_eq!(code(file, line), Ok(()), "{file}");
        }
        for file in [
            "crates/market/src/indicators_2.rs",
            "crates/market/src/bars.rs",
            "crates/core/src/reason.rs",
            "crates/api/src/ops/market.rs",
            "desktop/src/tests_2.rs",
        ] {
            let message = code(file, AVERAGE).unwrap_err();
            assert!(message.contains("`Average`"), "{file}: {message}");
        }
    }
}
