//! Which change of a setting asks for the owner's password (19 §4 "What raises a risk limit",
//! 21 §5).

#[cfg(test)]
mod tests;

use super::Values;
use api::types::studio::ReauthFor;
use intellect_core::config::{Entry, SettingValue};
use std::cmp::Ordering;

const FULL_PREMIUM: &str = "risk.size_on_full_premium";
const BUYBACK: &str = "spread.leg_exposure_auto_buyback.";

/// Why the change from the first value to the second needs the password. `before` are all the values
/// of the version that the change is compared with, and `after` those that would follow.
pub(super) fn reauth_for(
    entry: &Entry,
    change: [&SettingValue; 2],
    values: [&Values; 2],
) -> Option<ReauthFor> {
    reauth_in(entry.section, entry.id, change, values)
}

/// The same for a setting of a strategy, which stands in its definition and not in the manifest.
pub(super) fn reauth_for_lane(
    id: &str,
    change: [&SettingValue; 2],
    values: [&Values; 2],
) -> Option<ReauthFor> {
    reauth_in("", id, change, values)
}

fn reauth_in(
    section: &str,
    id: &str,
    [old, new]: [&SettingValue; 2],
    [before, after]: [&Values; 2],
) -> Option<ReauthFor> {
    if id.starts_with(BUYBACK) {
        return (*new != SettingValue::Flag(false)).then_some(ReauthFor::AutomaticBuyback);
    }
    let raises = match id {
        // It is no limit.
        "trade.cancel_entry_remainder_on_flat" => false,
        FULL_PREMIUM => *new != SettingValue::Flag(true),
        // Zero is off.
        "risk.max_daily_loss_account" => !is_off(old) && (is_off(new) || is_more(old, new)),
        "lane.{lane}.per_trade_risk_pct" | "lane.{lane}.max_concurrent" => is_more(old, new),
        "shield.{shield}.hard_stop_pct" => sizes_on_the_stop(after) && is_more(new, old),
        "lane.{lane}.shield" => {
            let [old, new] = [hard_stop(before, old), hard_stop(after, new)];
            let is_lower = old.zip(new).is_none_or(|(old, new)| is_more(new, old));
            sizes_on_the_stop(after) && is_lower
        }
        _ => section == "Risk Rails" && is_more(old, new),
    };
    raises.then_some(ReauthFor::RaisesRiskLimit)
}

/// Whether the second value is above the first. No value is no limit, so it is above every figure.
/// What cannot be compared counts as more.
fn is_more(low: &SettingValue, high: &SettingValue) -> bool {
    use SettingValue::{Int, Money, Pct, Px, Unset};
    let order = match (low, high) {
        (Unset, _) => return false,
        (Int(low), Int(high)) => low.cmp(high),
        (Pct(low), Pct(high)) => low.micros().cmp(&high.micros()),
        (Px(low), Px(high)) => low.micros().cmp(&high.micros()),
        (Money(low), Money(high)) => low.micros().cmp(&high.micros()),
        _ => Ordering::Less,
    };
    order == Ordering::Less
}

/// An earlier build that did not have the limit had none.
fn is_off(value: &SettingValue) -> bool {
    match value {
        SettingValue::Unset => true,
        SettingValue::Money(money) => money.micros() == 0,
        _ => false,
    }
}

/// Then a lower stop buys more contracts (30 §3).
fn sizes_on_the_stop(values: &Values) -> bool {
    values.get(FULL_PREMIUM) != Some(&SettingValue::Flag(true))
}

/// That of the shield with this name.
fn hard_stop<'v>(values: &'v Values, shield: &SettingValue) -> Option<&'v SettingValue> {
    let shield = shield.to_string().to_lowercase();
    values.get(&format!("shield.{shield}.hard_stop_pct"))
}
