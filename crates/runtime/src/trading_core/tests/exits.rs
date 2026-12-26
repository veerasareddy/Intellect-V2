//! The values and the market time that a trade exits by.

use super::*;
use intellect_core::config::{Activation, Entry, MANIFEST, SettingValue};
use intellect_core::enums::Shield;
use intellect_core::num::Pct;
use std::mem;
use trading::account::{MaxHoldAction, ShieldSettings, SoftStop};

/// What the owner sets later is for the next entry.
#[test]
fn a_trade_keeps_the_values_of_the_version_it_was_proposed_under() {
    let mut bench = Bench::new();
    let changed = InForce::shipped();
    let shipped = changed.now().settings().ladder_reprices;
    changed.set("ladder.reprices", SettingValue::Int(1));
    assert_ne!(shipped, 1);
    let version = changed.now().version().number;
    let offer = bench.offer_under(changed.now());
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);

    let values = &bench.core.world.values;
    // Not even the step that took the entry had to do without them.
    assert_eq!(values.missed(), [0; 0]);
    assert_eq!(values.ladder(version).reprices, 1);
    assert_eq!(values.ladder(version + 1).reprices, shipped);
    assert_eq!(values.missed(), [version + 1]);
}

/// The number is the same, and the content is another one.
#[test]
fn a_proposal_with_another_configuration_than_its_own_goes_back_to_its_sender() {
    let mut bench = Bench::new();
    let mut offer = bench.offer(CALL);
    let changed = InForce::shipped();
    changed.set("ladder.reprices", SettingValue::Int(1));
    let own = mem::replace(&mut offer.config, changed.now());
    assert_eq!(own.version().number, offer.config.version().number);
    let Err(NotTaken::OtherConfig(mut offer)) = bench.hands_over(offer) else {
        panic!("it was taken");
    };
    assert!(!bench.lap());
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Ready);

    offer.config = own;
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
}

/// So the first values under the number of a version are its values for good.
#[test]
fn no_value_that_a_trade_exits_by_waits_after_its_version_is_in_force() {
    let exits = |entry: &&Entry| entry.id.starts_with("shield.") || entry.id.starts_with("ladder.");
    let all: Vec<_> = MANIFEST.iter().filter(exits).collect();
    assert!(!all.is_empty());
    for entry in all {
        assert_eq!(entry.activation, Activation::NextTrade, "{}", entry.id);
    }
}

#[test]
fn a_shield_has_each_of_its_settings_and_none_of_the_other_one() {
    let percent = |percent: i64| Pct::from_micros(percent * 10_000);
    let share = |of: i64| SettingValue::Pct(percent(of));
    let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
    let action = |name: &str| SettingValue::Text(name.to_owned());
    let on = SettingValue::Flag(true);
    let changes = |name: &str| {
        let own = [
            ("hard_stop_pct", share(11)),
            ("time_stop_minutes", SettingValue::Int(7)),
            ("time_stop_trail_pct", share(12)),
            ("time_stop_negative_trail_pct", share(13)),
            ("time_stop_extension_minutes", SettingValue::Int(8)),
            ("extension_loss_enabled", on.clone()),
            ("extension_loss_pct", share(14)),
            ("soft_stop_enabled", on.clone()),
            ("soft_stop_pct", share(15)),
            ("soft_stop_modify_pct", share(16)),
            ("max_hold_minutes", SettingValue::Int(90)),
            ("max_hold_action", action("custom_pct")),
            ("max_hold_custom_pct", share(17)),
            ("stale_sell_enabled", on.clone()),
            ("stale_sell_gap_pct", share(18)),
        ];
        own.map(|(id, value)| (format!("shield.{name}.{id}"), value))
    };
    let changed = ShieldSettings {
        hard_stop: percent(11),
        last_valid_hard_stop: None,
        time_stop: minutes(7),
        time_stop_trail: percent(12),
        time_stop_negative_trail: percent(13),
        extension: minutes(8),
        extension_loss: Some(percent(14)),
        soft_stop: Some(SoftStop {
            loss: percent(15),
            modify: percent(16),
        }),
        max_hold: minutes(90),
        max_hold_action: MaxHoldAction::CustomPct(percent(17)),
        stale_sell_gap: Some(percent(18)),
    };
    let of = |changes: BTreeMap<String, SettingValue>| {
        let config = InForce::shipped_but(changes).unwrap().now();
        Values::new([(1, config.settings().clone())].into()).unwrap()
    };
    let shipped = of(BTreeMap::new());
    let in_words = |values: &Values, shield| format!("{:?}", values.shield(1, shield));

    for (name, own, other) in [
        ("rapid", Shield::Rapid, Shield::Day),
        ("day", Shield::Day, Shield::Rapid),
    ] {
        let mut all = BTreeMap::from(changes(name));
        let values = of(all.clone());
        assert_eq!(in_words(&values, own), format!("{changed:?}"));
        assert_eq!(in_words(&values, other), in_words(&shipped, other));

        for switch in ["extension_loss", "soft_stop", "stale_sell"] {
            let id = format!("shield.{name}.{switch}_enabled");
            all.insert(id, SettingValue::Flag(false));
        }
        for (choice, means) in [
            ("market_sell", MaxHoldAction::MarketSell),
            ("breakeven_plus", MaxHoldAction::BreakevenPlus),
        ] {
            all.insert(format!("shield.{name}.max_hold_action"), action(choice));
            let less = ShieldSettings {
                extension_loss: None,
                soft_stop: None,
                max_hold_action: means,
                stale_sell_gap: None,
                ..changed
            };
            assert_eq!(in_words(&of(all.clone()), own), format!("{less:?}"));
        }
    }
}

/// A night, and a time that the calendar does not reach.
#[test]
fn market_time_is_only_the_time_in_which_the_options_trade() {
    let bench = Bench::new();
    let world = &bench.core.world;
    let id = InstrumentId::from(UnderlyingId::Spy);
    let mut sessions = world.registry.sessions(id).map(|session| session.regular);
    let (first, second) = (sessions.next().unwrap(), sessions.next().unwrap());
    let last = sessions.next_back().unwrap();
    let hour = 3_600_000_000_000;
    let time = |from: i64, to: i64| world.market_time(UnderlyingId::Spy, TsNs(from), TsNs(to));

    let two = Some(Duration::from_secs(2 * 3_600));
    assert_eq!(time(first.close.0 - hour, second.open.0 + hour), two);
    assert_eq!(time(first.open.0 + hour, first.open.0 + 3 * hour), two);
    assert_eq!(time(first.close.0, second.open.0), Some(Duration::ZERO));
    assert_eq!(time(last.open.0, last.close.0), None);
    assert_eq!(time(first.open.0 - 100 * 24 * hour, first.close.0), None);
}
