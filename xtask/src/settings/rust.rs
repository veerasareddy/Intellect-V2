//! `crates/core/src/config/manifest.rs`, as `cargo fmt` leaves it.

use super::table::{Kind, MILLION, Row, Shipped, Value};
use super::{HEADER, Manifest, Setting};
use std::fmt::Write as _;

const WIDTH: usize = 100;

/// What the text of the manifest may name, by where it is.
const NAMES: [(&str, &[&str]); 6] = [
    (
        "super::",
        &[
            "Activation",
            "Entry",
            "Level",
            "PerShield",
            "Range",
            "Scope",
            "SettingValue",
            "Shipped",
            "ValueType",
            "Widget",
            "amount",
            "amount_or_unset",
            "choice",
            "count",
            "flag",
            "millis",
            "minutes",
            "per_shield",
            "percent",
            "seconds",
            "seconds_by_venue",
        ],
    ),
    ("crate::calendar::", &["ClockTime"]),
    (
        "crate::num::",
        &["CurrencyCode", "Money", "Pct", "Px", "Reading"],
    ),
    ("crate::scope::", &["VenueId"]),
    ("std::collections::", &["BTreeMap"]),
    ("std::time::", &["Duration"]),
];

/// The settings whose value in force is the state of the ModeController (18 §Activation).
pub const MODE_FIELDS: [&str; 5] = [
    "mode.environment",
    "mode.dry_run.paper",
    "mode.dry_run.live",
    "mode.manual_route.paper",
    "mode.manual_route.live",
];

pub fn write(of: &Manifest<'_>) -> Result<String, String> {
    let mode_fields = MODE_FIELDS.map(|id| format!("    {id:?},\n")).concat();
    let body = format!(
        "{}\n{}\n\
         /// The value in force of these is the state of the ModeController and never that of a\n\
         /// version, so `Settings` has none of them.\n\
         pub const MODE_FIELDS: [&str; 5] = [\n{mode_fields}];\n\n{}{}",
        manifest(&of.settings),
        labels(&of.labels),
        renamed(of.renamed),
        values(&of.settings)?
    );
    let imports = NAMES.iter().map(|(path, names)| import(path, names, &body));
    let imports: String = imports.collect();
    Ok(format!("//! {HEADER}\n\n{imports}\n{body}"))
}

pub fn manifest(settings: &[Setting<'_>]) -> String {
    let entries: String = settings.iter().map(entry).collect();
    format!(
        "/// Every setting of this build, in the order of 18.\n\
         pub const MANIFEST: &[Entry] = &[\n{entries}];\n"
    )
}

/// A sentence is too long for the line of its label.
pub fn labels(labels: &[(String, String)]) -> String {
    let labels = labels.iter().map(|(label, sentence)| {
        let sentence = text("        ", sentence);
        format!("    (\n        {label:?},\n{sentence}    ),\n")
    });
    format!(
        "/// What each fixed label of 16 §6 means.\n\
         pub const LABELS: &[(&str, &str)] = &[\n{}];\n",
        labels.collect::<String>()
    )
}

pub fn renamed(lines: &[(&str, &str)]) -> String {
    let lines: Vec<_> = lines.iter().map(|line| format!("{line:?}")).collect();
    format!(
        "/// The old id and the new one, for each time that a record renamed a setting.\n\
         pub const RENAMED: &[(&str, &str)] = &{};\n",
        list(0, &lines)
    )
}

/// The name of a setting in the code: a field of `Settings`, or for a setting of a definition the
/// constant with its shipped value, because no version of the configuration holds that one.
fn name(row: &Row<'_>) -> String {
    let parts = row.id.split('.').filter(|part| !part.starts_with('{'));
    let name = parts.collect::<Vec<_>>().join("_");
    if row.is_of_a_definition() {
        name.to_uppercase()
    } else {
        name
    }
}

/// `Settings`, and the constants.
fn values(settings: &[Setting<'_>]) -> Result<String, String> {
    let (mut constants, mut fields, mut read) = (String::new(), String::new(), String::new());
    for setting in settings {
        let (id, name) = (setting.row.id, name(&setting.row));
        if MODE_FIELDS.contains(&id) {
            continue;
        }
        let no_form =
            || format!("`{id}`: the code has no form yet in which the engine reads such a setting");
        if id.starts_with("shield.{shield}.") {
            let (rust_type, reader) = form_per_shield(&setting.meaning.kind).ok_or_else(no_form)?;
            let _ = write!(
                fields,
                "    /// `{id}`\n    pub {name}: PerShield<{rust_type}>,\n"
            );
            let line = format!("            {name}: per_shield(values, \"{id}\", {reader})?,\n");
            read += &if line.len() <= WIDTH + 1 {
                line
            } else {
                format!(
                    "            {name}: per_shield(\n                values,\n                \
                     \"{id}\",\n                {reader},\n            )?,\n"
                )
            };
            continue;
        }
        let (rust_type, reader, shipped) = form(setting).ok_or_else(no_form)?;
        if setting.row.is_of_a_definition() {
            let shipped = shipped.ok_or_else(no_form)?;
            let _ = write!(
                constants,
                "\n/// The shipped value of `{id}`. The version of a definition holds the value.\n\
                 pub const {name}: {rust_type} = {shipped};\n"
            );
            continue;
        }
        let reader = reader.ok_or_else(no_form)?;
        let _ = write!(fields, "    /// `{id}`\n    pub {name}: {rust_type},\n");
        let line = format!("            {name}: {reader}(values, \"{id}\")?,\n");
        read += &if line.len() <= WIDTH + 1 {
            line
        } else {
            format!(
                "            {name}: {reader}(\n                values,\n                \
                 \"{id}\",\n            )?,\n"
            )
        };
    }
    Ok(format!(
        "{constants}\n\
         /// The values of one version of the configuration, each as its type.\n\
         #[derive(Clone, Debug, PartialEq, Eq)]\npub struct Settings {{\n{fields}}}\n\n\
         impl Settings {{\n    \
         /// `None` when a value is missing or is not of the type of its setting.\n    \
         pub fn of(values: &BTreeMap<String, SettingValue>) -> Option<Self> {{\n        \
         Some(Self {{\n{read}        }})\n    }}\n}}\n"
    ))
}

/// How the engine gets the value of a setting: the Rust type, what reads it from a version, and the
/// shipped value in the code, which only the constant of a definition needs. A form enters with the
/// first setting that needs it, and without a reader while only definitions have such a setting.
fn form(setting: &Setting<'_>) -> Option<(&'static str, Option<&'static str>, Option<String>)> {
    let (row, kind) = (&setting.row, &setting.meaning.kind);
    let value = match (&setting.meaning.default, kind) {
        (Shipped::PerItem(_), Kind::Seconds) if row.id.starts_with("venue.{venue}.") => {
            return Some(("[(VenueId, Duration); 2]", Some("seconds_by_venue"), None));
        }
        _ if row.id.contains('{') && !row.is_of_a_definition() => return None,
        (Shipped::Unset, Kind::Money) => {
            return Some(("Option<Money>", Some("amount_or_unset"), None));
        }
        (Shipped::One(value), _) => value,
        _ => return None,
    };
    let shipped = typed(kind, value);
    let (rust_type, reader, shipped) = match kind {
        // `u32` has no place for a number below zero.
        Kind::Int if setting.meaning.bounds.is_some_and(|(min, _)| min >= 0) => {
            ("u32", Some("count"), shipped)
        }
        Kind::Ms => (
            "Duration",
            Some("millis"),
            format!("Duration::from_millis({shipped})"),
        ),
        Kind::Seconds => (
            "Duration",
            Some("seconds"),
            format!("Duration::from_secs({shipped})"),
        ),
        Kind::Minutes => {
            let Value::Number(minutes) = value else {
                return None;
            };
            let seconds = grouped(minutes / MILLION * 60);
            (
                "Duration",
                Some("minutes"),
                format!("Duration::from_secs({seconds})"),
            )
        }
        Kind::Pct => ("Pct", Some("percent"), shipped),
        Kind::Px => ("Px", None, shipped),
        Kind::Bool => ("bool", Some("flag"), shipped),
        Kind::Money => ("Money", Some("amount"), shipped),
        _ => return None,
    };
    Some((rust_type, reader, Some(shipped)))
}

/// The same for a setting that each shield has a value of. The code holds no shipped value of it.
const fn form_per_shield(kind: &Kind) -> Option<(&'static str, &'static str)> {
    match kind {
        Kind::Bool => Some(("bool", "flag")),
        Kind::Enum(_) => Some(("String", "choice")),
        Kind::Minutes => Some(("Duration", "minutes")),
        Kind::Pct => Some(("Pct", "percent")),
        _ => None,
    }
}

/// The names that the text uses. A line takes as many as fit.
fn import(path: &str, names: &[&str], text: &str) -> String {
    let in_a_word = |sign: char| sign.is_ascii_alphanumeric() || sign == '_';
    let words: Vec<_> = text.split(|sign| !in_a_word(sign)).collect();
    let used = names.iter().copied().filter(|name| words.contains(name));
    let used: Vec<_> = used.collect();
    let one_line = match &used[..] {
        [] => return String::new(),
        [name] => return format!("use {path}{name};\n"),
        _ => format!("use {path}{{{}}};\n", used.join(", ")),
    };
    if one_line.len() <= WIDTH + 1 {
        return one_line;
    }
    let (mut lines, mut line) = (String::new(), "   ".to_owned());
    for name in used {
        // The formatter leaves the last column of a list free.
        if line.len() + name.len() + 2 >= WIDTH {
            lines += &(line + "\n");
            line = "   ".to_owned();
        }
        let _ = write!(line, " {name},");
    }
    format!("use {path}{{\n{lines}{line}\n}};\n")
}

fn entry(setting: &Setting<'_>) -> String {
    let (row, meaning, words) = (&setting.row, &setting.meaning, &setting.words);
    let (unit, factor) = match &words.shown {
        Some((unit, factor)) => (
            format!("Some({unit:?})"),
            format!("Some(Reading::from_millionths({}))", grouped(*factor)),
        ),
        None => ("None".to_owned(), "None".to_owned()),
    };
    let section = text("        section: ", row.section);
    let label = text("        label: ", &words.label);
    let help = text("        help: ", &words.help);
    format!(
        "    Entry {{\n        id: {id:?},\n{section}{label}{help}        level: Level::{level},\n\
         {value_type}        unit: {unit},\n        factor: {factor},\n        \
         scope: Scope::{scope},\n        activation: Activation::{activation},\n        \
         ui_widget: Widget::{widget},\n    }},\n",
        id = row.id,
        level = words.level,
        value_type = value_type(setting),
        scope = meaning.scope,
        activation = meaning.activation,
        widget = words.ui_widget,
    )
}

fn value_type(setting: &Setting<'_>) -> String {
    let kind = &setting.meaning.kind;
    let default = shipped(kind, &setting.meaning.default);
    let block = |open: &str, fields: &str, close: &str| {
        format!(
            "        value_type: ValueType::{open}\n{fields}            default: {default},\n        \
             {close},\n"
        )
    };
    let name = match kind {
        Kind::Bool => return format!("        value_type: ValueType::Flag({default}),\n"),
        Kind::Enum(values) => {
            let quoted = |texts: &[String]| {
                let texts: Vec<_> = texts.iter().map(|text| format!("{text:?}")).collect();
                list(12, &texts)
            };
            let (values, words) = (quoted(values), quoted(&setting.words.choices));
            let fields = format!("            of: &{values},\n            words: &{words},\n");
            return block("Choice {", &fields, "}");
        }
        Kind::Time(zone) => {
            return block("Time {", &format!("            zone: {zone:?},\n"), "}");
        }
        Kind::Int => "Int",
        Kind::Ms => "Ms",
        Kind::Seconds => "Seconds",
        Kind::Minutes => "Minutes",
        Kind::Pct => "Pct",
        Kind::Px => "Px",
        Kind::Money => "Money",
    };
    let (min, max) = setting.meaning.bounds.unwrap_or_default();
    let number = |number| typed(kind, &Value::Number(number));
    let (min, max) = (number(min), max.map(number));
    let max = max.map_or("None".to_owned(), |max| format!("Some({max})"));
    let fields = format!("            min: {min},\n            max: {max},\n");
    block(&format!("{name}(Range {{"), &fields, "})")
}

fn shipped(kind: &Kind, default: &Shipped) -> String {
    match default {
        Shipped::One(value) => format!("Shipped::One({})", typed(kind, value)),
        Shipped::PerItem(values) => {
            let values = values.iter();
            let values: Vec<_> = values
                .map(|(item, value)| format!("({item:?}, {})", typed(kind, value)))
                .collect();
            let depth = if *kind == Kind::Bool { 8 } else { 12 };
            format!("Shipped::PerItem(&{})", list(depth, &values))
        }
        Shipped::Unset => "Shipped::Unset".to_owned(),
    }
}

fn typed(kind: &Kind, value: &Value) -> String {
    match (value, kind) {
        (Value::Flag(flag), _) => flag.to_string(),
        (Value::Text(text), _) => format!("{text:?}"),
        (Value::Time(minutes), _) => format!("ClockTime::from_minutes({minutes})"),
        (Value::Number(number), Kind::Pct) => format!("Pct::from_micros({})", grouped(*number)),
        (Value::Number(number), Kind::Px) => format!("Px::from_micros({})", grouped(*number)),
        (Value::Number(number), Kind::Money) => {
            format!(
                "Money::from_micros({}, CurrencyCode::Usd)",
                grouped(*number)
            )
        }
        (Value::Number(number), _) => grouped(number / MILLION),
    }
}

/// `cargo fmt` keeps an array in one line up to 60 columns.
fn list(depth: usize, items: &[String]) -> String {
    let one_line = format!("[{}]", items.join(", "));
    if one_line.len() <= 60 {
        return one_line;
    }
    let indent = " ".repeat(depth);
    let items = items.iter().map(|item| format!("{indent}    {item},\n"));
    format!("[\n{}{indent}]", items.collect::<String>())
}

/// 15000 as `15_000`.
fn grouped(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut grouped = if number < 0 { "-" } else { "" }.to_owned();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    grouped
}

/// A field that holds a text. A long one goes on in the next line, under its first letter.
fn text(field: &str, text: &str) -> String {
    let indent = " ".repeat(field.len() + 1);
    let quoted = format!("{text:?}");
    let (mut lines, mut line) = (String::new(), field.to_owned());
    for (at, word) in quoted.split(' ').enumerate() {
        // Behind a word stands a space and a backslash, or a comma.
        if at > 0 && line.chars().count() + word.chars().count() + 3 > WIDTH {
            lines += &(line + " \\\n");
            line = indent.clone();
        } else if at > 0 {
            line.push(' ');
        }
        line += word;
    }
    lines + &line + ",\n"
}
