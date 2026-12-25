//! Reads the fee tables: one file for each broker, with a table for each kind of option.

use super::{File, Read, Source, Text};
use intellect_core::enums::Side;
use intellect_core::fees::{Band, Charge, FeeSchedule, Rate};
use intellect_core::num::{Money, NumError, Px};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::str::FromStr;
use toml::Spanned;

/// The fee tables of the two brokers for one kind of option.
#[derive(Debug)]
pub(in crate::registry) struct Fees {
    pub(in crate::registry) ibkr: FeeSchedule,
    pub(in crate::registry) tastytrade: FeeSchedule,
}

/// An amount of a fee. Nobody is paid for an execution, so it is not below zero.
struct Usd(Money);

impl FromStr for Usd {
    type Err = NumError;

    fn from_str(text: &str) -> Result<Self, NumError> {
        let amount = Money::parse(text, "USD")?;
        if amount.micros() < 0 {
            return Err(NumError::OutOfRange);
        }
        Ok(Self(amount))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeeFile {
    #[serde(rename = "version")]
    _version: NonZeroU32,
    schedule: BTreeMap<String, ScheduleEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScheduleEntry {
    commission: CommissionEntry,
    exchange: Vec<ChargeEntry>,
    exercise: ExerciseEntry,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommissionEntry {
    amounts: Spanned<Vec<AmountEntry>>,
    least_per_order: Option<Text<Usd>>,
    most_per_order: Option<Spanned<Text<Usd>>>,
    closing_is_free: bool,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChargeEntry {
    side: Option<Side>,
    amounts: Spanned<Vec<AmountEntry>>,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExerciseEntry {
    amount: Text<Usd>,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AmountEntry {
    below: Option<Text<Px>>,
    per_contract: Option<Text<Usd>>,
    per_million: Option<Text<Usd>>,
}

impl Fees {
    /// `id` is the name of the tables, as it stands in the file of the instrument.
    pub(super) fn read(files: &[(&str, &str)], of: &File, id: &Spanned<String>) -> Read<Self> {
        let schedule = |broker| {
            let file = File::find(files, "fees", broker)?;
            let mut read: FeeFile = file.read()?;
            let reason = format!("{} has no fee schedule {}", file.name, id.get_ref());
            let entry = read.schedule.remove(id.get_ref());
            read_schedule(&file, entry.ok_or_else(|| of.refused(id.span(), reason))?)
        };
        Ok(Self {
            ibkr: schedule("ibkr")?,
            tastytrade: schedule("tastytrade")?,
        })
    }
}

fn read_schedule(file: &File, read: ScheduleEntry) -> Read<FeeSchedule> {
    let commission = read.commission;
    let least = commission.least_per_order.map(|least| least.0.0);
    let most = commission.most_per_order;
    if let Some(most) = &most {
        let fits = least.is_none_or(|least| least.micros() <= most.get_ref().0.0.micros());
        file.check(fits, most.span(), "the most of an order is below its least")?;
    }
    let mut exchange = Vec::new();
    for charge in &read.exchange {
        exchange.push(read_charge(file, charge.side, &charge.amounts)?);
    }
    Ok(FeeSchedule {
        commission: read_charge(file, None, &commission.amounts)?,
        least_per_order: least,
        most_per_order: most.map(|most| most.into_inner().0.0),
        closing_is_free: commission.closing_is_free,
        exchange,
        exercise: read.exercise.amount.0.0,
    })
}

fn read_charge(
    file: &File,
    side: Option<Side>,
    amounts: &Spanned<Vec<AmountEntry>>,
) -> Read<Charge> {
    let mut bands = Vec::new();
    for amount in amounts.get_ref() {
        let rate = match (&amount.per_contract, &amount.per_million) {
            (Some(Text(Usd(amount))), None) => Rate::PerContract(*amount),
            (None, Some(Text(Usd(amount)))) => Rate::PerMillion(*amount),
            _ => {
                let reason = "an amount is either for a contract or for a million";
                return Err(file.refused(amounts.span(), reason));
            }
        };
        let below = amount.below.as_ref().map(|below| below.0);
        bands.push(Band { below, rate });
    }
    Charge::new(side, bands).map_err(|error| file.refused(amounts.span(), error))
}
