//! What the Dashboard and the risk settings show beside the trades (19 §4): whether an entry could
//! be made now, the brokers, and the loss counted today with its limits. The loss and the capital
//! are those of the RiskAuthority (30 §3, §4). Nothing is worked out again here.

#[cfg(test)]
mod tests;

use crate::envelope::ShownReason;
use crate::read::trades::{AccountView, percent};
use crate::types::market::{FeedHealth, HistoryReadiness, InstrumentReadiness};
use crate::types::system::{
    AccountCapital, AccountLoss, BookLoss, Needed, PerBook, ReadinessItem, RiskCapital,
    RiskSettings, Venue, VenueState, Venues,
};
use crate::types::text::{Masked, Text, Word};
use intellect_core::config::SettingValue;
use intellect_core::enums::{Environment, FeedQuality};
use intellect_core::num::{CurrencyCode, Money, Pct};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, InstrumentId, UnderlyingId, VenueId};
use std::collections::BTreeMap;

/// The loss counted today of the accounts of one environment, or of its Dry Run book, as the
/// RiskAuthority holds it against the limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountedLoss {
    pub environment: Environment,
    pub is_dry: bool,
    /// Over all of them. `None` when nobody can say it.
    pub loss: Option<Money>,
    pub accounts: Vec<(AccountRef, Option<Money>)>,
}

/// `risk.max_daily_loss_owner` and `risk.max_daily_loss_account`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LossLimits {
    pub owner: Money,
    /// Zero is no limit here (18).
    pub account: Money,
}

/// Each message of the topic `risk`. Without an account nothing is lost.
pub fn risk(
    losses: &[CountedLoss],
    environment: Environment,
    limits: LossLimits,
) -> PerBook<BookLoss> {
    let of = |is_dry| {
        let mut own = losses.iter();
        let own = own.find(|it| (it.environment, it.is_dry) == (environment, is_dry));
        let nothing = Money::from_micros(0, CurrencyCode::Usd);
        let loss = own.map_or(Some(nothing), |it| it.loss);
        let accounts = own.map_or(&[][..], |it| &it.accounts).iter();
        let accounts = accounts.map(|(account, loss)| AccountLoss {
            account: Masked(account.clone()),
            loss: loss.map(Into::into),
            limit: (limits.account.micros() != 0).then(|| limits.account.into()),
        });
        BookLoss {
            loss: loss.map(Into::into),
            limit: limits.owner.into(),
            used_pct: loss
                .and_then(|loss| percent(loss.micros(), limits.owner.micros()))
                .map(Text),
            accounts: accounts.collect(),
        }
    };
    PerBook {
        real: of(false),
        dry_run: of(true),
    }
}

/// The answer to `risk.settings`.
pub fn risk_settings(
    values: BTreeMap<String, SettingValue>,
    view: Option<&AccountView>,
    environment: Environment,
) -> RiskSettings {
    let capitals = view.map_or(&[][..], |view| &view.capitals).iter();
    let own = capitals.filter(|(account, _)| account.environment() == environment);
    let accounts = own.map(|(account, capital)| AccountCapital {
        account: Masked(account.clone()),
        risk_capital: match capital {
            Ok(capital) => RiskCapital::Value((*capital).into()),
            Err(reason) => RiskCapital::Unknown(reason.clone().into()),
        },
    });
    RiskSettings {
        values,
        accounts: accounts.collect(),
    }
}

/// The answer to `venues.list`: no broker is linked in this build. `view` is that of a core that
/// plays a session, and its venue is the simulator, which is always `READY` while it is loaded (19).
pub fn venues(view: Option<&AccountView>) -> Venues {
    let brokers = [VenueId::Ibkr, VenueId::Tastytrade].map(|id| Venue {
        id: Word(id),
        state: None,
        accounts: Vec::new(),
    });
    let played = view.and_then(|view| {
        let id = view.venue?;
        let own = view.accounts.iter().filter(|it| it.venue() == id);
        Some(Venue {
            id: Word(id),
            state: Some(VenueState::Ready),
            accounts: own.cloned().map(Into::into).collect(),
        })
    });
    Venues {
        venues: brokers.into_iter().chain(played).collect(),
    }
}

/// The lights of the Dashboard. The engine is ready, or nobody could ask it, and no broker is
/// linked.
pub fn readiness(feeds: &FeedHealth, history: &HistoryReadiness) -> Vec<ReadinessItem> {
    let engine = ReadinessItem {
        needed: Needed::Engine,
        missing: None,
    };
    let feeds = feeds.instruments.iter().filter_map(|it| {
        Some(ReadinessItem {
            needed: Needed::Feed(Text(UnderlyingId::try_from(it.symbol.0).ok()?)),
            missing: not_live(it.symbol.0, it.quality.0),
        })
    });
    let history = history.instruments.iter().filter_map(|it| {
        Some(ReadinessItem {
            needed: Needed::OptionHistory(Text(UnderlyingId::try_from(it.symbol.0).ok()?)),
            missing: not_filled(it),
        })
    });
    [engine].into_iter().chain(feeds).chain(history).collect()
}

fn not_live(instrument: InstrumentId, feed: FeedQuality) -> Option<ShownReason> {
    let evidence = [
        ("instrument", EvidenceValue::Text(instrument.to_string())),
        ("feed", EvidenceValue::Text(feed.to_string())),
    ];
    let is_live = feed == FeedQuality::Live;
    (!is_live).then(|| Reason::new(ReasonCode::FeedStale, evidence).into())
}

fn not_filled(readiness: &InstrumentReadiness) -> Option<ShownReason> {
    let share = |pct: Option<Pct>| pct.map_or(EvidenceValue::Absent, EvidenceValue::Percent);
    let ready = readiness.ready_pct.as_ref().map(|pct| pct.0);
    let evidence = [
        (
            "instrument",
            EvidenceValue::Text(readiness.symbol.0.to_string()),
        ),
        ("ready_pct", share(ready)),
        ("gate_pct", share(Some(readiness.gate_pct.0))),
    ];
    let is_open = readiness.entries_open;
    (!is_open).then(|| Reason::new(ReasonCode::HistoryNotReady, evidence).into())
}
