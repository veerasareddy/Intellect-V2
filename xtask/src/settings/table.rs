//! The tables of 18: what a setting is. What cannot be read is refused with its line and its column,
//! and never guessed or left out.

use super::SPEC;

/// The cells of a row as they are written, with the heading above it.
#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    /// Of the document.
    line: usize,
    pub section: &'a str,
    pub id: &'a str,
    kind: &'a str,
    default: &'a str,
    bounds: &'a str,
    activation: &'a str,
    pub requirement: &'a str,
}

const COLUMNS: [&str; 6] = ["Field id", "Type", "Default", "Bounds", "Activation", "Req"];

/// Every row of a table of settings, in the order of the document, or every line of such a table
/// that is no row.
pub fn rows(spec: &str) -> Result<Vec<Row<'_>>, Vec<String>> {
    let (mut rows, mut found) = (Vec::new(), Vec::new());
    let (mut section, mut in_table) = ("", false);
    for (line, text) in (1..).zip(spec.lines()) {
        if let Some(heading) = text.strip_prefix("## ") {
            section = heading;
        }
        let Some(cells) = text.strip_prefix('|') else {
            in_table = false;
            continue;
        };
        let cells = cells.strip_suffix('|').unwrap_or(cells);
        let cells: Vec<_> = cells.split('|').map(str::trim).collect();
        in_table |= cells.first() == COLUMNS.first();
        // One table says in which order its items have their defaults, and it is that of `ITEMS`.
        let head = cells
            .iter()
            .map(|cell| cell.trim_end_matches(" (Rapid / Day)"));
        let is_rule = text.chars().all(|sign| "|-".contains(sign));
        if !in_table || is_rule || head.eq(COLUMNS) {
            continue;
        }
        match row(line, section, &cells) {
            Some(row) => rows.push(row),
            None => found.push(format!("{SPEC}:{line}: `{text}` is no row of settings")),
        }
    }
    if found.is_empty() {
        Ok(rows)
    } else {
        Err(found)
    }
}

/// Six cells, and in the first one the id between two backticks.
fn row<'a>(line: usize, section: &'a str, cells: &[&'a str]) -> Option<Row<'a>> {
    let [id, kind, default, bounds, activation, requirement] = *cells else {
        return None;
    };
    let id = id.strip_prefix('`')?.strip_suffix('`')?;
    (!id.contains('`')).then_some(Row {
        line,
        section,
        id,
        kind,
        default,
        bounds,
        activation,
        requirement,
    })
}

/// The least number and the greatest one. Without a second one there is no greatest.
type Bounds = Option<(i64, Option<i64>)>;

/// What a row says of its setting.
#[derive(Debug, PartialEq, Eq)]
pub struct Meaning {
    pub kind: Kind,
    /// Of a number.
    pub bounds: Bounds,
    /// The unit of the number in the table. `None` for a count, and for what is no number.
    pub stored_in: Option<&'static str>,
    pub default: Shipped,
    pub scope: &'static str,
    pub activation: &'static str,
}

impl Meaning {
    /// Whether the setting can have the value.
    pub fn holds(&self, value: &Value) -> bool {
        match (value, &self.kind, self.bounds) {
            (Value::Number(number), _, Some((min, max))) => {
                min <= *number && max.is_none_or(|max| *number <= max)
            }
            (Value::Text(text), Kind::Enum(values), _) => values.contains(text),
            _ => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Ms,
    Seconds,
    Minutes,
    Pct,
    Px,
    Money,
    /// The values that it can have.
    Enum(Vec<String>),
    /// The setting that holds its zone.
    Time(String),
}

impl Kind {
    pub const fn is_whole(&self) -> bool {
        matches!(self, Self::Int | Self::Ms | Self::Seconds | Self::Minutes)
    }

    pub const fn is_number(&self) -> bool {
        self.is_whole() || matches!(self, Self::Pct | Self::Px | Self::Money)
    }
}

/// The value that Intellect ships.
#[derive(Debug, PartialEq, Eq)]
pub enum Shipped {
    One(Value),
    /// Under the name of each item.
    PerItem(Vec<(&'static str, Value)>),
    Unset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Flag(bool),
    /// In millionths.
    Number(i64),
    Text(String),
    /// Minutes after midnight.
    Time(i64),
}

/// What a part in braces stands for. The strategies and the scanners are the owner's. A test of
/// `core` compares this with what the engine makes of such a part.
const ITEMS: [(&str, &[&str]); 7] = [
    ("{instrument}", &["SPX", "SPY", "QQQ", "VIX"]),
    ("{venue}", &["ibkr", "tastytrade"]),
    ("{shield}", &["rapid", "day"]),
    ("{side}", &["call", "put"]),
    ("{bucket}", &["under_15", "15_to_20", "20_to_25", "from_25"]),
    ("{lane}", &[]),
    ("{scanner}", &[]),
];

const ACTIVATIONS: [(&str, &str); 4] = [
    ("HOT", "Hot"),
    ("NEXT_TRADE", "NextTrade"),
    ("NEXT_FLAT", "NextFlat"),
    ("RESTART", "Restart"),
];

/// What the id of an `int` says at its end when it counts time.
const ENDINGS: [(&str, &str); 2] = [("_ms", "milliseconds"), ("_hours", "hours")];

pub const MILLION: i64 = 1_000_000;

impl Row<'_> {
    /// What the cells say. Beside it a cell holds nothing but the remark that is named, with the id
    /// of its setting.
    pub fn read(&self, remarks: &[(&str, &str)]) -> Result<Meaning, String> {
        let at = |column| move |why| format!("{SPEC}:{}, {column}: {why}", self.line);
        let mut without_remark = [self.kind, self.default, self.bounds];
        for (_, remark) in remarks.iter().filter(|(id, _)| *id == self.id) {
            without_remark = without_remark.map(|cell| cell.strip_suffix(remark).unwrap_or(cell));
        }
        let [kind, default, bounds_text] = without_remark;
        let (kind, may_be_unset) = match kind.strip_suffix(" or unset") {
            Some(kind) => (kind, true),
            None => (kind, false),
        };
        let kind = kind_of(kind, bounds_text).ok_or_else(|| cannot(self.kind));
        let kind = kind.map_err(at("Type"))?;
        let bounds = bounds_of(&kind, bounds_text).map_err(at("Bounds"))?;
        let items = self.items().map_err(at("Field id"))?;
        let default = match default {
            "unset" if may_be_unset => Ok(Shipped::Unset),
            text if items.is_empty() => value(&kind, text).map(Shipped::One),
            text => per_item(&kind, text, &items),
        };
        let classes = &mut ACTIVATIONS.iter();
        let activation = classes.find(|(name, _)| *name == self.activation);
        let activation = activation.ok_or_else(|| cannot(self.activation));
        let meaning = Meaning {
            stored_in: self.stored_in(&kind, bounds),
            kind,
            bounds,
            default: default.map_err(at("Default"))?,
            scope: self.scope(),
            activation: activation.map_err(at("Activation"))?.1,
        };
        let shipped = match &meaning.default {
            Shipped::One(value) => vec![value],
            Shipped::PerItem(values) => values.iter().map(|(_, value)| value).collect(),
            Shipped::Unset => Vec::new(),
        };
        if shipped.into_iter().all(|shipped| meaning.holds(shipped)) {
            return Ok(meaning);
        }
        let why = format!("`{}` is outside `{}`", self.default, self.bounds);
        Err(at("Default")(why))
    }

    /// The names of the items of the one part in braces. Empty without such a part, and for the
    /// strategies and the scanners, which all begin with the one default of the row.
    fn items(&self) -> Result<Vec<&'static str>, String> {
        let mut found = Vec::new();
        for part in self.id.split('.') {
            if !part.contains(['{', '}']) {
                continue;
            }
            let known = ITEMS.iter().find(|(name, _)| *name == part);
            let (_, items) = known.ok_or_else(|| {
                let known = ITEMS.map(|(name, _)| name).join(", ");
                format!("`{part}` stands for nothing; known are {known}")
            })?;
            found.extend_from_slice(items);
        }
        Ok(found)
    }

    fn stored_in(&self, kind: &Kind, bounds: Bounds) -> Option<&'static str> {
        Some(match kind {
            Kind::Ms => "milliseconds",
            Kind::Seconds => "seconds",
            Kind::Minutes => "minutes",
            Kind::Px | Kind::Money => "USD",
            // The tables store a share in two ways (18 §The words of a setting). One in percent
            // says so, or it is never less than 1, which as a share would be the whole.
            Kind::Pct => {
                let is_never_less = bounds.is_some_and(|(min, _)| min >= MILLION);
                if is_never_less || self.bounds.contains("in percent") {
                    "percent"
                } else {
                    "a share of 1"
                }
            }
            Kind::Int => {
                let mut endings = ENDINGS.iter();
                endings.find(|(end, _)| self.id.ends_with(end))?.1
            }
            Kind::Bool | Kind::Enum(_) | Kind::Time(_) => return None,
        })
    }

    /// Whether a version of a scanner or a strategy holds the value, and none of the configuration
    /// (18 §Scanners).
    pub fn is_of_a_definition(&self) -> bool {
        matches!(self.scope(), "Scanner" | "Strategy")
    }

    /// It follows from the item in the id.
    fn scope(&self) -> &'static str {
        let has = |part: &str| self.id.split('.').any(|one| one == part);
        if has("{instrument}") {
            "Instrument"
        } else if has("{lane}") {
            "Strategy"
        } else if has("{scanner}") {
            "Scanner"
        } else if self.id.starts_with("venue.{venue}.") || self.id.starts_with("venue.ibkr.") {
            "Venue"
        } else {
            "Global"
        }
    }
}

fn cannot(text: &str) -> String {
    format!("`{text}` cannot be read")
}

/// The choices of an `enum` and the zone of a `time` stand in the cell of the bounds.
fn kind_of(name: &str, bounds: &str) -> Option<Kind> {
    Some(match name {
        "bool" => Kind::Bool,
        "int" => Kind::Int,
        "ms" => Kind::Ms,
        "seconds" => Kind::Seconds,
        "minutes" => Kind::Minutes,
        "pct" => Kind::Pct,
        "px" => Kind::Px,
        "money" => Kind::Money,
        "enum" => {
            let values = bounds.split('/').map(|value| value.trim().to_owned());
            Kind::Enum(values.collect())
        }
        "time" => {
            let zone = bounds.strip_prefix("read in `");
            let zone = zone.and_then(|zone| zone.strip_suffix('`'));
            Kind::Time(zone.unwrap_or_default().to_owned())
        }
        _ => return None,
    })
}

fn bounds_of(kind: &Kind, text: &str) -> Result<Bounds, String> {
    let is_word = |text: &String| {
        let in_a_word = |sign: char| sign.is_ascii_alphanumeric() || sign == '_';
        !text.is_empty() && text.chars().all(in_a_word)
    };
    let is_read = match kind {
        // Of a remark that is the whole cell nothing is left.
        Kind::Bool => ["—", ""].contains(&text),
        Kind::Enum(values) => values.len() > 1 && values.iter().all(is_word),
        Kind::Time(zone) => !zone.is_empty() && !zone.contains('`'),
        _ => {
            let bounds = numbers(kind, text).filter(|(min, max)| max.is_none_or(|max| *min < max));
            return bounds.map(Some).ok_or_else(|| cannot(text));
        }
    };
    if is_read { Ok(None) } else { Err(cannot(text)) }
}

fn numbers(kind: &Kind, text: &str) -> Option<(i64, Option<i64>)> {
    if let Some((min, max)) = text.split_once('–') {
        return Some((number(kind, min)?, Some(number(kind, max)?)));
    }
    if text == "> 0" {
        return match kind {
            // The least amount of money is one cent.
            Kind::Money => Some((MILLION / 100, None)),
            _ => kind.is_whole().then_some((MILLION, None)),
        };
    }
    Some((number(kind, text.strip_prefix("≥ ")?)?, None))
}

pub fn value(kind: &Kind, text: &str) -> Result<Value, String> {
    let value = match kind {
        Kind::Bool => match text {
            "true" => Some(Value::Flag(true)),
            "false" => Some(Value::Flag(false)),
            _ => None,
        },
        Kind::Enum(_) => Some(Value::Text(text.to_owned())),
        Kind::Time(_) => minutes(text).map(Value::Time),
        _ => number(kind, text).map(Value::Number),
    };
    value.ok_or_else(|| cannot(text))
}

/// The defaults of the items: one for all, "0.20 / 0.60" in their order, "3000 (IBKR), 5000
/// (tastytrade)" or "SPX 1, SPY 2". Without the name of an item its setting would not exist, and
/// nobody would hear of it.
fn per_item(kind: &Kind, text: &str, items: &[&'static str]) -> Result<Shipped, String> {
    if !text.contains(' ') {
        return value(kind, text).map(Shipped::One);
    }
    let in_order: Vec<_> = text.split(" / ").collect();
    let named: Vec<_> = if in_order.len() == items.len() {
        items.iter().copied().zip(in_order).collect()
    } else {
        let named = text.split(", ").map(|one| {
            let behind = one.strip_suffix(')').and_then(|one| one.split_once(" ("));
            let before = one.split_once(' ').map(|(name, value)| (value, name));
            let (value, name) = behind.or(before).unwrap_or((one, ""));
            let item = items.iter().find(|item| item.eq_ignore_ascii_case(name));
            let item = item.ok_or_else(|| {
                let items = items.join(", ");
                format!("`{one}` names none of {items}")
            })?;
            Ok((*item, value))
        });
        named.collect::<Result<_, String>>()?
    };
    let mut values = Vec::new();
    for item in items {
        let mut of_item = named.iter().filter(|(name, _)| name == item);
        let (Some((_, text)), None) = (of_item.next(), of_item.next()) else {
            return Err(format!("`{text}` has not one default for `{item}`"));
        };
        values.push((*item, value(kind, text)?));
    }
    Ok(Shipped::PerItem(values))
}

/// In millionths. A type that counts takes a whole number only.
fn number(kind: &Kind, text: &str) -> Option<i64> {
    decimal(text).filter(|_| !kind.is_whole() || !text.contains('.'))
}

/// The millionths of a number with at most six decimals, such as "0.20", "−1" or "15,000". A comma
/// stands before three digits and nowhere else: "1,5" is no number here.
pub fn decimal(text: &str) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix(['-', '−']) {
        Some(digits) => (-1, digits),
        None => (1, text),
    };
    let (whole, decimals) = digits.split_once('.').unwrap_or((digits, "0"));
    let all_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let mut groups = whole.split(',');
    let first = groups.next().filter(|first| !first.is_empty())?;
    let in_thousands = whole == first || first.len() <= 3;
    if !in_thousands
        || !groups.all(|group| group.len() == 3)
        || !all_digits(&whole.replace(',', ""))
        || !all_digits(decimals)
        || !(1..=6).contains(&decimals.len())
    {
        return None;
    }
    let whole = whole.replace(',', "").parse::<i64>().ok()?;
    let decimals = format!("{decimals:0<6}").parse::<i64>().ok()?;
    whole
        .checked_mul(MILLION)?
        .checked_add(decimals)?
        .checked_mul(sign)
}

fn minutes(text: &str) -> Option<i64> {
    let (hour, minute) = text.split_once(':')?;
    let part = |text: &str| {
        let is_part = text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit());
        text.parse::<i64>().ok().filter(|_| is_part)
    };
    let (hour, minute) = (part(hour)?, part(minute)?);
    let is_a_time = (0..24).contains(&hour) && (0..60).contains(&minute);
    is_a_time.then_some(hour * 60 + minute)
}
