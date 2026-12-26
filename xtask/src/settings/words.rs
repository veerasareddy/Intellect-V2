//! `content/config/words.json`: what the page says about each setting (18 §The words of a setting).

use super::table::{Kind, MILLION, Meaning, decimal};
use serde_json::{Map, Value};

/// What the page says about one setting.
#[derive(Debug, PartialEq, Eq)]
pub struct Words {
    pub label: String,
    pub help: String,
    pub level: &'static str,
    pub ui_widget: &'static str,
    /// Of a number: its unit, and in millionths what turns the stored number into the shown one.
    pub shown: Option<(String, i64)>,
    /// The words of each value of a choice, in the order of 18.
    pub choices: Vec<String>,
}

pub const BASIC: &str = "Basic";

const LEVELS: [(&str, &str); 2] = [("basic", BASIC), ("advanced", "Advanced")];

/// The names from the inside of Intellect that no reader knows (18 §The words of a setting).
pub const INSIDE: [&str; 5] = ["lane", "rung", "arm", "shield family", "TTL"];

/// The two objects of the file.
#[derive(Debug)]
pub struct Parts {
    /// The entries by their field ids.
    pub fields: Map<String, Value>,
    /// The sentences by their fixed labels.
    pub labels: Map<String, Value>,
}

impl Words {
    /// Every text that the owner reads.
    pub fn texts(&self) -> impl Iterator<Item = &String> {
        let unit = self.shown.iter().map(|(unit, _)| unit);
        [&self.label, &self.help]
            .into_iter()
            .chain(unit)
            .chain(&self.choices)
    }
}

/// Refuses a text with a field id or with a name from the inside. An id is what holds an underscore
/// or starts like an id of 18, so that a misspelt one is found too.
pub fn plain(text: &str, ids: &[&str]) -> Result<(), String> {
    for word in text.split_whitespace() {
        let word = word.trim_matches(|sign: char| !sign.is_alphanumeric());
        let starts_like = |id: &&str| {
            let starts = word.split_once('.').zip(id.split_once('.'));
            starts.is_some_and(|((start, _), (of_id, _))| start == of_id)
        };
        if word.contains('_') || ids.iter().any(starts_like) {
            return Err(format!("its words hold the id `{word}`"));
        }
    }
    let words = text.split(|sign: char| !sign.is_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    let words = format!(" {} ", words.join(" ")).to_lowercase();
    let is_held = |name: &&&str| {
        let name = format!(" {}", name.to_lowercase());
        words.contains(&format!("{name} ")) || words.contains(&format!("{name}s "))
    };
    match INSIDE.iter().find(is_held) {
        None => Ok(()),
        Some(name) => Err(format!(
            "its words hold `{name}`, a name from the inside of Intellect"
        )),
    }
}

/// The parts of the file. The layout is the one that `serde_json` writes, with the keys in order: an
/// id or a key that stands twice would vanish without a word, and so it is seen.
pub fn parts(text: &str) -> Result<Parts, String> {
    let file: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let written = serde_json::to_string_pretty(&file).map_err(|error| error.to_string())?;
    let (mut lines, mut expected) = (text.lines(), written.lines());
    for number in 1.. {
        match (lines.next(), expected.next()) {
            (None, None) => break,
            (line, expected) if line == expected => {}
            (line, _) => {
                let line = line.unwrap_or_default().trim();
                return Err(format!(
                    "line {number} (`{line}`) is not where it belongs: an id or a key stands \
                     twice, the keys are not in the order of the alphabet, or the layout differs"
                ));
            }
        }
    }
    let Value::Object(mut file) = file else {
        return Err("it is not one object".to_owned());
    };
    let mut object = |key: &str| match file.remove(key) {
        Some(Value::Object(object)) => Ok(object),
        _ => Err(format!("it has no object `{key}`")),
    };
    let parts = Parts {
        fields: object("fields")?,
        labels: object("labels")?,
    };
    match file.keys().next() {
        None => Ok(parts),
        Some(key) => Err(format!("nobody reads its key `{key}`")),
    }
}

/// Refuses an entry that lacks a key, has one too many, or says what cannot be shown.
pub fn read(entry: Value, meaning: &Meaning) -> Result<Words, String> {
    let kind = &meaning.kind;
    let Value::Object(mut entry) = entry else {
        return Err("its words are not an object".to_owned());
    };
    let words = Words {
        label: text(&mut entry, "label")?,
        help: text(&mut entry, "help")?,
        level: one_of(&text(&mut entry, "level")?, &LEVELS)?,
        ui_widget: one_of(&text(&mut entry, "ui_widget")?, widgets(kind))?,
        shown: if kind.is_number() {
            let (unit, factor) = (text(&mut entry, "unit")?, text(&mut entry, "factor")?);
            let factor = exact_factor(meaning.stored_in, &unit, &factor)?;
            Some((unit, factor))
        } else {
            None
        },
        choices: match kind {
            Kind::Enum(values) => of_each(&mut entry, values)?,
            _ => Vec::new(),
        },
    };
    match entry.keys().next() {
        None => Ok(words),
        Some(key) => Err(format!(
            "its words have the key `{key}`, which it does not take"
        )),
    }
}

fn text(entry: &mut Map<String, Value>, key: &str) -> Result<String, String> {
    match entry.remove(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(text),
        Some(_) => Err(format!("`{key}` is not a text, or it is empty")),
        None => Err(format!("its words lack the key `{key}`")),
    }
}

fn one_of(text: &str, known: &[(&str, &'static str)]) -> Result<&'static str, String> {
    let found = known.iter().find(|(name, _)| *name == text);
    found.map(|(_, name)| *name).ok_or_else(|| {
        let known: Vec<_> = known.iter().map(|(name, _)| *name).collect();
        format!("`{text}` is not one of: {}", known.join(", "))
    })
}

/// The controls that can hold such a value.
const fn widgets(kind: &Kind) -> &'static [(&'static str, &'static str)] {
    match kind {
        Kind::Bool => &[("toggle", "Toggle")],
        Kind::Enum(_) => &[("select", "Select")],
        Kind::Time(_) => &[("time", "Time")],
        Kind::Pct => &[("percent", "Percent"), ("number", "Number")],
        _ => &[("number", "Number")],
    }
}

/// How the page can show a number: the unit of the tables, the one of the page, and the factor
/// between them in millionths. Every number that a setting of the type can have is shown exactly
/// (T-CFG-001).
const SHOWN: [(&str, &str, i64); 8] = [
    ("milliseconds", "milliseconds", MILLION),
    ("milliseconds", "seconds", MILLION / 1_000),
    ("seconds", "seconds", MILLION),
    ("minutes", "minutes", MILLION),
    ("hours", "hours", MILLION),
    ("percent", "%", MILLION),
    ("a share of 1", "%", 100 * MILLION),
    ("USD", "USD", MILLION),
];

/// The factor, when it belongs to the unit and both to what the tables store.
fn exact_factor(stored_in: Option<&str>, unit: &str, text: &str) -> Result<i64, String> {
    let factor = decimal(text).filter(|factor| match stored_in {
        Some(stored_in) => SHOWN.contains(&(stored_in, unit, *factor)),
        // A count is shown as it is, with a word for what it counts.
        None => *factor == MILLION && SHOWN.iter().all(|(_, shown, _)| *shown != unit),
    });
    factor.ok_or_else(|| {
        let stored_in = stored_in.unwrap_or("a count");
        format!("the unit `{unit}` with the factor `{text}` does not show {stored_in} exactly")
    })
}

fn of_each(entry: &mut Map<String, Value>, values: &[String]) -> Result<Vec<String>, String> {
    let Some(Value::Object(mut choices)) = entry.remove("choices") else {
        return Err("its words lack the key `choices`".to_owned());
    };
    let words = values.iter().map(|value| text(&mut choices, value));
    let words = words.collect::<Result<_, _>>()?;
    match choices.keys().next() {
        None => Ok(words),
        Some(value) => Err(format!("`{value}` is not one of its choices")),
    }
}
