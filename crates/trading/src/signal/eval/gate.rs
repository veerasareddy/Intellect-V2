//! The gates of a strategy that are made of conditions, and their presets (12 §3).

use super::{Catalogue, Conditions, Group, Limits, Member, Refused, Why};
use super::{evaluate, not_valid, refused, with_paths};
use intellect_core::contract::Right;
use intellect_core::market_types::{ChartNeed, MarketSnapshot};
use intellect_core::reason::{EvidenceValue, Reason};
use intellect_core::rule::LookAt;
use intellect_core::signal_types::{Gate, GateRecord, GroupKind, Verdict};
use serde::Deserialize;
use std::error::Error;
use std::fmt;

const SHIPPED: &str = include_str!("../../../../../content/rules/presets.toml");

/// A gate as a definition writes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleGate {
    pub preset: Preset,
    /// `None` when the gate is off.
    pub condition: Option<Group>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Preset {
    /// The gate is not evaluated.
    Off,
    Standard,
    Strict,
    Custom,
}

impl fmt::Display for Preset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Off => "OFF",
            Self::Standard => "STANDARD",
            Self::Strict => "STRICT",
            Self::Custom => "CUSTOM",
        })
    }
}

/// The conditions with which a gate starts when its preset is chosen.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presets {
    pub only_if: OnlyIf,
    /// One for both sides (12 §6).
    pub confirm: PresetConditions,
}

/// The put side is written, and never turned round from the call side (12 §10).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnlyIf {
    pub call: PresetConditions,
    pub put: PresetConditions,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetConditions {
    pub standard: Group,
    pub strict: Group,
}

/// Why the file of the presets was refused. The engine does not start with such a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetsError(String);

impl fmt::Display for PresetsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "content/rules/presets.toml: {}", self.0)
    }
}

impl Error for PresetsError {}

impl Presets {
    /// Those that ship inside the app.
    pub fn shipped(catalogue: &Catalogue) -> Result<Self, PresetsError> {
        Self::read(SHIPPED, catalogue)
    }

    pub(super) fn read(text: &str, catalogue: &Catalogue) -> Result<Self, PresetsError> {
        let presets: Self =
            toml::from_str(text).map_err(|error| PresetsError(error.to_string()))?;
        // The limits are the owner's, and hold for the definitions.
        let limits = Limits {
            group_depth: u32::MAX,
            conditions: u32::MAX,
        };
        for (name, own, right) in [
            ("only_if.call", &presets.only_if.call, Some(Right::Call)),
            ("only_if.put", &presets.only_if.put, Some(Right::Put)),
            ("confirm", &presets.confirm, None),
        ] {
            for (preset, tree) in [
                (Preset::Standard, &own.standard),
                (Preset::Strict, &own.strict),
            ] {
                let gate = RuleGate {
                    preset,
                    condition: Some(tree.clone()),
                };
                let good = match right {
                    Some(right) => presets.check_only_if(right, &gate, catalogue, limits),
                    None => presets.check_confirm(&gate, catalogue, limits),
                };
                good.map_err(|why| PresetsError(format!("{name} {preset}: {why}")))?;
            }
        }
        Ok(presets)
    }

    /// The rules for one side of "Only if". They look at instruments: a condition on the strike
    /// belongs to Confirm.
    pub fn check_only_if(
        &self,
        right: Right,
        gate: &RuleGate,
        catalogue: &Catalogue,
        limits: Limits,
    ) -> Result<(), GateError> {
        let own = match right {
            Right::Call => &self.only_if.call,
            Right::Put => &self.only_if.put,
        };
        let allowed = |look_at| look_at != LookAt::OptionStrike;
        check(own, allowed, gate, catalogue, limits)
    }

    /// The rules for "Confirm". They look at the strike and at nothing else (12 §6).
    pub fn check_confirm(
        &self,
        gate: &RuleGate,
        catalogue: &Catalogue,
        limits: Limits,
    ) -> Result<(), GateError> {
        let allowed = |look_at| look_at == LookAt::OptionStrike;
        check(&self.confirm, allowed, gate, catalogue, limits)
    }
}

fn check(
    own: &PresetConditions,
    allowed: fn(LookAt) -> bool,
    gate: &RuleGate,
    catalogue: &Catalogue,
    limits: Limits,
) -> Result<(), GateError> {
    let tree = match (gate.preset, &gate.condition) {
        (Preset::Off, None) => return Ok(()),
        (Preset::Off, Some(_)) => return Err(GateError::OffWithConditions),
        (_, None) => return Err(GateError::NoCondition),
        (_, Some(tree)) => tree,
    };
    let good = catalogue.check(tree, limits);
    good.map_err(GateError::Conditions)?;
    if let Some(wrong) = looks_elsewhere(tree, &[], allowed) {
        return Err(GateError::Conditions(wrong));
    }
    // Compared by what is judged: a level may be written as 20 and as "20.0".
    let is = |own: &Group| catalogue.compile(tree) == catalogue.compile(own);
    let same = match gate.preset {
        Preset::Standard => is(&own.standard),
        Preset::Strict => is(&own.strict),
        Preset::Off | Preset::Custom => true,
    };
    same.then_some(()).ok_or(GateError::Renamed(gate.preset))
}

/// The first condition that looks at something which its gate may not look at.
fn looks_elsewhere(tree: &Group, path: &[u16], allowed: fn(LookAt) -> bool) -> Option<Refused> {
    let mut members = with_paths(&tree.members, path);
    members.find_map(|(member, path)| match member {
        Member::Group(group) => looks_elsewhere(group, &path, allowed),
        Member::Condition(condition) => {
            let look_at = condition.look_at;
            (!allowed(look_at)).then(|| refused(&path, Why::LookAt(look_at)))
        }
    })
}

/// Why Validate refuses a gate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GateError {
    Conditions(Refused),
    /// It is not off, and nothing says what it asks for.
    NoCondition,
    OffWithConditions,
    /// It has the name of a preset and other conditions.
    Renamed(Preset),
}

impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conditions(refused) => refused.fmt(f),
            Self::NoCondition => f.write_str("There is no condition. Add one, or turn it OFF"),
            Self::OffWithConditions => {
                f.write_str("It is OFF and has conditions. Take them out, or choose CUSTOM")
            }
            Self::Renamed(preset) => {
                write!(f, "The conditions are not those of {preset}. Choose CUSTOM")
            }
        }
    }
}

impl Error for GateError {}

impl GateError {
    /// `strategy` is the id of the definition, and `gate` the field of it, `only_if.call` or
    /// `confirm`.
    pub fn reason(&self, strategy: &str, gate: &str) -> Reason {
        match self {
            Self::Conditions(refused) => refused.reason(strategy, &format!("{gate}.condition")),
            other => not_valid(strategy, format!("{gate}.preset"), other),
        }
    }
}

/// A gate, ready to be judged. Like [`Conditions`] it is made of what Validate has passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateRules {
    pub(in crate::signal) preset: Preset,
    pub(in crate::signal) conditions: Conditions,
}

impl GateRules {
    /// A gate that is not off and asks for nothing is refused here too, also when it was stored
    /// before (12 §6).
    pub fn compile(catalogue: &Catalogue, gate: &RuleGate) -> Result<Self, GateError> {
        let nothing = Group {
            group: GroupKind::All,
            members: Vec::new(),
        };
        let conditions = catalogue.compile(gate.condition.as_ref().unwrap_or(&nothing));
        if gate.preset != Preset::Off && conditions.leaves().is_empty() {
            return Err(GateError::NoCondition);
        }
        Ok(Self {
            preset: gate.preset,
            conditions,
        })
    }

    /// What has to be kept ready for it.
    pub fn needs(&self) -> Vec<ChartNeed> {
        self.conditions.needs()
    }

    /// Judges it as "Only if", on the instruments. Confirm has data rules too, and judges itself.
    pub(in crate::signal) fn judge(&self, market: &MarketSnapshot) -> GateRecord {
        let (verdict, conditions) = match self.preset {
            Preset::Off => (Verdict::Pass, Vec::new()),
            _ => evaluate(&self.conditions, market, None),
        };
        let preset = EvidenceValue::Text(self.preset.to_string());
        GateRecord {
            gate: Gate::StrategyRules,
            verdict,
            values: [("preset".to_owned(), preset)].into(),
            conditions,
        }
    }
}
