//! The one evaluator (06 L6; 12 §10). Scanners, gates, Validate, Preview, replay, backtest, Dry Run
//! and live ask here whether a condition holds, and nothing else decides it.
//!
//! The answer depends on the arguments alone. It is PASS, FAIL or SKIP, and what cannot be judged
//! is a SKIP at every level: it never becomes a PASS through a NOT, an ANY or a default.

mod catalogue;
mod gate;
mod rules;
#[cfg(test)]
pub(super) mod tests;

pub use catalogue::{Catalogue, CatalogueError};
pub use gate::{
    GateError, GateRules, OnlyIf, Preset, PresetConditions, Presets, PresetsError, RuleGate,
};

use intellect_core::enums::FeedQuality;
use intellect_core::market_types::{
    Chart, ChartNeed, HistoryState, InstrumentState, MarketSnapshot, OptionState,
};
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::signal_types::{GroupKind, Node, NodeResult, SkipReason, Verdict};
use intellect_core::time::TsNs;
use rules::Rule;
use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// A group of conditions as a definition writes it (12 §9.2), in the form of 19 §4.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub group: GroupKind,
    pub members: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    untagged,
    expecting = "a member is a group, or a condition that has each of its fields once"
)]
pub enum Member {
    Group(Group),
    Condition(Condition),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Condition {
    #[serde(rename = "type")]
    pub rule_type: String,
    pub look_at: LookAt,
    pub time_frame: TimeFrame,
    /// By their names in the catalogue, which says what each of them is.
    #[serde(flatten, deserialize_with = "each_once")]
    pub params: BTreeMap<String, Given>,
}

/// The value of a parameter: a whole number, or the text of a decimal or of a choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Given {
    Int(i64),
    Text(String),
    /// What no parameter can be, as it was written. The catalogue refuses it with its place.
    Other(String),
}

impl<'de> Deserialize<'de> for Given {
    fn deserialize<D: Deserializer<'de>>(value: D) -> Result<Self, D::Error> {
        struct AsWritten;

        impl Visitor<'_> for AsWritten {
            type Value = Given;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number or a text")
            }

            fn visit_i64<E>(self, value: i64) -> Result<Given, E> {
                Ok(Given::Int(value))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Given, E> {
                let other = |_| Given::Other(value.to_string());
                Ok(i64::try_from(value).map_or_else(other, Given::Int))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Given, E> {
                Ok(Given::Other(format!("{value:?}")))
            }

            fn visit_bool<E>(self, value: bool) -> Result<Given, E> {
                Ok(Given::Other(value.to_string()))
            }

            fn visit_unit<E>(self) -> Result<Given, E> {
                Ok(Given::Other("nothing".to_owned()))
            }

            fn visit_str<E>(self, value: &str) -> Result<Given, E> {
                Ok(Given::Text(value.to_owned()))
            }
        }

        value.deserialize_any(AsWritten)
    }
}

/// Refuses a name that is there twice, of which a map would keep the last value.
fn each_once<'de, D: Deserializer<'de>>(params: D) -> Result<BTreeMap<String, Given>, D::Error> {
    struct Once;

    impl<'de> Visitor<'de> for Once {
        type Value = BTreeMap<String, Given>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("the parameters of a condition")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut given: A) -> Result<Self::Value, A::Error> {
            let mut params = BTreeMap::new();
            while let Some((name, value)) = given.next_entry()? {
                if params.insert(name, value).is_some() {
                    return Err(A::Error::custom("a parameter is there twice"));
                }
            }
            Ok(params)
        }
    }

    params.deserialize_map(Once)
}

/// The limits of one tree (12 §9.10): `studio.max_group_depth` and
/// `studio.max_conditions_per_scanner`.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The outermost group is the first level.
    pub group_depth: u32,
    pub conditions: u32,
}

/// Why Validate refuses a tree, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// As in [`NodeResult`].
    pub path: Vec<u16>,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The catalogue does not have this type, or the engine cannot evaluate it.
    Unsupported {
        rule_type: String,
    },
    /// The value of a parameter, one that is missing, or one that the condition does not have.
    Value {
        parameter: String,
        allowed: String,
        got: String,
    },
    /// The condition may not look at this (12 §9.2).
    LookAt(LookAt),
    /// What it looks at has no bars of this time frame for the condition.
    TimeFrame,
    EmptyGroup,
    TooDeep {
        limit: u32,
    },
    TooMany {
        limit: u32,
        count: u32,
    },
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { rule_type } => write!(f, "There is no condition \"{rule_type}\""),
            Self::Value {
                parameter,
                allowed,
                got,
            } => write!(f, "{parameter} is {got}, and allowed is {allowed}"),
            Self::LookAt(LookAt::Instrument(instrument)) => {
                write!(f, "This condition cannot look at {instrument}")
            }
            Self::LookAt(LookAt::OptionStrike) => {
                f.write_str("This condition cannot look at the option strike")
            }
            Self::TimeFrame => {
                f.write_str("This condition cannot use this time frame. Choose another one")
            }
            Self::EmptyGroup => {
                f.write_str("This group has no condition in it. Add one, or take the group out")
            }
            Self::TooDeep { limit } => {
                write!(f, "Groups can stand inside each other {limit} deep at most")
            }
            Self::TooMany { limit, count } => {
                write!(f, "There are {count} conditions, and {limit} are allowed")
            }
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at {:?}: {}", self.path, self.why)
    }
}

impl Error for Refused {}

impl Refused {
    /// `definition` is the id of the scanner or the strategy, and `tree` the field of it that holds
    /// the outermost group.
    pub fn reason(&self, definition: &str, tree: &str) -> Reason {
        let place = place(tree, &self.path);
        let text = EvidenceValue::Text;
        match &self.why {
            Why::Unsupported { rule_type } => {
                let evidence = [("path", place), ("rule_type", rule_type.clone())];
                let evidence = evidence.map(|(name, value)| (name, text(value)));
                Reason::new(ReasonCode::RuleUnsupported, evidence)
            }
            Why::Value {
                parameter,
                allowed,
                got,
            } => {
                let place = format!("{place}.{parameter}");
                let evidence = [
                    ("path", place),
                    ("allowed", allowed.clone()),
                    ("got", got.clone()),
                ];
                let evidence = evidence.map(|(name, value)| (name, text(value)));
                Reason::new(ReasonCode::RuleParameterInvalid, evidence)
            }
            other => not_valid(definition, place, other),
        }
    }
}

/// Where something stands in a definition, `condition.members[1]` (19 §4).
pub(super) fn place(tree: &str, path: &[u16]) -> String {
    let members = path.iter().map(|place| format!(".members[{place}]"));
    [tree.to_owned()].into_iter().chain(members).collect()
}

/// The refusal of a definition for one of its fields.
pub(super) fn not_valid(definition: &str, field: String, problem: &dyn fmt::Display) -> Reason {
    let problem = [("field", field), ("problem", problem.to_string())];
    let problem = problem.map(|(name, value)| (name.to_owned(), EvidenceValue::Text(value)));
    let evidence = [
        ("target", EvidenceValue::Text(definition.to_owned())),
        ("problems", EvidenceValue::Items(vec![problem.into()])),
    ];
    Reason::new(ReasonCode::ConfigValidationFailed, evidence)
}

/// A tree with the rule of each of its conditions, ready to be judged.
///
/// It is made of a version that Validate has passed. When a later catalogue no longer has what the
/// version names, that condition stays in its place and is always a SKIP (12 §9.1, §10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conditions {
    kind: GroupKind,
    members: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Group(Conditions),
    Leaf(Leaf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Leaf {
    look_at: LookAt,
    time_frame: TimeFrame,
    rule_type: String,
    /// `None`: the engine cannot evaluate it.
    rule: Option<Rule>,
}

impl Catalogue {
    /// The rules of the catalogue for a tree (12 §9.2). It gives the first thing that is wrong.
    pub fn check(&self, tree: &Group, limits: Limits) -> Result<(), Refused> {
        let count = self.check_group(tree, &[], limits.group_depth, limits)?;
        if count > limits.conditions {
            let limit = limits.conditions;
            return Err(refused(&[], Why::TooMany { limit, count }));
        }
        Ok(())
    }

    /// Gives the number of its conditions.
    fn check_group(
        &self,
        tree: &Group,
        path: &[u16],
        levels: u32,
        limits: Limits,
    ) -> Result<u32, Refused> {
        let Some(levels) = levels.checked_sub(1) else {
            let limit = limits.group_depth;
            return Err(refused(path, Why::TooDeep { limit }));
        };
        if tree.members.is_empty() {
            return Err(refused(path, Why::EmptyGroup));
        }
        let mut count = 0;
        for (member, path) in with_paths(&tree.members, path) {
            count += match member {
                Member::Group(group) => self.check_group(group, &path, levels, limits)?,
                Member::Condition(condition) => {
                    self.rule(condition).map_err(|why| refused(&path, why))?;
                    1
                }
            };
        }
        Ok(count)
    }

    pub fn compile(&self, tree: &Group) -> Conditions {
        let members = tree.members.iter().map(|member| match member {
            Member::Group(group) => Part::Group(self.compile(group)),
            Member::Condition(condition) => Part::Leaf(Leaf {
                look_at: condition.look_at,
                time_frame: condition.time_frame,
                rule_type: condition.rule_type.clone(),
                rule: self.rule(condition).ok(),
            }),
        });
        Conditions {
            kind: tree.group,
            members: members.collect(),
        }
    }
}

fn refused(path: &[u16], why: Why) -> Refused {
    Refused {
        path: path.to_vec(),
        why,
    }
}

/// Each member with its place in the tree. No tree has as many as the number can count.
fn with_paths<'a, T>(members: &'a [T], path: &[u16]) -> impl Iterator<Item = (&'a T, Vec<u16>)> {
    members.iter().enumerate().map(move |(place, member)| {
        let place = u16::try_from(place).unwrap_or(u16::MAX);
        (member, [path, &[place]].concat())
    })
}

/// Judges a tree on the market of one moment. `strike` is the option whose own bars it reads: of a
/// scanner that looks at strikes, or of the Confirm gate.
///
/// Beside the result stand all groups and conditions in written order, each group before its
/// members, with the values that were compared. Those that were not reached are there too.
pub fn evaluate(
    conditions: &Conditions,
    market: &MarketSnapshot,
    strike: Option<&OptionState>,
) -> (Verdict, Vec<NodeResult>) {
    let mut nodes = Vec::new();
    let verdict = conditions.judge(&Moment { market, strike }, &[], true, &mut nodes);
    (verdict, nodes)
}

/// The second time of the Confirm gate (12 §6): no group stops, so every condition has a result, and
/// in each group a SKIP counts only when no other member settles it. Where [`evaluate`] says PASS or
/// FAIL, this says the same.
pub(super) fn evaluate_to_the_end(
    conditions: &Conditions,
    market: &MarketSnapshot,
    strike: &OptionState,
) -> (Verdict, Vec<NodeResult>) {
    let strike = Some(strike);
    let mut nodes = Vec::new();
    let verdict = conditions.judge(&Moment { market, strike }, &[], false, &mut nodes);
    (verdict, nodes)
}

/// What the conditions read: the market of one moment, and the option when they look at one.
pub(super) struct Moment<'a> {
    pub(super) market: &'a MarketSnapshot,
    pub(super) strike: Option<&'a OptionState>,
}

impl Moment<'_> {
    /// The completed bars that this chart has. Without the chart there are none.
    pub(super) fn stored_bars(&self, look_at: LookAt, time_frame: TimeFrame) -> u32 {
        let found = self.find(look_at, time_frame);
        found.map_or(0, |(_, chart)| chart.stored_bars)
    }

    /// When the newest completed bar of this chart opened.
    pub(super) fn newest_bar(&self, look_at: LookAt, time_frame: TimeFrame) -> Option<TsNs> {
        let (_, chart) = self.find(look_at, time_frame)?;
        chart.bars.first().map(|bar| bar.ts)
    }

    /// The instrument, or the underlying of the option, and the chart.
    pub(super) fn find(
        &self,
        look_at: LookAt,
        frame: TimeFrame,
    ) -> Option<(&InstrumentState, &Chart)> {
        let (instrument, own) = match look_at {
            LookAt::Instrument(instrument) => (instrument, None),
            LookAt::OptionStrike => {
                let strike = self.strike?;
                (strike.contract.underlying().into(), Some(&strike.charts))
            }
        };
        let mut instruments = self.market.instruments.iter();
        let state = instruments.find(|state| state.instrument == instrument)?;
        let mut charts = own.unwrap_or(&state.charts).iter();
        let chart = charts.find(|chart| chart.series.time_frame == frame)?;
        Some((state, chart))
    }

    /// The chart that a condition reads, or why it may not be read (12 §10).
    pub(super) fn chart(
        &self,
        look_at: LookAt,
        time_frame: TimeFrame,
    ) -> Result<&Chart, SkipReason> {
        let found = self.find(look_at, time_frame);
        let (state, chart) = found.ok_or(SkipReason::FrameNotBuilt)?;
        let own = self.strike.filter(|_| look_at == LookAt::OptionStrike);
        let whole = own.is_none_or(|strike| strike.history == HistoryState::Complete);
        if chart.stored_bars == 0 {
            Err(SkipReason::NoBars)
        } else if state.feed != FeedQuality::Live || !chart.current {
            Err(SkipReason::Stale)
        } else if !whole {
            Err(SkipReason::InsufficientBars)
        } else {
            Ok(chart)
        }
    }
}

impl Conditions {
    /// `stops`: the members behind the one that settles it are left out, here and in every group
    /// inside.
    fn judge(
        &self,
        moment: &Moment<'_>,
        path: &[u16],
        stops: bool,
        nodes: &mut Vec<NodeResult>,
    ) -> Verdict {
        let place = nodes.len();
        nodes.push(self.node(path));
        let (mut settled, mut skipped) = (None, None);
        for (member, path) in with_paths(&self.members, path) {
            if stops && settled.is_some() {
                member.leave_out(&path, nodes);
                continue;
            }
            let given = match member {
                Part::Group(group) => group.judge(moment, &path, stops, nodes),
                Part::Leaf(leaf) => leaf.judge(moment, &path, nodes),
            };
            let skips = matches!(given, Verdict::Skip(_));
            if skips {
                skipped = skipped.or(Some(given));
            }
            if stops || !skips {
                settled = settled.or(settles(self.kind, given));
            }
        }
        let at_the_end = match self.kind {
            // Validate refuses an empty group, and "all of nothing" is not true here either.
            _ if self.members.is_empty() => Verdict::Skip(SkipReason::RuleUnsupported),
            GroupKind::All | GroupKind::Not => Verdict::Pass,
            GroupKind::Any => Verdict::Fail,
        };
        let verdict = settled.or(skipped).unwrap_or(at_the_end);
        if let Some(own) = nodes.get_mut(place) {
            own.verdict = Some(verdict);
        }
        verdict
    }

    /// Without a result.
    fn node(&self, path: &[u16]) -> NodeResult {
        NodeResult {
            path: path.to_vec(),
            node: Node::Group(self.kind),
            verdict: None,
        }
    }

    /// What has to be kept ready for this tree: one need for each chart that it reads.
    pub fn needs(&self) -> Vec<ChartNeed> {
        let mut needs: Vec<ChartNeed> = Vec::new();
        for leaf in self.leaves() {
            let Some(rule) = &leaf.rule else { continue };
            let chart = (leaf.look_at, leaf.time_frame);
            let same = |need: &ChartNeed| (need.look_at, need.time_frame) == chart;
            if !needs.iter().any(same) {
                needs.push(ChartNeed {
                    look_at: leaf.look_at,
                    time_frame: leaf.time_frame,
                    warmup_bars: 0,
                    bars: 0,
                    indicators: Vec::new(),
                });
            }
            for need in needs.iter_mut().filter(|need| same(need)) {
                need.warmup_bars = need.warmup_bars.max(rule.warmup_bars);
                need.bars = need.bars.max(rule.bars());
                for indicator in rule.indicators() {
                    if !need.indicators.contains(&indicator) {
                        need.indicators.push(indicator);
                    }
                }
            }
        }
        needs
    }

    /// Whether each strike has to be judged for itself (12 §2). Nobody stores the answer.
    pub(super) fn look_at_the_strike(&self) -> bool {
        let mut leaves = self.leaves().into_iter();
        leaves.any(|leaf| leaf.look_at == LookAt::OptionStrike)
    }

    /// The chart with the smallest time frame, and of several the one written first. `None`: there
    /// is no condition.
    pub(super) fn smallest(&self) -> Option<(LookAt, TimeFrame)> {
        let leaves = self.leaves().into_iter();
        let charts = leaves.map(|leaf| (leaf.look_at, leaf.time_frame));
        charts.min_by_key(|(_, time_frame)| time_frame.seconds())
    }

    fn leaves(&self) -> Vec<&Leaf> {
        let leaves = self.members.iter().flat_map(|member| match member {
            Part::Group(group) => group.leaves(),
            Part::Leaf(leaf) => vec![leaf],
        });
        leaves.collect()
    }
}

/// What a group becomes at this member. `None`: the next one is judged (12 §10).
const fn settles(kind: GroupKind, member: Verdict) -> Option<Verdict> {
    match (kind, member) {
        (GroupKind::All, Verdict::Pass) | (GroupKind::Not, Verdict::Fail) => None,
        (GroupKind::Any, Verdict::Fail | Verdict::Skip(_)) => None,
        (GroupKind::Any, Verdict::Pass) => Some(Verdict::Pass),
        (GroupKind::All, Verdict::Fail) | (GroupKind::Not, Verdict::Pass) => Some(Verdict::Fail),
        (GroupKind::All | GroupKind::Not, Verdict::Skip(_)) => Some(member),
    }
}

impl Part {
    /// Writes it down, with all that is in it, as not evaluated.
    fn leave_out(&self, path: &[u16], nodes: &mut Vec<NodeResult>) {
        match self {
            Self::Leaf(leaf) => nodes.push(leaf.node(path, None, Evidence::new())),
            Self::Group(group) => {
                nodes.push(group.node(path));
                for (member, path) in with_paths(&group.members, path) {
                    member.leave_out(&path, nodes);
                }
            }
        }
    }
}

impl Leaf {
    fn judge(&self, moment: &Moment<'_>, path: &[u16], nodes: &mut Vec<NodeResult>) -> Verdict {
        let result = self.rule.as_ref().ok_or(SkipReason::RuleUnsupported);
        let result = result.and_then(|rule| {
            let chart = moment.chart(self.look_at, self.time_frame)?;
            if chart.stored_bars < rule.warmup_bars {
                return Err(SkipReason::InsufficientBars);
            }
            Ok(rule.judge(chart))
        });
        let nothing = |reason| (Verdict::Skip(reason), Evidence::new());
        let (verdict, values) = result.unwrap_or_else(nothing);
        nodes.push(self.node(path, Some(verdict), values));
        verdict
    }

    fn node(&self, path: &[u16], verdict: Option<Verdict>, values: Evidence) -> NodeResult {
        NodeResult {
            path: path.to_vec(),
            node: Node::Condition {
                look_at: self.look_at,
                time_frame: self.time_frame,
                rule_type: self.rule_type.clone(),
                values,
            },
            verdict,
        }
    }
}
