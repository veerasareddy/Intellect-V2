//! Every setting of 19 §4 that can raise a risk limit, in both directions.

use super::*;
use crate::config_authority::tests::entry;
use intellect_core::config::{Range, Shipped, ValueType};
use intellect_core::num::{CurrencyCode, Money, Pct, Px};

/// The type says nothing here: only the id and the section count.
fn of(id: &'static str, section: &'static str) -> Entry {
    let any = ValueType::Int(Range {
        min: 0,
        max: None,
        default: Shipped::One(0),
    });
    Entry {
        section,
        ..entry(id, any)
    }
}

fn usd(dollars: i128) -> SettingValue {
    SettingValue::Money(Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd))
}

fn pct(hundredths: i64) -> SettingValue {
    SettingValue::Pct(Pct::from_micros(hundredths * 10_000))
}

fn px(cents: i64) -> SettingValue {
    SettingValue::Px(Px::from_micros(cents * 10_000))
}

/// Whether the change raises a limit, with these values before and after it.
fn raises_in(entry: &Entry, change: [&SettingValue; 2], values: [&Values; 2]) -> bool {
    match reauth_for(entry, change, values) {
        None => false,
        Some(ReauthFor::RaisesRiskLimit) => true,
        Some(other) => panic!("{other:?} for `{}`", entry.id),
    }
}

/// The same where no other setting counts.
fn raises(entry: &Entry, [old, new]: [&SettingValue; 2]) -> bool {
    raises_in(entry, [old, new], [&Values::new(), &Values::new()])
}

#[test]
fn t_fsm_104_a_figure_of_the_risk_rails_that_goes_up_asks_and_one_that_goes_down_does_not() {
    let rail = of("risk.max_open_positions", "Risk Rails");
    for [low, high] in [
        [SettingValue::Int(1), SettingValue::Int(2)],
        [pct(1), pct(2)],
        [px(5), px(6)],
        [usd(500), usd(501)],
        // No figure is no limit.
        [usd(1_000_000), SettingValue::Unset],
    ] {
        assert!(raises(&rail, [&low, &high]), "{low} to {high}");
        assert!(!raises(&rail, [&high, &low]), "{high} to {low}");
        assert!(!raises(&rail, [&low, &low]), "{low}");
        // The same figures elsewhere are no limit.
        let other = of("market.feed_stale_s", "Data & Feeds");
        assert!(!raises(&other, [&low, &high]), "{low} to {high}");
    }
    // What cannot be compared counts as raised.
    let [a, b] = ["A", "B"].map(|text| SettingValue::Text(text.to_owned()));
    assert!(raises(&rail, [&a, &b]) && raises(&rail, [&b, &a]));
    assert!(raises(&rail, [&SettingValue::Int(5), &pct(1)]));
}

#[test]
fn t_fsm_104_the_daily_loss_limits_ask_by_what_zero_means_in_each() {
    // Zero is off.
    let account = of("risk.max_daily_loss_account", "Risk Rails");
    // Zero refuses every entry.
    let owner = of("risk.max_daily_loss_owner", "Risk Rails");
    for (old, new, [of_account, of_owner]) in [
        (500, 501, [true, true]),
        (500, 499, [false, false]),
        (500, 0, [true, false]),
        (0, 500, [false, true]),
        (0, 0, [false, false]),
    ] {
        let change = [&usd(old), &usd(new)];
        assert_eq!(raises(&account, change), of_account, "{old} to {new}");
        assert_eq!(raises(&owner, change), of_owner, "{old} to {new}");
    }
    // A build that did not have the limit had none, like zero.
    let none = SettingValue::Unset;
    assert!(!raises(&account, [&none, &usd(0)]) && !raises(&account, [&none, &usd(5)]));
    assert!(raises(&account, [&usd(5), &none]));
}

#[test]
fn t_fsm_104_the_switches_of_the_risk_rails_ask_only_where_the_risk_grows() {
    let [off, on] = [false, true].map(SettingValue::Flag);
    let full = of("risk.size_on_full_premium", "Risk Rails");
    assert!(raises(&full, [&on, &off]));
    assert!(!raises(&full, [&off, &on]));
    let cancel = of("trade.cancel_entry_remainder_on_flat", "Risk Rails");
    assert!(!raises(&cancel, [&on, &off]) && !raises(&cancel, [&off, &on]));
}

#[test]
fn t_fsm_104_the_limits_of_a_lane_ask_when_they_go_up_or_to_unset() {
    let risk = of("lane.{lane}.per_trade_risk_pct", "Lanes & Strategies");
    assert!(raises(&risk, [&pct(1), &pct(2)]));
    assert!(raises(&risk, [&pct(1), &SettingValue::Unset]));
    assert!(!raises(&risk, [&pct(2), &pct(1)]));
    assert!(!raises(&risk, [&SettingValue::Unset, &pct(1)]));
    let open = of("lane.{lane}.max_concurrent", "Lanes & Strategies");
    let [one, two] = [1, 2].map(SettingValue::Int);
    assert!(raises(&open, [&one, &two]) && !raises(&open, [&two, &one]));
}

/// The hard stops of two shields, and the switch when it is set.
fn stops([rapid, day]: [i64; 2], full: Option<bool>) -> Values {
    let mut values = Values::from([
        ("shield.rapid.hard_stop_pct".to_owned(), pct(rapid)),
        ("shield.day.hard_stop_pct".to_owned(), pct(day)),
    ]);
    values.extend(full.map(|full| (FULL_PREMIUM.to_owned(), SettingValue::Flag(full))));
    values
}

#[test]
fn t_fsm_104_a_lower_hard_stop_asks_while_the_size_comes_from_the_stop() {
    let stop = of("shield.{shield}.hard_stop_pct", "Protection");
    let before = stops([20, 60], Some(true));
    for (full, asks) in [(Some(false), true), (None, true), (Some(true), false)] {
        // The switch counts as it stands after the change.
        let values = [&before, &stops([10, 60], full)];
        assert_eq!(raises_in(&stop, [&pct(20), &pct(10)], values), asks);
        assert!(!raises_in(&stop, [&pct(10), &pct(20)], values));
    }
}

#[test]
fn t_fsm_104_a_lane_asks_when_its_new_shield_has_a_lower_hard_stop() {
    let shield = of("lane.{lane}.shield", "Lanes & Strategies");
    let [rapid, day, other] =
        ["RAPID", "DAY", "OTHER"].map(|name| SettingValue::Text(name.to_owned()));
    let off = stops([20, 60], Some(false));
    assert!(raises_in(&shield, [&day, &rapid], [&off, &off]));
    assert!(!raises_in(&shield, [&rapid, &day], [&off, &off]));
    let on = stops([20, 60], Some(true));
    assert!(!raises_in(&shield, [&day, &rapid], [&off, &on]));
    // The old stop is that before the change, and the new one that after it.
    let lower = stops([20, 10], Some(false));
    assert!(raises_in(&shield, [&rapid, &day], [&off, &lower]));
    let both_lower = stops([5, 10], Some(false));
    assert!(raises_in(&shield, [&rapid, &day], [&off, &both_lower]));
    let equal = stops([20, 20], Some(false));
    assert!(!raises_in(&shield, [&rapid, &day], [&off, &equal]));
    // What has no known stop cannot be compared.
    assert!(raises_in(&shield, [&rapid, &other], [&off, &off]));
    assert!(raises_in(&shield, [&other, &rapid], [&off, &off]));
}

#[test]
fn t_fsm_104_the_automatic_buyback_asks_when_it_is_switched_on() {
    let entry = of("spread.leg_exposure_auto_buyback.{account}", "Spreads");
    let [off, on] = [false, true].map(SettingValue::Flag);
    let none = Values::new();
    let asks = |old, new| reauth_for(&entry, [old, new], [&none, &none]);
    let asked = asks(&off, &on);
    assert!(matches!(asked, Some(ReauthFor::AutomaticBuyback)));
    assert!(asks(&on, &off).is_none());
}
