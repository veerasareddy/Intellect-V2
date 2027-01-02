//! The settings that an open trade exits by: those of the version under which it was proposed,
//! whatever the owner has changed since (13 §4, REQ-CFG-005).

use intellect_core::config::{Defined, MANIFEST, PerShield, Settings, fields};
use intellect_core::enums::Shield;
use intellect_core::signal_types::StrategyRef;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use trading::account::{LadderSettings, MaxHoldAction, ShieldSettings, SoftStop};

/// The settings of each version under which this run has taken an entry, and of those that the start
/// has brought. None is let go of: a late fill can open a trade again that has ended.
pub(super) struct Values {
    of: BTreeMap<u64, Settings>,
    /// As this build ships them.
    shipped: Settings,
    /// The versions whose absence was said.
    missed: RefCell<BTreeSet<u64>>,
    /// The strategies that hold to settlement what ends in cash. What a version says stays so.
    holding: Vec<StrategyRef>,
}

impl Values {
    /// `None` when a setting of this build has no shipped value.
    pub fn new(of: BTreeMap<u64, Settings>) -> Option<Self> {
        let shipped = fields(MANIFEST, &Defined::default()).into_iter();
        let shipped = shipped.map(|field| (field.id, field.default)).collect();
        Some(Self {
            of,
            shipped: Settings::of(&shipped)?,
            missed: RefCell::default(),
            holding: Vec::new(),
        })
    }

    pub fn hold(&mut self, strategy: StrategyRef) {
        if !self.holds(&strategy) {
            self.holding.push(strategy);
        }
    }

    /// `lane.{lane}.hold_to_cash_settlement`. A strategy that nobody has named does not hold, so
    /// the window sells its position (13 §5d).
    pub fn holds(&self, strategy: &StrategyRef) -> bool {
        self.holding.contains(strategy)
    }

    /// The first ones under a number stay the right ones. A value that waits comes into force later
    /// under the same number, but none that is read here waits: each `shield.*` and `ladder.*` is
    /// `NEXT_TRADE`, and so are `expiry.liquidation_offset_min` and
    /// `trade.cancel_entry_remainder_on_flat` (18 §Activation).
    pub fn keep(&mut self, version: u64, settings: &Settings) {
        let kept = self.of.entry(version);
        kept.or_insert_with(|| settings.clone());
    }

    /// Protection never stops because a version is missing. It goes on with the shipped values then,
    /// and the log says so once.
    fn at(&self, version: u64) -> &Settings {
        self.of.get(&version).unwrap_or_else(|| {
            if self.missed.borrow_mut().insert(version) {
                tracing::error!(
                    "the settings of version {version} are missing. The trades that were made under \
                     it are protected by the shipped values, not by those they were entered with"
                );
            }
            &self.shipped
        })
    }

    #[cfg(test)]
    pub fn missed(&self) -> Vec<u64> {
        self.missed.borrow().iter().copied().collect()
    }

    pub fn ladder(&self, version: u64) -> LadderSettings {
        let settings = self.at(version);
        LadderSettings {
            fresh_bid_max_age: settings.shield_fresh_bid_max_age_s,
            ticks_below_bid: settings.ladder_ticks_below_bid,
            rung_interval: Duration::from_millis(settings.ladder_rung_interval_ms.into()),
            reprices: settings.ladder_reprices,
        }
    }

    /// `trade.cancel_entry_remainder_on_flat` of the version under which the trade was planned.
    pub fn cancels_remainder(&self, version: u64) -> bool {
        self.at(version).trade_cancel_entry_remainder_on_flat
    }
    /// How long before the last close of a contract the window opens in which it is sold.
    pub fn liquidation_offset(&self, version: u64) -> Duration {
        self.at(version).expiry_liquidation_offset_min
    }

    pub fn shield(&self, version: u64, shield: Shield) -> ShieldSettings {
        let all = self.at(version);
        let is_on = |switch: &PerShield<bool>| *switch.of(shield);
        let custom = *all.shield_max_hold_custom_pct.of(shield);
        ShieldSettings {
            hard_stop: *all.shield_hard_stop_pct.of(shield),
            // The range of the setting lies inside 0 and 1, so no version has a level that is not
            // valid.
            last_valid_hard_stop: None,
            time_stop: *all.shield_time_stop_minutes.of(shield),
            time_stop_trail: *all.shield_time_stop_trail_pct.of(shield),
            time_stop_negative_trail: *all.shield_time_stop_negative_trail_pct.of(shield),
            extension: *all.shield_time_stop_extension_minutes.of(shield),
            extension_loss: is_on(&all.shield_extension_loss_enabled)
                .then_some(*all.shield_extension_loss_pct.of(shield)),
            soft_stop: is_on(&all.shield_soft_stop_enabled).then_some(SoftStop {
                loss: *all.shield_soft_stop_pct.of(shield),
                modify: *all.shield_soft_stop_modify_pct.of(shield),
            }),
            max_hold: *all.shield_max_hold_minutes.of(shield),
            max_hold_action: match all.shield_max_hold_action.of(shield).as_str() {
                "breakeven_plus" => MaxHoldAction::BreakevenPlus,
                "custom_pct" => MaxHoldAction::CustomPct(custom),
                // The one choice that is left sells.
                _ => MaxHoldAction::MarketSell,
            },
            stale_sell_gap: is_on(&all.shield_stale_sell_enabled)
                .then_some(*all.shield_stale_sell_gap_pct.of(shield)),
        }
    }
}
