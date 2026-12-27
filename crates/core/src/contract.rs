//! The identity of an option, and what is keyed on it (05 §1, §ContractId, §1b).

use crate::id::{TradeId, canonical_text};
use crate::num::{CurrencyCode, Multiplier, Px};
use crate::scope::{AccountRef, OptionClass, ScopeError, UnderlyingId, VenueId};
use crate::stored::{native_id, stored_as_text};
use crate::time::TsNs;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;

/// Why a contract or a venue reference was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContractError {
    /// The text is not `CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT`.
    NotFiveParts,
    /// The class or the underlying.
    Scope(ScopeError),
    /// The expiry is not a calendar date written `YYYYMMDD`.
    NotADate,
    /// The strike is not above zero, or is not written in its one form.
    NotAStrike,
    /// The right is not `C` or `P`.
    NotARight,
    /// The venue's id is empty, so it identifies nothing.
    EmptyNativeId,
    /// The price steps do not cover every price once, or a step is not above zero.
    NotATickGrid,
    /// The last trade has no time, or the settlement lies before it.
    NotSeriesTimes,
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFiveParts => "the contract is not CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT",
            Self::Scope(error) => return error.fmt(f),
            Self::NotADate => "the expiry is not a calendar date written YYYYMMDD",
            Self::NotAStrike => {
                "the strike is not a number above zero, written without needless zeros"
            }
            Self::NotARight => "the right is not C or P",
            Self::EmptyNativeId => "the venue's contract id is empty",
            Self::NotATickGrid => {
                "the price steps need rising bounds on a step of both sides, steps above zero, \
                 and a last step without a bound"
            }
            Self::NotSeriesTimes => "the series needs a last trade time and a settlement after it",
        })
    }
}

impl Error for ContractError {}

/// The expiry date in the exchange time zone, from year 1 to 9999. It holds no time and no zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExpiryDate(u32);

impl FromStr for ExpiryDate {
    type Err = ContractError;

    fn from_str(text: &str) -> Result<Self, ContractError> {
        let number: u32 = text.parse().map_err(|_| ContractError::NotADate)?;
        let (year, month, day) = (number / 10_000, number / 100 % 100, number % 100);
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => 0,
        };
        let date = Self(number);
        let real = (1..=9999).contains(&year) && (1..=days).contains(&day);
        // Reading a number also accepts a plus sign and any count of leading zeros.
        if real && date.to_string() == text {
            Ok(date)
        } else {
            Err(ContractError::NotADate)
        }
    }
}

impl fmt::Display for ExpiryDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Right {
    #[serde(rename = "C")]
    Call,
    #[serde(rename = "P")]
    Put,
}

impl fmt::Display for Right {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Call => "C",
            Self::Put => "P",
        })
    }
}

/// The only identity of an option (REQ-A-015). One contract has one text.
///
/// That the class is listed, and fits the underlying and the expiry, is for the option-series
/// registry to say.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContractId {
    class: OptionClass,
    underlying: UnderlyingId,
    expiry: ExpiryDate,
    strike: Px,
    right: Right,
}

impl ContractId {
    pub fn new(
        class: OptionClass,
        underlying: UnderlyingId,
        expiry: ExpiryDate,
        strike: Px,
        right: Right,
    ) -> Result<Self, ContractError> {
        if strike.micros() <= 0 {
            return Err(ContractError::NotAStrike);
        }
        Ok(Self {
            class,
            underlying,
            expiry,
            strike,
            right,
        })
    }

    pub const fn class(&self) -> &OptionClass {
        &self.class
    }

    pub const fn underlying(&self) -> UnderlyingId {
        self.underlying
    }

    pub const fn expiry(&self) -> ExpiryDate {
        self.expiry
    }

    pub const fn strike(&self) -> Px {
        self.strike
    }

    pub const fn right(&self) -> Right {
        self.right
    }
}

impl FromStr for ContractId {
    type Err = ContractError;

    fn from_str(text: &str) -> Result<Self, ContractError> {
        let parts: Vec<_> = text.split(':').collect();
        let &[class, underlying, expiry, strike, right] = parts.as_slice() else {
            return Err(ContractError::NotFiveParts);
        };
        let class = class.parse().map_err(ContractError::Scope)?;
        let underlying = underlying.parse().map_err(ContractError::Scope)?;
        let expiry = expiry.parse()?;
        let price: Px = strike.parse().map_err(|_| ContractError::NotAStrike)?;
        // A price may be written with zeros that do not count; a strike may not.
        if strike_text(price) != strike {
            return Err(ContractError::NotAStrike);
        }
        let right = match right {
            "C" => Right::Call,
            "P" => Right::Put,
            _ => return Err(ContractError::NotARight),
        };
        Self::new(class, underlying, expiry, price, right)
    }
}

impl fmt::Display for ContractId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let strike = strike_text(self.strike);
        write!(
            f,
            "{}:{}:{}:{strike}:{}",
            self.class, self.underlying, self.expiry, self.right
        )
    }
}

stored_as_text!(ExpiryDate: ToString::to_string, ContractId: ToString::to_string);

/// The text of a price always has a decimal point; a strike has one only before a digit that
/// counts.
fn strike_text(strike: Px) -> String {
    let text = strike.to_string();
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_owned()
}

/// How a venue names a contract, in one version of the mapping. Never an identity (REQ-A-015).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VenueContractRef {
    venue: VenueId,
    #[serde(deserialize_with = "native_id")]
    native_id: String,
    mapping_version: NonZeroU32,
}

impl VenueContractRef {
    pub fn new(
        venue: VenueId,
        native_id: &str,
        mapping_version: NonZeroU32,
    ) -> Result<Self, ContractError> {
        if native_id.is_empty() {
            return Err(ContractError::EmptyNativeId);
        }
        Ok(Self {
            venue,
            native_id: native_id.to_owned(),
            mapping_version,
        })
    }

    pub const fn venue(&self) -> VenueId {
        self.venue
    }

    pub fn native_id(&self) -> &str {
        &self.native_id
    }

    pub const fn mapping_version(&self) -> NonZeroU32 {
        self.mapping_version
    }
}

/// What an account holds. The journal stores the position of the case, so its order is permanent.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Holding {
    Contract(ContractId),
    /// Stock from an exercise or an assignment (09 §5a). Never tradeable.
    DeliveredStock(UnderlyingId),
}

impl fmt::Display for Holding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contract(contract) => contract.fmt(f),
            Self::DeliveredStock(underlying) => write!(f, "STK:{underlying}"),
        }
    }
}

/// The scope of a broker position, of a quarantine and of reconciliation.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExposureKey {
    pub account: AccountRef,
    pub holding: Holding,
}

impl ExposureKey {
    /// The canonical form `venue:environment:account_number:holding`, not masked.
    pub fn full_text(&self) -> String {
        format!("{}:{}", self.account.full_text(), self.holding)
    }
}

/// The canonical form with the account number masked, so it is no key.
impl fmt::Display for ExposureKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.account, self.holding)
    }
}

/// One trade's share of an exposure: the scope of its protection, lots and P&L.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AllocationId {
    pub exposure: ExposureKey,
    pub trade_id: TradeId,
}

impl AllocationId {
    /// The canonical form `exposure#trade`, with the whole account number and the whole id.
    pub fn full_text(&self) -> String {
        let trade_id = canonical_text(self.trade_id.as_bytes());
        format!("{}#{trade_id}", self.exposure.full_text())
    }
}

/// For people only: the account is masked and the trade is its six characters.
impl fmt::Display for AllocationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.exposure, self.trade_id)
    }
}

/// When the settlement value of a series is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Settlement {
    Am,
    Pm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ExerciseStyle {
    European,
    American,
}

/// What one contract delivers at its exercise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deliverable {
    /// The difference to the settlement value (SPXW).
    Cash,
    /// Shares of the underlying (SPY, QQQ).
    Shares(NonZeroU32),
}

/// The step of all prices below a bound, down to the bound of the tier before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickTier {
    /// `None` in the last tier only, which has no upper end.
    pub below: Option<Px>,
    pub tick: Px,
}

/// The price steps of a series (11 §2). Every price from zero on lies in exactly one tier. A bound
/// is a step of the tier below it and of the tier above it, so a price that is rounded up to it is
/// on a step there too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickGrid(Vec<TickTier>);

impl TickGrid {
    pub fn new(tiers: Vec<TickTier>) -> Result<Self, ContractError> {
        // Where the next tier starts; `None` after the tier without an upper end.
        let mut start = Some(0);
        for tier in &tiers {
            let tick = tier.tick.micros();
            let end = tier.below.map(Px::micros);
            let fits = |start| {
                tick > 0
                    && start % tick == 0
                    && end.is_none_or(|end| end > start && end % tick == 0)
            };
            if !start.is_some_and(fits) {
                return Err(ContractError::NotATickGrid);
            }
            start = end;
        }
        match start {
            None => Ok(Self(tiers)),
            Some(_) => Err(ContractError::NotATickGrid),
        }
    }

    pub fn tiers(&self) -> &[TickTier] {
        &self.0
    }

    /// The step at this price. `None` for a price below zero.
    pub fn tick(&self, price: Px) -> Option<Px> {
        self.step_at(price).map(|(tick, _)| Px::from_micros(tick))
    }

    /// The price itself when it is on a step, else the next step below it: for the limit of an
    /// entry and the rungs of a stop ladder (REQ-MD-008). `None` for a price below zero.
    pub fn down(&self, price: Px) -> Option<Px> {
        let (_, above) = self.step_at(price)?;
        Some(Px::from_micros(price.micros() - above))
    }

    /// The price itself when it is on a step, else the next step above it: for the sell order of a
    /// target (REQ-MD-008). `None` for a price below zero, or when no number can hold the step.
    pub fn up(&self, price: Px) -> Option<Px> {
        let (tick, above) = self.step_at(price)?;
        let missing = if above == 0 { 0 } else { tick - above };
        price.micros().checked_add(missing).map(Px::from_micros)
    }

    /// The step of the tier that a price lies in, and how far the price is above such a step.
    fn step_at(&self, price: Px) -> Option<(i64, i64)> {
        let holds = |tier: &&TickTier| tier.below.is_none_or(|below| price < below);
        let tick = self.0.iter().find(holds)?.tick.micros();
        (price.micros() >= 0).then(|| (tick, price.micros() % tick))
    }
}

/// When a series stops trading, and when its settlement value is taken. The first is the cut-off
/// that every rule about its close reads (11 §1). Neither can be missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeriesTimes {
    last_trade: TsNs,
    settlement: TsNs,
}

impl SeriesTimes {
    pub fn new(last_trade: TsNs, settlement: TsNs) -> Result<Self, ContractError> {
        if last_trade.0 > 0 && settlement.0 >= last_trade.0 {
            Ok(Self {
                last_trade,
                settlement,
            })
        } else {
            Err(ContractError::NotSeriesTimes)
        }
    }

    pub const fn last_trade(self) -> TsNs {
        self.last_trade
    }

    pub const fn settlement(self) -> TsNs {
        self.settlement
    }
}

/// How a venue writes the contracts of a series, in one version of the mapping. The adapter of the
/// venue fills it in; what comes out is the native id of a [`VenueContractRef`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolTemplate {
    pub venue: VenueId,
    pub mapping_version: NonZeroU32,
    pub template: String,
}

/// One version of the record of an option series, which is all contracts of one class and expiry.
/// A change is a new version; a version is never edited (REQ-A-030).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionSeries {
    pub class: OptionClass,
    pub expiry: ExpiryDate,
    pub series_version: NonZeroU32,
    /// What the series settles against.
    pub underlying: UnderlyingId,
    pub currency: CurrencyCode,
    pub multiplier: Multiplier,
    pub settlement: Settlement,
    pub exercise_style: ExerciseStyle,
    pub times: SeriesTimes,
    pub deliverable: Deliverable,
    pub tick_grid: TickGrid,
    /// Of one venue the highest mapping version is in use.
    pub symbology: Vec<SymbolTemplate>,
}

#[cfg(test)]
mod tests {
    use super::ContractError::{
        EmptyNativeId, NotADate, NotARight, NotAStrike, NotATickGrid, NotFiveParts, NotSeriesTimes,
    };
    use super::*;
    use crate::enums::Environment;
    use crate::reason::ReasonCode;
    use proptest::prelude::*;
    use proptest::sample::select;
    use std::collections::HashSet;

    fn contract(text: &str) -> ContractId {
        text.parse().unwrap()
    }

    fn refused(text: &str, error: ContractError) {
        assert_eq!(text.parse::<ContractId>(), Err(error), "{text:?}");
    }

    /// Strikes with few decimals, whole strikes (where the zeros of the text matter) and the
    /// whole range.
    fn every_strike() -> impl Strategy<Value = i64> {
        let whole = (1..=20_000_i64).prop_map(|dollars| dollars * 1_000_000);
        prop_oneof![Just(i64::MAX), 1..=20_000_000_i64, whole, 1..=i64::MAX]
    }

    proptest! {
        #[test]
        fn t_a_015_a_contract_round_trips(
            class in select(vec!["SPXW", "SPX", "SPY", "SPY1", "QQQ", "A", "000000"]),
            underlying in select(vec![UnderlyingId::Spx, UnderlyingId::Spy, UnderlyingId::Qqq]),
            (year, month, day) in (1..=9999_u32, 1..=12_u32, 1..=28_u32),
            micros in every_strike(),
            right in select(vec![Right::Call, Right::Put]),
        ) {
            let class: OptionClass = class.parse().unwrap();
            let expiry = ExpiryDate(year * 10_000 + month * 100 + day);
            let strike = Px::from_micros(micros);
            let id = ContractId::new(class.clone(), underlying, expiry, strike, right).unwrap();
            prop_assert_eq!(id.to_string().parse(), Ok(id.clone()));
            prop_assert_eq!(id.class(), &class);
            prop_assert_eq!(id.underlying(), underlying);
            prop_assert_eq!(id.expiry(), expiry);
            prop_assert_eq!(id.strike(), strike);
            prop_assert_eq!(id.right(), right);
        }
    }

    #[test]
    fn t_a_015_the_text_is_class_underlying_expiry_strike_right() {
        let id = ContractId::new(
            "SPXW".parse().unwrap(),
            UnderlyingId::Spx,
            ExpiryDate(20_261_112),
            Px::from_micros(5_900_000_000),
            Right::Call,
        );
        assert_eq!(id.unwrap().to_string(), "SPXW:SPX:20261112:5900:C");
        assert_eq!(contract("QQQ:QQQ:20261112:500:P").right(), Right::Put);
    }

    #[test]
    fn t_a_038_every_part_makes_another_contract() {
        let all = [
            "SPXW:SPX:20261218:5900:C",
            // The AM monthly, and an adjusted class.
            "SPX:SPX:20261218:5900:C",
            "SPY:SPY:20261218:590:C",
            "SPY1:SPY:20261218:590:C",
            "SPXW:SPY:20261218:5900:C",
            "SPXW:SPX:20261217:5900:C",
            "SPXW:SPX:20261218:5905:C",
            "SPXW:SPX:20261218:5900:P",
        ];
        assert_eq!(HashSet::from(all.map(contract)).len(), all.len());
    }

    #[test]
    fn t_a_040_a_strike_has_one_text() {
        for (text, micros) in [
            ("5900", 5_900_000_000),
            ("5902.5", 5_902_500_000),
            ("590.5", 590_500_000),
            ("21.5", 21_500_000),
            ("0.05", 50_000),
            ("0.000001", 1),
            ("9223372036854.775807", i64::MAX),
        ] {
            let text = format!("SPY:SPY:20261112:{text}:P");
            let id = contract(&text);
            assert_eq!(id.strike(), Px::from_micros(micros));
            assert_eq!(id.to_string(), text);
        }
        for strike in [
            "5900.0",
            "5900.00",
            "590.50",
            "5900.",
            ".5",
            "05900",
            "00.5",
            "+5900",
            "-5900",
            "5,900",
            "0",
            "-0",
            "590.1234567",
            "590.0000000",
            "9223372036854.775808",
            "5e3",
            " 5900",
            "5900 ",
            "",
        ] {
            refused(&format!("SPY:SPY:20261112:{strike}:P"), NotAStrike);
        }
        for micros in [0, -1] {
            let part = contract("SPY:SPY:20261112:590:P");
            let strike = Px::from_micros(micros);
            let id = ContractId::new(part.class, part.underlying, part.expiry, strike, part.right);
            assert_eq!(id, Err(NotAStrike));
        }
    }

    #[test]
    fn t_a_041_an_underlying_or_a_class_outside_the_form_is_out_of_scope() {
        for (text, kind, value) in [
            ("SPXW:VIX:20261112:5900:C", "underlying", "VIX"),
            ("ES:ES:20261112:5900:C", "underlying", "ES"),
            ("SPXW:spx:20261112:5900:C", "underlying", "spx"),
            ("spxw:SPX:20261112:5900:C", "option class", "spxw"),
            (" SPXW:SPX:20261112:5900:C", "option class", " SPXW"),
            (":SPX:20261112:5900:C", "option class", ""),
        ] {
            let value = value.to_owned();
            let error = ScopeError::OutOfScope { kind, value };
            assert_eq!(error.reason(), Some(ReasonCode::OutOfScope));
            let carried = ContractError::Scope(error.clone());
            assert_eq!(carried.to_string(), error.to_string());
            refused(text, carried);
        }
    }

    #[test]
    fn a_text_with_another_shape_or_right_is_refused() {
        for text in [
            "",
            "SPX:20261112:5900:C",
            "SPXW:SPX:20261112:5900",
            "SPXW:SPX:20261112:5900:C:",
            ":SPXW:SPX:20261112:5900:C",
        ] {
            refused(text, NotFiveParts);
        }
        for right in ["", "c", "p", "CALL", "X", "C ", " P"] {
            refused(&format!("SPXW:SPX:20261112:5900:{right}"), NotARight);
        }
    }

    #[test]
    fn an_expiry_is_a_real_date() {
        const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (year, leap) in [
            (0, None),
            (1, Some(false)),
            (1900, Some(false)),
            (2000, Some(true)),
            (2026, Some(false)),
            (2028, Some(true)),
            (9999, Some(false)),
            (10_000, None),
        ] {
            for (month, day) in (0..=13).flat_map(|m| (0..=32).map(move |d| (m, d))) {
                let text = format!("{year:04}{month:02}{day:02}");
                let days = (1..=12).contains(&month).then(|| DAYS[month - 1]);
                let last = days.zip(leap).map(|(days, leap)| {
                    let extra = leap && month == 2;
                    days + u32::from(extra)
                });
                let real = last.is_some_and(|last| (1..=last).contains(&day));
                let shown = text.parse().map(|date: ExpiryDate| date.to_string());
                assert_eq!(shown, if real { Ok(text) } else { Err(NotADate) });
            }
        }
        for text in ["", "2026111", "+2021111", "020261112", "2026-1-1"] {
            assert_eq!(text.parse::<ExpiryDate>(), Err(NotADate), "{text:?}");
        }
        refused("SPXW:SPX:20260229:5900:C", NotADate);
    }

    /// Pairs of bound and step, in micros; a bound of 0 stands for none.
    fn grid(tiers: &[(i64, i64)]) -> Result<TickGrid, ContractError> {
        let tier = |&(below, tick): &(i64, i64)| TickTier {
            below: (below != 0).then_some(Px::from_micros(below)),
            tick: Px::from_micros(tick),
        };
        TickGrid::new(tiers.iter().map(tier).collect())
    }

    #[test]
    fn a_tick_grid_covers_every_price_once() {
        for tiers in [
            &[(0, 10_000)][..],
            &[(3_000_000, 50_000), (0, 100_000)],
            &[(1_000_000, 10_000), (3_000_000, 50_000), (0, 100_000)],
        ] {
            assert_eq!(grid(tiers).unwrap().tiers().len(), tiers.len());
        }
        for tiers in [
            &[][..],
            // No step, or none above zero.
            &[(3_000_000, 0), (0, 100_000)],
            &[(3_000_000, 50_000), (0, 0)],
            &[(0, -10_000)],
            // Prices without a tier, and prices with two.
            &[(3_000_000, 50_000)],
            &[(0, 50_000), (0, 100_000)],
            &[(0, 50_000), (3_000_000, 100_000), (0, 100_000)],
            &[(3_000_000, 50_000), (3_000_000, 100_000), (0, 100_000)],
            &[(3_000_000, 50_000), (2_000_000, 100_000), (0, 100_000)],
            &[(-3_000_000, 50_000), (0, 100_000)],
            // A bound beside the steps of the tier below it, and of the one above it.
            &[(3_010_000, 50_000), (0, 10_000)],
            &[(3_050_000, 50_000), (0, 100_000)],
        ] {
            assert_eq!(grid(tiers), Err(NotATickGrid), "{tiers:?}");
        }
    }

    /// The price steps of 11 §2: those of SPXW, and those of SPY and QQQ.
    fn spxw_and_spy() -> [TickGrid; 2] {
        [&[(3_000_000, 50_000), (0, 100_000)][..], &[(0, 10_000)]].map(|tiers| grid(tiers).unwrap())
    }

    #[test]
    fn t_md_008_a_price_goes_to_a_step_of_the_band_it_ends_in() {
        let [spxw, spy] = spxw_and_spy();
        let price = |text: &str| text.parse::<Px>().unwrap();
        for (grid, from, down, up) in [
            (&spxw, "2.41", "2.4", "2.45"),
            // Rounded up it ends on the bound, which is a step of both bands.
            (&spxw, "2.99", "2.95", "3"),
            (&spxw, "3", "3", "3"),
            (&spxw, "3.05", "3", "3.1"),
            // The target of the worked example in 09 §7.
            (&spxw, "4.12", "4.1", "4.2"),
            (&spxw, "0.04", "0", "0.05"),
            (&spy, "4.12", "4.12", "4.12"),
            (&spy, "4.120001", "4.12", "4.13"),
        ] {
            let from = price(from);
            assert_eq!(grid.down(from), Some(price(down)), "{from}");
            assert_eq!(grid.up(from), Some(price(up)), "{from}");
        }
    }

    #[test]
    fn t_md_008_every_price_goes_to_the_nearest_step_on_its_side() {
        // The steps of SPXW up to 6.00, written out without the code under test.
        let low = (0..60).map(|step| step * 50_000);
        let steps: Vec<i64> = low.chain((30..=60).map(|step| step * 100_000)).collect();
        let [spxw, _] = spxw_and_spy();
        for micros in (0..=6_000_000).step_by(5_000) {
            let price = Px::from_micros(micros);
            let down = steps.iter().rfind(|step| **step <= micros).unwrap();
            let up = steps.iter().find(|step| **step >= micros).unwrap();
            assert_eq!(spxw.down(price), Some(Px::from_micros(*down)), "{price}");
            assert_eq!(spxw.up(price), Some(Px::from_micros(*up)), "{price}");
        }
    }

    #[test]
    fn t_l_014_a_price_on_a_step_never_changes() {
        // In V1 the floats made 2.35 of 2.40.
        for (grid, tick) in spxw_and_spy().iter().zip([50_000, 10_000]) {
            for micros in (0..=3_000_000).step_by(tick) {
                let price = Px::from_micros(micros);
                assert_eq!(grid.down(price), Some(price), "{price}");
                assert_eq!(grid.up(price), Some(price), "{price}");
            }
        }
    }

    #[test]
    fn a_price_below_zero_or_beyond_the_last_step_is_not_rounded() {
        let [spxw, _] = spxw_and_spy();
        let (negative, highest) = (Px::from_micros(-1), Px::from_micros(i64::MAX));
        assert_eq!((spxw.down(negative), spxw.up(negative)), (None, None));
        let last_step = Px::from_micros(i64::MAX / 100_000 * 100_000);
        assert_eq!(
            (spxw.down(highest), spxw.up(highest)),
            (Some(last_step), None)
        );
    }

    #[test]
    fn a_series_has_its_cut_off_and_its_settlement() {
        let times = |last, settlement| SeriesTimes::new(TsNs(last), TsNs(settlement));
        // SPXW settles at its last trade; the monthly SPX on the morning after it.
        for (last, settlement) in [(1, 1), (5, 9)] {
            let times = times(last, settlement).unwrap();
            assert_eq!(times.last_trade(), TsNs(last));
            assert_eq!(times.settlement(), TsNs(settlement));
        }
        for (last, settlement) in [(0, 0), (0, 5), (-1, 5), (5, 4), (5, 0)] {
            assert_eq!(times(last, settlement), Err(NotSeriesTimes));
        }
    }

    #[test]
    fn a_venue_reference_keeps_the_text_of_the_venue() {
        let version = NonZeroU32::new(2).unwrap();
        let native = ".SPXW261112C5900";
        let reference = VenueContractRef::new(VenueId::Tastytrade, native, version).unwrap();
        assert_eq!(reference.venue(), VenueId::Tastytrade);
        assert_eq!(reference.native_id(), native);
        assert_eq!(reference.mapping_version(), version);
        let empty = VenueContractRef::new(VenueId::Ibkr, "", version);
        assert_eq!(empty, Err(EmptyNativeId));
    }

    #[test]
    fn keys_differ_in_every_part_and_never_show_the_account_number() {
        let key = |environment, holding| ExposureKey {
            account: AccountRef::new(VenueId::Ibkr, environment, "DU1234567").unwrap(),
            holding,
        };
        let option = Holding::Contract(contract("SPY:SPY:20261112:590.5:C"));
        let stock = Holding::DeliveredStock(UnderlyingId::Spy);
        let trade = |last| {
            let bytes = [0, 0, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, 0, 0, 0, 0, last];
            TradeId::from_bytes(bytes).unwrap()
        };
        let mut allocations = HashSet::new();
        for (exposure, shown) in [
            (
                key(Environment::Paper, option.clone()),
                "ibkr:paper:••••4567:SPY:SPY:20261112:590.5:C",
            ),
            (
                key(Environment::Live, option),
                "ibkr:live:••••4567:SPY:SPY:20261112:590.5:C",
            ),
            (
                key(Environment::Paper, stock),
                "ibkr:paper:••••4567:STK:SPY",
            ),
        ] {
            assert_eq!(exposure.to_string(), shown);
            let full = shown.replace("••••4567", "DU1234567");
            assert_eq!(exposure.full_text(), full);
            for (last, characters) in [(1, "T-000001"), (2, "T-000002")] {
                let exposure = exposure.clone();
                let trade_id = trade(last);
                let id = AllocationId { exposure, trade_id };
                assert_eq!(id.to_string(), format!("{shown}#{characters}"));
                let uuid = format!("00000000-0000-7000-8000-00000000000{last}");
                assert_eq!(id.full_text(), format!("{full}#{uuid}"));
                assert!(!format!("{id:?}").contains("1234567"));
                allocations.insert(id);
            }
        }
        assert_eq!(allocations.len(), 6);
    }
}
