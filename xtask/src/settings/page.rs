//! `docs/settings.md`, the reference page: every setting as the owner sees it.

use super::table::{Kind, MILLION, Shipped, Value};
use super::{HEADER, Setting};
use std::fmt::Write as _;

/// The words for when a new value is in force (18 §Activation).
const TAKES_EFFECT: [(&str, &str); 4] = [
    ("Hot", "At once"),
    ("NextTrade", "For new trades"),
    ("NextFlat", "When nothing is open"),
    ("Restart", "At the next start"),
];

pub fn write(settings: &[Setting<'_>]) -> String {
    let mut page = format!(
        "# The settings\n\n{HEADER}\nWhat a setting is stands in \
         `docs/spec/interface/18-config-manifest.md`, and its words in `content/config/words.json`.\n"
    );
    let mut section = "";
    for setting in settings {
        let (row, words) = (&setting.row, &setting.words);
        if row.section != section {
            section = row.section;
            let _ = write!(
                page,
                "\n## {section}\n\n| Setting | What it does | Shipped | Allowed | A new value is \
                 in force | Id | Requirement |\n|---|---|---|---|---|---|---|\n"
            );
        }
        let activation = setting.meaning.activation;
        let effect = TAKES_EFFECT.iter().find(|(class, _)| *class == activation);
        let _ = writeln!(
            page,
            "| {} | {} | {} | {} | {} | `{}` | {} |",
            words.label,
            words.help,
            default(setting),
            allowed(setting),
            effect.map_or(activation, |(_, words)| words),
            row.id,
            row.requirement
        );
    }
    page
}

fn default(setting: &Setting<'_>) -> String {
    match &setting.meaning.default {
        Shipped::One(value) => shown(setting, value),
        Shipped::PerItem(values) => {
            let values = values.iter();
            let values: Vec<_> = values
                .map(|(item, value)| format!("{item}: {}", shown(setting, value)))
                .collect();
            values.join(", ")
        }
        Shipped::Unset => "not set".to_owned(),
    }
}

fn allowed(setting: &Setting<'_>) -> String {
    let shown = |number| shown(setting, &Value::Number(number));
    match setting.meaning.bounds {
        Some((min, Some(max))) => {
            let (min, max) = (shown(min), shown(max));
            let min = min.split(' ').next().unwrap_or(&min);
            format!("{min} to {max}")
        }
        Some((min, None)) => format!("{} or more", shown(min)),
        None => match &setting.meaning.kind {
            Kind::Time(zone) => format!("a time of day in the zone of `{zone}`"),
            Kind::Enum(_) => setting.words.choices.join(", "),
            _ => "on or off".to_owned(),
        },
    }
}

fn shown(setting: &Setting<'_>, value: &Value) -> String {
    match value {
        Value::Flag(flag) => if *flag { "on" } else { "off" }.to_owned(),
        Value::Time(minutes) => format!("{:02}:{:02}", minutes / 60, minutes % 60),
        Value::Text(text) => {
            let values = match &setting.meaning.kind {
                Kind::Enum(values) => &values[..],
                _ => &[],
            };
            let mut named = values.iter().zip(&setting.words.choices);
            let words = named.find(|(value, _)| *value == text);
            words.map_or(text, |(_, words)| words).clone()
        }
        Value::Number(number) => {
            let one = (String::new(), MILLION);
            let (unit, factor) = setting.words.shown.as_ref().unwrap_or(&one);
            let millionths = i128::from(*number) * i128::from(*factor) / i128::from(MILLION);
            let shown = decimal(millionths);
            // "1 second", and never "1 seconds".
            let unit = match unit.strip_suffix('s') {
                Some(one) if shown == "1" => one,
                _ => unit,
            };
            format!("{shown} {unit}")
        }
    }
}

/// Without the zeros at its end.
fn decimal(millionths: i128) -> String {
    let (sign, size) = (
        if millionths < 0 { "-" } else { "" },
        millionths.unsigned_abs(),
    );
    let million = u128::from(MILLION.unsigned_abs());
    let text = format!("{sign}{}.{:06}", size / million, size % million);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
