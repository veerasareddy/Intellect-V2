use super::files::SHIPPED;
use super::*;
use intellect_core::contract::{ExerciseStyle, TickGrid, TickTier};
use intellect_core::enums::Side;
use intellect_core::fees::{Fees, Fill};
use intellect_core::num::{Money, Qty};
use sha2::{Digest, Sha256};

fn shipped() -> Registry {
    Registry::shipped().unwrap()
}

fn class(text: &str) -> OptionClass {
    text.parse().unwrap()
}

fn date(text: &str) -> SessionDate {
    text.parse().unwrap()
}

/// The moment that a zone's clocks show as this date and time; the offset to UTC is written out.
fn utc(text: &str) -> TsNs {
    let moment: jiff::Timestamp = text.parse().unwrap();
    TsNs(moment.as_nanosecond().try_into().unwrap())
}

const SPX_FILE: &str = "content/instruments/spx.toml";
const VIX_FILE: &str = "content/instruments/vix.toml";
const CBOE_FILE: &str = "content/calendars/cboe_index_options.toml";
const EQUITY_FILE: &str = "content/calendars/us_equity_options.toml";
const IBKR_FILE: &str = "content/fees/ibkr.toml";

/// Reads the shipped files with one text of one file changed.
fn changed(file: &str, from: &str, to: &str) -> Result<Registry, RegistryError> {
    changed_in(&[(file, from, to)])
}

/// Reads the shipped files with the first place of each text changed. It must stand in its file.
fn changed_in(changes: &[(&str, &str, &str)]) -> Result<Registry, RegistryError> {
    let own = |(name, text): &(&'static str, &str)| (*name, (*text).to_owned());
    let mut files: Vec<(&str, String)> = SHIPPED.iter().map(own).collect();
    for (file, from, to) in changes {
        let (_, text) = files.iter_mut().find(|(name, _)| name == file).unwrap();
        assert!(text.contains(from), "{file} does not hold {from:?}");
        *text = text.replacen(from, to, 1);
    }
    let files: Vec<_> = files.iter().map(|(name, text)| (*name, &**text)).collect();
    Registry::read(&files)
}

#[test]
fn the_ends_of_each_range_are_accepted() {
    for changes in [
        // Extended hours that begin or end with the regular session.
        &[(EQUITY_FILE, "open = \"04:00\"", "open = \"09:30\"")][..],
        &[
            (EQUITY_FILE, "close = \"20:00\"", "close = \"16:00\""),
            (EQUITY_FILE, "extended = \"17:00\"", "extended = \"16:00\""),
        ],
        &[(EQUITY_FILE, "extended = \"17:00\"", "extended = \"13:01\"")],
        &[(SPX_FILE, "display_order = 1", "display_order = 99")],
        &[(
            IBKR_FILE,
            "closing_is_free",
            "most_per_order = \"1.00\"\nclosing_is_free",
        )],
    ] {
        changed_in(changes).unwrap();
    }
    for multiplier in ["multiplier = 1\n", "multiplier = 1000\n"] {
        // In the instrument, then in the record of its trading class.
        let changes = [(SPX_FILE, "multiplier = 100\n", multiplier); 2];
        changed_in(&changes).unwrap();
    }
}

/// A file is refused at the line on which `at` stands in the changed text.
fn refused(file: &str, from: &str, to: &str, at: &str, reason: &str) {
    let (_, text) = SHIPPED.iter().find(|(name, _)| *name == file).unwrap();
    let text = text.replacen(from, to, 1);
    let line = text.lines().position(|line| line.contains(at)).unwrap() + 1;
    let error = changed(file, from, to).unwrap_err().to_string();
    assert!(
        error.starts_with(&format!("{file}, line {line}: ")),
        "{error}"
    );
    assert!(error.contains(reason), "{error}");
}

#[test]
fn t_g_010_the_registry_holds_the_closed_set_with_the_values_of_the_specification() {
    let registry = shipped();
    let rows = [
        (
            InstrumentId::Spx,
            InstrumentKind::Index,
            "CBOE",
            "5",
            Some("SPXW"),
            TradingHours::Rth,
        ),
        (
            InstrumentId::Spy,
            InstrumentKind::Etf,
            "SMART (ARCA)",
            "1",
            Some("SPY"),
            TradingHours::Eth,
        ),
        (
            InstrumentId::Qqq,
            InstrumentKind::Etf,
            "SMART (NASDAQ)",
            "1",
            Some("QQQ"),
            TradingHours::Eth,
        ),
        (
            InstrumentId::Vix,
            InstrumentKind::Index,
            "CBOE",
            "1",
            None,
            TradingHours::Rth,
        ),
    ];
    for (order, (id, kind, exchange, step, traded, hours)) in (1..).zip(rows) {
        let instrument = registry.instrument(id);
        assert_eq!(instrument.id, id);
        assert_eq!((instrument.kind, &*instrument.exchange), (kind, exchange));
        assert_eq!(instrument.multiplier, Multiplier::new(100));
        assert_eq!(instrument.lot_size, NonZeroU32::MIN);
        assert_eq!(instrument.strike_step, step.parse().unwrap());
        assert_eq!(instrument.trading_class, traded.map(class));
        assert_eq!((instrument.hours, instrument.display_order), (hours, order));
        assert_eq!(instrument.currency, CurrencyCode::Usd);
    }
    let spx = registry.instrument(InstrumentId::Spx);
    assert_eq!(
        (&*spx.name, &*spx.color, &*spx.icon),
        ("S&P 500 Index", "#c9a84c", "🏛️")
    );
}

#[test]
fn t_g_010_an_order_outside_the_set_is_refused() {
    let registry = shipped();
    let order = |text: &str| registry.for_order(&text.parse().unwrap());
    for text in [
        "SPXW:SPX:20270115:5900:C",
        "SPY:SPY:20270115:590.5:P",
        "QQQ:QQQ:20270115:500:P",
    ] {
        assert_eq!(
            order(text).unwrap().series_version,
            NonZeroU32::MIN,
            "{text}"
        );
    }
    for (text, refused) in [
        // Known, but not the class that is traded.
        ("SPX:SPX:20270115:5900:C", "SPX"),
        // Another deliverable is another class.
        ("SPY1:SPY:20270115:590:C", "SPY1"),
        ("VIX:SPX:20270115:20:C", "VIX"),
        ("VIXW:SPX:20270115:20:C", "VIXW"),
        // The class of another underlying.
        ("SPXW:SPY:20270115:590:C", "SPXW"),
        ("SPY:QQQ:20270115:500:C", "SPY"),
    ] {
        let class = class(refused);
        assert_eq!(order(text), Err(Refusal::OutOfScope { class }), "{text}");
    }
    // The VIX is no underlying, so a contract on it has no text at all.
    assert!("VIX:VIX:20270115:20:C".parse::<ContractId>().is_err());
}

#[test]
fn t_a_018_every_refusal_has_its_registered_reason() {
    let text = |text: &str| EvidenceValue::Text(text.to_owned());
    let (class, expiry) = (class("SPXW"), date("20270201"));
    let out_of_scope = Refusal::OutOfScope {
        class: class.clone(),
    };
    let unknown = Refusal::CalendarUnknown {
        instrument: InstrumentId::Vix,
        from: date("20260102"),
        to: date("20271231"),
    };
    let changed = Refusal::SeriesChanged {
        class,
        expiry,
        held: NonZeroU32::MIN,
        newest: NonZeroU32::new(3).unwrap(),
    };
    let calendar = || {
        vec![
            ("instrument", text("SPX")),
            ("from", text("20260102")),
            ("to", text("20271231")),
        ]
    };
    for (refusal, shown, code, evidence) in [
        (
            no_record("20270201", NonZeroU32::new(2)).unwrap_err(),
            "there is no record 2 of SPXW 20270201",
            "CALENDAR_UNKNOWN",
            calendar(),
        ),
        (
            no_record("20270201", None).unwrap_err(),
            "there is no record of SPXW 20270201",
            "CALENDAR_UNKNOWN",
            calendar(),
        ),
        (
            out_of_scope,
            "options of the class SPXW are not traded",
            "OUT_OF_SCOPE",
            vec![("kind", text("option class")), ("value", text("SPXW"))],
        ),
        (
            unknown,
            "VIX has no session for this in its calendar, which goes from 20260102 to 20271231",
            "CALENDAR_UNKNOWN",
            vec![
                ("instrument", text("VIX")),
                ("from", text("20260102")),
                ("to", text("20271231")),
            ],
        ),
        (
            changed,
            "record 3 of SPXW 20270201 changes the meaning of an open position made under record 1",
            "SERIES_CHANGE_WITH_EXPOSURE",
            vec![
                ("class", text("SPXW")),
                ("expiry", text("20270201")),
                ("held", EvidenceValue::Integer(1)),
                ("newest", EvidenceValue::Integer(3)),
            ],
        ),
    ] {
        assert_eq!(refusal.to_string(), shown);
        let reason = refusal.reason();
        assert!(reason.fits_schema(), "{reason:?}");
        assert_eq!(reason.code.to_string(), code);
        let named = evidence
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value));
        assert_eq!(reason.evidence, named.collect());
    }
}

#[test]
fn t_a_039_the_weekly_and_the_monthly_class_are_two_series() {
    let registry = shipped();
    // The third Friday of January 2027, on which both classes expire.
    let of = |name| {
        registry
            .series(UnderlyingId::Spx, &class(name), date("20270115"))
            .unwrap()
    };
    let (weekly, monthly) = (of("SPXW"), of("SPX"));
    assert_eq!(
        (weekly.settlement, monthly.settlement),
        (Settlement::Pm, Settlement::Am)
    );
    assert_eq!(weekly.times.last_trade(), utc("2027-01-15T15:00:00-06:00"));
    assert_eq!(weekly.times.settlement(), utc("2027-01-15T15:00:00-06:00"));
    assert_eq!(monthly.times.last_trade(), utc("2027-01-14T16:00:00-06:00"));
    assert_eq!(monthly.times.settlement(), utc("2027-01-15T08:30:00-06:00"));
    let ends = |expiry| {
        let monthly = registry.series(UnderlyingId::Spx, &class("SPX"), date(expiry));
        monthly.unwrap().times.last_trade()
    };
    // The Friday of June 2027 is a holiday, so the monthly class ends on Wednesday.
    assert_eq!(ends("20270617"), utc("2027-06-16T16:00:00-05:00"));
    // The early close that counts is that of the last day on which it is traded, 2027-11-26, and
    // not that of the expiry date.
    assert_eq!(ends("20271129"), utc("2027-11-26T12:00:00-06:00"));
    assert_eq!(ends("20271126"), utc("2027-11-24T16:00:00-06:00"));
}

/// The table of the zones is read at the start and not for every series.
#[test]
fn a_series_takes_the_clocks_that_were_read_with_its_calendar() {
    let mut registry = shipped();
    registry.spx.clocks = TimeZone::UTC;
    let series = registry.series(UnderlyingId::Spx, &class("SPXW"), date("20270115"));
    let last_trade = series.unwrap().times.last_trade();
    assert_eq!(last_trade, utc("2027-01-15T15:00:00Z"));
}

/// The records as they were shipped. A line here is never changed: a new version is a new line.
#[test]
fn t_areq_030_a_shipped_record_never_changes() {
    let registry = shipped();
    let px = |micros| Px::from_micros(micros);
    let spx_steps = vec![
        TickTier {
            below: Some(px(3_000_000)),
            tick: px(50_000),
        },
        TickTier {
            below: None,
            tick: px(100_000),
        },
    ];
    let cent = vec![TickTier {
        below: None,
        tick: px(10_000),
    }];
    let shares = Deliverable::Shares(NonZeroU32::new(100).unwrap());
    let (european, american) = (ExerciseStyle::European, ExerciseStyle::American);
    let early = "2027-11-26";
    for (name, version, underlying, settlement, style, deliverable, steps, normal, short) in [
        (
            "SPXW",
            1,
            UnderlyingId::Spx,
            Settlement::Pm,
            european,
            Deliverable::Cash,
            &spx_steps,
            "15:00:00-06:00",
            "12:00:00-06:00",
        ),
        (
            "SPY",
            1,
            UnderlyingId::Spy,
            Settlement::Pm,
            american,
            shares,
            &cent,
            "16:00:00-05:00",
            "13:00:00-05:00",
        ),
        (
            "QQQ",
            1,
            UnderlyingId::Qqq,
            Settlement::Pm,
            american,
            shares,
            &cent,
            "16:00:00-05:00",
            "13:00:00-05:00",
        ),
    ] {
        let version = NonZeroU32::new(version).unwrap();
        let of = |day: &str| {
            let day = date(&day.replace('-', ""));
            registry
                .series_version(underlying, &class(name), day, version)
                .unwrap()
        };
        let series = of("2027-01-15");
        assert_eq!(series.series_version, version);
        assert_eq!(
            (&series.class, series.underlying),
            (&class(name), underlying)
        );
        assert_eq!(
            (series.settlement, series.exercise_style),
            (settlement, style)
        );
        assert_eq!(
            (series.multiplier, series.deliverable),
            (Multiplier::new(100), deliverable)
        );
        assert_eq!(series.tick_grid, TickGrid::new(steps.clone()).unwrap());
        assert_eq!(series.currency, CurrencyCode::Usd);
        assert_eq!(series.symbology, vec![]);
        for (day, time) in [("2027-01-15", normal), (early, short)] {
            let end = utc(&format!("{day}T{time}"));
            let times = of(day).times;
            assert_eq!(
                (times.last_trade(), times.settlement()),
                (end, end),
                "{name} {day}"
            );
        }
    }
}

const SECOND_RECORD: &str = r#"
[[series]]
class = "SPXW"
version = 2
reason = "A test"
from = "20270201"

[series.terms]
settlement = "PM"
exercise_style = "EUROPEAN"
multiplier = 100
deliverable_shares = 0
source = { page = "https://example.org", read = "20261224", status = "confirmed" }

[series.last_trade]
normal = "14:00"
early_close = "11:00"
source = { page = "https://example.org", read = "20261224", status = "confirmed" }

[series.price_steps]
steps = [{ tick = "0.05" }]
source = { page = "https://example.org", read = "20261224", status = "confirmed" }

# The monthly class"#;

#[test]
fn t_areq_030_a_new_version_leaves_the_old_one_as_it_was() {
    let registry = changed(SPX_FILE, "\n# The monthly class", SECOND_RECORD).unwrap();
    let (spxw, two) = (class("SPXW"), NonZeroU32::new(2).unwrap());
    let newest = |day| {
        registry
            .series(UnderlyingId::Spx, &spxw, date(day))
            .unwrap()
    };
    let version =
        |day, version| registry.series_version(UnderlyingId::Spx, &spxw, date(day), version);
    // It holds from its first expiry on.
    assert_eq!(newest("20270129").series_version, NonZeroU32::MIN);
    assert_eq!(newest("20270201").series_version, two);
    assert_eq!(
        newest("20270201").times.last_trade(),
        utc("2027-02-01T14:00:00-06:00")
    );
    // What was made under the first version keeps its meaning, on the same expiry.
    let first = version("20270201", NonZeroU32::MIN).unwrap();
    assert_eq!(first.times.last_trade(), utc("2027-02-01T15:00:00-06:00"));
    // An order is made under the newest one.
    let order = |text: &str| registry.for_order(&text.parse().unwrap()).unwrap();
    assert_eq!(order("SPXW:SPX:20270201:5900:C"), newest("20270201"));
    assert_eq!(order("SPXW:SPX:20270129:5900:C"), newest("20270129"));
    // These days have a session, so it is the record that is missing.
    let three = NonZeroU32::new(3).unwrap();
    assert_eq!(version("20270129", two), no_record("20270129", Some(two)));
    assert_eq!(
        version("20270201", three),
        no_record("20270201", Some(three))
    );
}

fn no_record(expiry: &str, version: Option<NonZeroU32>) -> Result<OptionSeries, Refusal> {
    Err(Refusal::NoRecord {
        class: class("SPXW"),
        expiry: date(expiry),
        version,
        instrument: InstrumentId::Spx,
        from: date("20260102"),
        to: date("20271231"),
    })
}

#[test]
fn a_record_that_is_missing_is_not_a_missing_session() {
    let (spxw, two) = (class("SPXW"), NonZeroU32::new(2).unwrap());
    let registry = shipped();
    let version = |day| registry.series_version(UnderlyingId::Spx, &spxw, date(day), two);
    assert_eq!(version("20270115"), no_record("20270115", Some(two)));
    // A Saturday has neither of them, and the session is asked for first.
    let saturday = version("20270116").unwrap_err();
    assert!(matches!(saturday, Refusal::CalendarUnknown { .. }));
    // The first record begins after the calendar.
    let series = |day| registry.series(UnderlyingId::Spx, &spxw, date(day));
    assert_eq!(series("20261223"), no_record("20261223", None));
    assert!(series("20261224").is_ok());
}

#[test]
fn the_instrument_has_the_multiplier_of_the_newest_record() {
    let ten = SECOND_RECORD.replace("multiplier = 100", "multiplier = 10");
    let record = (SPX_FILE, "\n# The monthly class", &*ten);
    // Its first place in the file is that of the instrument.
    changed_in(&[record, (SPX_FILE, "multiplier = 100", "multiplier = 10")]).unwrap();
    refused(
        record.0,
        record.1,
        record.2,
        "trading_class",
        "needs a record",
    );
}

#[test]
fn t_areq_030_a_change_of_meaning_is_refused_while_a_position_is_open() {
    let contract: ContractId = "SPXW:SPX:20270201:5900:C".parse().unwrap();
    let first = NonZeroU32::MIN;
    let two = NonZeroU32::new(2).unwrap();
    // Other times and price steps do not change what the position settles for.
    let registry = changed(SPX_FILE, "\n# The monthly class", SECOND_RECORD).unwrap();
    assert_eq!(registry.holds_for(&contract, first), Ok(()));
    for (from, to) in [
        ("settlement = \"PM\"", "settlement = \"AM\""),
        ("multiplier = 100", "multiplier = 10"),
        ("deliverable_shares = 0", "deliverable_shares = 100"),
    ] {
        let record = SECOND_RECORD.replacen(from, to, 1);
        assert_ne!(record, SECOND_RECORD);
        // The third record gives the instrument its multiplier back; the second is what counts for
        // the expiries before it.
        let third = SECOND_RECORD.replace("version = 2", "version = 3");
        let third = third.replace("from = \"20270201\"", "from = \"20270301\"");
        let records = record.replace("\n# The monthly class", &third);
        let registry = changed(SPX_FILE, "\n# The monthly class", &records).unwrap();
        let changed = Refusal::SeriesChanged {
            class: class("SPXW"),
            expiry: date("20270201"),
            held: first,
            newest: two,
        };
        assert_eq!(registry.holds_for(&contract, first), Err(changed), "{to}");
        assert_eq!(registry.holds_for(&contract, two), Ok(()));
    }
}

#[test]
fn t_areq_032_both_clock_changes_and_an_early_close_give_the_right_moments() {
    let registry = shipped();
    // The clocks change on 2026-03-08, 2026-11-01, 2027-03-14 and 2027-11-07. The day before
    // Independence Day is a usual one in 2026.
    for (day, new_york, close, extended) in [
        ("2026-03-06", "-05:00", "16:00", "20:00"),
        ("2026-03-09", "-04:00", "16:00", "20:00"),
        ("2026-07-02", "-04:00", "16:00", "20:00"),
        ("2026-10-30", "-04:00", "16:00", "20:00"),
        ("2026-11-02", "-05:00", "16:00", "20:00"),
        ("2026-11-27", "-05:00", "13:00", "17:00"),
        ("2027-03-12", "-05:00", "16:00", "20:00"),
        ("2027-03-15", "-04:00", "16:00", "20:00"),
        ("2027-11-05", "-04:00", "16:00", "20:00"),
        ("2027-11-08", "-05:00", "16:00", "20:00"),
        ("2027-11-26", "-05:00", "13:00", "17:00"),
        ("2026-12-24", "-05:00", "13:00", "17:00"),
    ] {
        let at = |time: &str| utc(&format!("{day}T{time}:00{new_york}"));
        for id in [
            InstrumentId::Spx,
            InstrumentId::Spy,
            InstrumentId::Qqq,
            InstrumentId::Vix,
        ] {
            let session = registry.session(id, at("09:30")).unwrap();
            assert_eq!(session.date, date(&day.replace('-', "")));
            let regular = (session.regular.open, session.regular.close);
            assert_eq!(regular, (at("09:30"), at(close)), "{id} {day}");
            let hours = session.extended.map(|span| (span.open, span.close));
            let shares = matches!(id, InstrumentId::Spy | InstrumentId::Qqq);
            assert_eq!(
                hours,
                shares.then(|| (at("04:00"), at(extended))),
                "{id} {day}"
            );
        }
    }
    let zone = |id| {
        registry
            .session(id, utc("2027-01-15T12:00:00Z"))
            .unwrap()
            .zone
            .to_string()
    };
    assert_eq!(zone(InstrumentId::Spx), "America/Chicago");
    assert_eq!(zone(InstrumentId::Spy), "America/New_York");
}

#[test]
fn t_areq_032_a_time_belongs_to_the_zone_that_is_named() {
    let at = |zone: &str, day: &str, time: &str| {
        instant(&zone.parse().unwrap(), date(day), time.parse().unwrap())
    };
    let chicago = at("America/Chicago", "20270115", "09:35");
    assert_eq!(chicago, Some(utc("2027-01-15T09:35:00-06:00")));
    let new_york = at("America/New_York", "20270115", "09:35");
    assert_eq!(new_york, Some(utc("2027-01-15T09:35:00-05:00")));
    assert_eq!(
        at("America/New_York", "20270715", "09:35"),
        Some(utc("2027-07-15T09:35:00-04:00"))
    );
    assert_eq!(at("America/Nowhere", "20270115", "09:35"), None);
    // The clocks skip this time in spring and show it twice in autumn.
    assert_eq!(at("America/New_York", "20270314", "02:30"), None);
    assert_eq!(at("America/New_York", "20271107", "01:30"), None);
}

#[test]
fn t_areq_032_a_moment_is_shown_in_the_zone_of_its_instrument() {
    let registry = shipped();
    let shown = |instrument, moment| registry.local_time(instrument, moment);
    let winter = utc("2027-01-15T09:35:07Z");
    let in_chicago = "2027-01-15T03:35:07-06:00";
    assert_eq!(shown(InstrumentId::Spx, winter), in_chicago);
    assert_eq!(shown(InstrumentId::Vix, winter), in_chicago);
    let in_new_york = "2027-01-15T04:35:07-05:00";
    assert_eq!(shown(InstrumentId::Spy, winter), in_new_york);
    // The offset is that of the day, and in autumn it says which of two alike a time is.
    let first = shown(InstrumentId::Qqq, utc("2027-11-07T05:30:00Z"));
    let second = shown(InstrumentId::Qqq, utc("2027-11-07T06:30:00Z"));
    assert_eq!(first, "2027-11-07T01:30:00-04:00");
    assert_eq!(second, "2027-11-07T01:30:00-05:00");
    // Whole seconds are shown, and every number is a moment.
    let last = TsNs(winter.0 + 999_999_999);
    assert_eq!(shown(InstrumentId::Spy, last), in_new_york);
    for (end, year) in [(i64::MIN, "1677-"), (i64::MAX, "2262-")] {
        assert!(shown(InstrumentId::Spy, TsNs(end)).starts_with(year));
    }
    let zone = |instrument| registry.zone(instrument).to_string();
    assert_eq!(zone(InstrumentId::Spx), "America/Chicago");
    assert_eq!(zone(InstrumentId::Spy), "America/New_York");
}

#[test]
fn t_areq_032_a_moment_has_another_time_in_each_zone() {
    let shown = |zone: &str, at: &str| {
        let time = clock_time(&zone.parse().unwrap(), utc(at));
        time.map(|time| time.to_string())
    };
    for (zone, at, expected) in [
        ("America/New_York", "2027-01-15T14:35:00Z", "09:35"),
        ("America/Chicago", "2027-01-15T14:35:00Z", "08:35"),
        // The day before in one zone, and the last minute of a day.
        (
            "America/New_York",
            "2027-01-15T04:59:59.999999999Z",
            "23:59",
        ),
        ("Asia/Tokyo", "2027-01-15T15:00:00Z", "00:00"),
        // Summer time begins and ends.
        ("America/New_York", "2027-03-14T06:59:00Z", "01:59"),
        ("America/New_York", "2027-03-14T07:00:00Z", "03:00"),
        ("America/New_York", "2027-11-07T05:30:00Z", "01:30"),
        ("America/New_York", "2027-11-07T06:30:00Z", "01:30"),
    ] {
        assert_eq!(shown(zone, at).as_deref(), Some(expected), "{zone} {at}");
    }
    assert_eq!(shown("America/Nowhere", "2027-01-15T14:35:00Z"), None);
}

#[test]
fn a_weekend_begins_and_ends_at_midnight_of_its_zone() {
    let shown = |zone: &str, at: &str| super::is_weekend(&zone.parse().unwrap(), utc(at));
    for (at, new_york, chicago) in [
        ("2027-01-16T04:59:59Z", false, false),
        ("2027-01-16T05:00:00Z", true, false),
        ("2027-01-16T06:00:00Z", true, true),
        ("2027-01-18T04:59:59Z", true, true),
        ("2027-01-18T05:00:00Z", false, true),
        ("2027-01-18T06:00:00Z", false, false),
    ] {
        assert_eq!(shown("America/New_York", at), Some(new_york), "{at}");
        assert_eq!(shown("America/Chicago", at), Some(chicago), "{at}");
    }
    assert_eq!(shown("America/Nowhere", "2027-01-16T12:00:00Z"), None);
}

#[test]
fn the_registry_names_each_of_its_instruments_once() {
    let registry = shipped();
    let ids = Registry::INSTRUMENTS.map(|id| registry.instrument(id).id.to_string());
    assert_eq!(ids, ["SPX", "SPY", "QQQ", "VIX"]);
}

#[test]
fn a_moment_has_the_date_of_its_zone_at_night_too() {
    let shown = |zone: &str, at: &str| super::date(&zone.parse().unwrap(), utc(at));
    for (zone, at, expected) in [
        (
            "America/New_York",
            "2027-01-15T04:59:59.999999999Z",
            "20270114",
        ),
        ("America/New_York", "2027-01-15T05:00:00Z", "20270115"),
        ("America/New_York", "2027-07-15T03:59:59Z", "20270714"),
        ("America/New_York", "2027-07-15T04:00:00Z", "20270715"),
        // A Sunday.
        ("America/New_York", "2027-01-17T12:00:00Z", "20270117"),
        ("Asia/Tokyo", "2027-01-15T15:00:00Z", "20270116"),
    ] {
        assert_eq!(shown(zone, at), Some(date(expected)), "{zone} {at}");
    }
    assert_eq!(shown("America/Nowhere", "2027-01-15T14:35:00Z"), None);
}

#[test]
fn the_session_moves_on_when_the_regular_hours_end() {
    let registry = shipped();
    let next = |id, now: &str| registry.session(id, utc(now)).map(|session| session.date);
    let (spx, spy) = (InstrumentId::Spx, InstrumentId::Spy);
    // The first moment of the calendar, and the one before it.
    assert_eq!(next(spy, "2026-01-02T00:00:00-05:00"), Ok(date("20260102")));
    let unknown = |instrument| {
        let (from, to) = (date("20260102"), date("20271231"));
        Err(Refusal::CalendarUnknown {
            instrument,
            from,
            to,
        })
    };
    assert_eq!(next(spy, "2026-01-01T23:59:59-05:00"), unknown(spy));
    // The day closes early, then comes Christmas and a weekend. The shares have extended hours, and
    // the session date moves all the same.
    assert_eq!(next(spy, "2026-12-24T12:59:59-05:00"), Ok(date("20261224")));
    assert_eq!(next(spy, "2026-12-24T13:00:00-05:00"), Ok(date("20261228")));
    // The last session of the calendar. After it nothing is known.
    assert_eq!(next(spx, "2027-12-31T14:59:59-06:00"), Ok(date("20271231")));
    assert_eq!(next(spx, "2027-12-31T15:00:00-06:00"), unknown(spx));
}

#[test]
fn the_sessions_of_an_instrument_come_in_order() {
    let registry = shipped();
    let all = |id| registry.sessions(id).collect::<Vec<_>>();
    let spy = all(InstrumentId::Spy);
    assert!(spy.windows(2).all(|pair| pair[0].date < pair[1].date));
    // The week of Good Friday, which has no session, and the Monday after it.
    let from = spy.iter().position(|it| it.date == date("20270324"));
    let dates = spy[from.unwrap()..].iter().map(|it| it.date.to_string());
    let week: Vec<_> = dates.take(3).collect();
    assert_eq!(week, ["20270324", "20270325", "20270329"]);
    // Each instrument has those of its own calendar: only the shares have extended hours.
    assert!(spy.iter().all(|it| it.extended.is_some()));
    let spx = all(InstrumentId::Spx);
    assert!(spx.iter().all(|it| it.extended.is_none()));
    assert_eq!(spx.len(), spy.len());
}

#[test]
fn a_series_without_a_session_is_unknown() {
    // With records of both classes that are as old as the calendar.
    let from = (SPX_FILE, "from = \"20261224\"", "from = \"20260102\"");
    let registry = changed_in(&[from; 2]).unwrap();
    let series = |name: &str, day| registry.series(UnderlyingId::Spx, &class(name), date(day));
    let unknown = Refusal::CalendarUnknown {
        instrument: InstrumentId::Spx,
        from: date("20260102"),
        to: date("20271231"),
    };
    // Before and after the calendar, a holiday, a Saturday.
    for day in ["20251231", "20280103", "20270326", "20270116"] {
        assert_eq!(series("SPXW", day), Err(unknown.clone()), "{day}");
    }
    assert!(series("SPXW", "20260102").is_ok());
    // The session before the first one is not known.
    assert_eq!(series("SPX", "20260102"), Err(unknown));
    assert!(series("SPX", "20260105").is_ok());
    // A class without any record is not unknown for a day: it is outside the set.
    let class = class("SPXX");
    assert_eq!(
        series("SPXX", "20270115"),
        Err(Refusal::OutOfScope { class })
    );
}

#[test]
fn extended_hours_without_an_early_end_of_their_own_end_with_the_session() {
    let registry = changed(EQUITY_FILE, "extended = \"17:00\"\n", "").unwrap();
    let morning = utc("2027-11-26T04:00:00-05:00");
    let session = registry.session(InstrumentId::Spy, morning).unwrap();
    let end = utc("2027-11-26T13:00:00-05:00");
    let hours = session.extended.map(|span| (span.open, span.close));
    assert_eq!(hours, Some((morning, end)));
}

#[test]
fn both_calendars_have_the_same_sessions() {
    let registry = shipped();
    let days = |entry: &Entry| -> Vec<_> {
        let close = |session: &Session| (session.date, session.regular.close);
        entry.sessions.values().map(close).collect()
    };
    let index = days(&registry.spx);
    assert_eq!(index, days(&registry.spy));
    // The weekdays from 2026-01-02 to 2027-12-31 without the nine holidays of 2026 that come after
    // New Year's Day and the ten of 2027.
    assert_eq!(index.len(), 521 - 19);
}

#[test]
fn a_wrong_calendar_is_refused_with_its_line_and_the_reason() {
    for (from, to, at, reason) in [
        (
            "America/Chicago",
            "America/Chikago",
            "Chikago",
            "no time zone America/Chikago",
        ),
        (
            "America/Chicago",
            "America/chicago",
            "chicago",
            "no time zone America/chicago",
        ),
        ("America/Chicago", "CST", "CST", "not an IANA name"),
        (
            "CBOE_INDEX_OPTIONS\"",
            "OTHER\"",
            "OTHER",
            "another calendar",
        ),
        ("version = 2", "version = 0", "version = 0", "invalid value"),
        (
            "to = \"20271231\"",
            "to = \"20261223\"",
            "20261225",
            "not one of this calendar",
        ),
        (
            "open = \"08:30\"",
            "open = \"15:00\"",
            "[regular]",
            "not after the open",
        ),
        ("open = \"08:30\"", "open = \"8:30\"", "8:30", "not HH:MM"),
        ("\"20260216\"", "\"20260119\"", "Presidents", "do not rise"),
        (
            "\"20260119\"",
            "\"20260118\"",
            "Martin",
            "Saturday or a Sunday",
        ),
        (
            "\"20260119\"",
            "\"20260132\"",
            "Martin",
            "not a calendar date",
        ),
        (
            "\"20271224\"",
            "\"20281224\"",
            "20281224",
            "not one of this calendar",
        ),
        (
            "\"20261225\"",
            "\"20261224\"",
            "[early_closes]",
            "cannot have an early close",
        ),
        (
            "regular = \"12:00\"",
            "regular = \"15:00\"",
            "[early_closes]",
            "inside the usual hours",
        ),
        (
            "regular = \"12:00\"",
            "regular = \"08:30\"",
            "[early_closes]",
            "inside the usual hours",
        ),
        (
            "regular = \"12:00\"",
            "regular = \"12:00\"\nextended = \"13:00\"",
            "[early_closes]",
            "inside the usual hours",
        ),
        (
            "[holidays]",
            "[holidays]\nnames = 1",
            "names = 1",
            "unknown field",
        ),
        (
            "status = \"confirmed\"",
            "status = \"sure\"",
            "sure",
            "unknown variant",
        ),
        (
            "read = \"20261224\"",
            "read = \"today\"",
            "today",
            "not a calendar date",
        ),
        (
            "https://www.cboe.com/trad",
            "somewhere",
            "somewhere",
            "neither a page",
        ),
    ] {
        refused(CBOE_FILE, from, to, at, reason);
    }
    for (from, to, at) in [
        ("open = \"04:00\"", "open = \"09:31\"", "[extended]"),
        ("close = \"20:00\"", "close = \"15:59\"", "[extended]"),
        (
            "extended = \"17:00\"",
            "extended = \"13:00\"",
            "[early_closes]",
        ),
        (
            "extended = \"17:00\"",
            "extended = \"20:01\"",
            "[early_closes]",
        ),
    ] {
        let reason = match at {
            "[extended]" => "do not enclose",
            _ => "inside the usual hours",
        };
        refused(EQUITY_FILE, from, to, at, reason);
    }
}

#[test]
fn a_calendar_without_a_source_or_with_a_lost_hour_is_refused() {
    let start = "source = { page = \"https://www.cboe.com/about";
    let error = changed(CBOE_FILE, start, "# = { page = \"")
        .unwrap_err()
        .to_string();
    assert!(error.contains("missing field `source`"), "{error}");
    // The clocks of Cairo skip the hour after midnight on Friday, 2027-04-30.
    let (_, text) = SHIPPED.iter().find(|(name, _)| *name == CBOE_FILE).unwrap();
    let text = text.replace("America/Chicago", "Africa/Cairo");
    let text = text.replace("open = \"08:30\"", "open = \"00:30\"");
    let other = |(name, shipped): &(&'static str, &'static str)| (*name, (*shipped).to_owned());
    let mut files: Vec<_> = SHIPPED.iter().map(other).collect();
    files.retain(|(name, _)| *name != CBOE_FILE);
    files.push((CBOE_FILE, text));
    let files: Vec<_> = files.iter().map(|(name, text)| (*name, &**text)).collect();
    let error = Registry::read(&files).unwrap_err().to_string();
    assert!(
        error.contains("line 9: the clocks of this zone skip or repeat a time"),
        "{error}"
    );
}

#[test]
fn a_wrong_instrument_is_refused_with_its_line_and_the_reason() {
    let class = "trading_class = \"SPXW\"";
    for (from, to, at, reason) in [
        (
            "symbol = \"SPX\"",
            "symbol = \"SPY\"",
            "symbol",
            "another symbol",
        ),
        (
            "symbol = \"SPX\"",
            "symbol = \"ES\"",
            "symbol",
            "unknown variant",
        ),
        (class, "", "symbol", "have a trading class"),
        (class, "trading_class = \"SPXX\"", "SPXX", "needs a record"),
        (
            "multiplier = 100",
            "multiplier = 10",
            "trading_class",
            "needs a record",
        ),
        (
            "multiplier = 100",
            "multiplier = 0",
            "multiplier = 0",
            "between 1 and 1000",
        ),
        (
            "multiplier = 100",
            "multiplier = 1001",
            "1001",
            "between 1 and 1000",
        ),
        (
            "strike_step = \"5\"",
            "strike_step = \"0\"",
            "strike_step",
            "not above zero",
        ),
        (
            "strike_step = \"5\"",
            "strike_step = 5.0",
            "strike_step",
            "invalid type",
        ),
        (
            "display_order = 1",
            "display_order = 0",
            "display_order",
            "between 1 and 99",
        ),
        (
            "display_order = 1",
            "display_order = 100",
            "display_order",
            "between 1 and 99",
        ),
        (
            "currency = \"USD\"",
            "currency = \"EUR\"",
            "EUR",
            "unknown variant",
        ),
        (
            "reason = \"The first record\"",
            "reason = \" \"",
            "reason = \" \"",
            "needs its reason",
        ),
        (
            "below = \"3.00\"",
            "below = \"3.01\"",
            "3.01",
            "price steps",
        ),
        (
            "normal = \"15:00\"",
            "normal = \"15:01\"",
            "[[series]]",
            "after the settlement",
        ),
        (
            "early_close = \"12:00\"",
            "early_close = \"12:01\"",
            "[[series]]",
            "after the settlement",
        ),
        (
            "normal = \"15:00\"",
            "normal = \"03:00\"",
            "[[series]]",
            "not after the open",
        ),
        (
            "early_close = \"12:00\"",
            "early_close = \"08:30\"",
            "[[series]]",
            "not after the open",
        ),
        (
            "session = \"rth\"",
            "session = \"eth\"",
            "session",
            "no extended hours",
        ),
        (
            "class = \"SPX\"\n",
            "class = \"SPY\"\n",
            "class = \"SPY\"",
            "SPY has a record of this class too",
        ),
        (
            "display_order = 1",
            "display_order = 3",
            "display_order",
            "QQQ has the same display order",
        ),
        (
            "class = \"SPXW\"\nversion = 1",
            "class = \"SPXW\"\nversion = 2",
            "[[series]]",
            "without a gap",
        ),
    ] {
        refused(SPX_FILE, from, to, at, reason);
    }
    let traded = "display_order = 4\ntrading_class = \"VIX\"";
    refused(
        VIX_FILE,
        "display_order = 4",
        traded,
        "symbol",
        "the VIX has none",
    );
    // On the first day of the calendar too, here the only one that closes early.
    let friday = "    \"20271126\", # Friday, the day after Thanksgiving\n";
    let early = ("early_close = \"12:00\"", "early_close = \"03:00\"");
    let error = changed_in(&[(CBOE_FILE, friday, ""), (SPX_FILE, early.0, early.1)]);
    let error = error.unwrap_err().to_string();
    assert!(error.contains("not after the open"), "{error}");

    let record = SECOND_RECORD.replace("version = 2", "version = 1");
    let record = record.replace("SPXW", "VIX");
    let (_, vix) = SHIPPED.iter().find(|(name, _)| *name == VIX_FILE).unwrap();
    let last = vix.lines().last().unwrap();
    refused(
        VIX_FILE,
        last,
        &format!("{last}\n{record}"),
        "symbol",
        "there is no record",
    );
}

#[test]
fn a_file_that_is_not_there_is_named() {
    let files: Vec<_> = SHIPPED
        .iter()
        .copied()
        .filter(|(name, _)| *name != VIX_FILE)
        .collect();
    let error = Registry::read(&files).unwrap_err();
    assert_eq!(
        error.to_string(),
        "there is no file content/instruments/vix.toml"
    );
    let error = changed(SPX_FILE, "\"CBOE_INDEX_OPTIONS\"", "\"NONE\"").unwrap_err();
    assert_eq!(
        error.to_string(),
        "there is no file content/calendars/none.toml"
    );
}

#[test]
fn the_shipped_fees_of_an_execution() {
    let registry = shipped();
    let (spx, spy, qqq) = (UnderlyingId::Spx, UnderlyingId::Spy, UnderlyingId::Qqq);
    let (ibkr, tasty) = (VenueId::Ibkr, VenueId::Tastytrade);
    let (opens, closes) = ((Side::Buy, false), (Side::Sell, true));
    let money = |text| Money::parse(text, "USD").unwrap();
    // Each worked out by hand from the lines of the files.
    for (venue, underlying, order, qty, px, commission, exchange) in [
        // 2 × (0.58 + 0.0401 + 0.0022 + 0.025)
        (ibkr, spx, opens, 2, "4.00", "1.40", "1.2946"),
        // 0.49 + 0.0673 + 0.00329; the commission would be 0.50, and an order costs 1.00.
        (ibkr, spx, closes, 1, "0.05", "1.00", "0.56059"),
        (ibkr, spx, opens, 10, "0.04", "2.50", "5.573"),
        // 10 × (0.48 + 0.0673)
        (ibkr, spy, opens, 10, "2.00", "7.00", "5.473"),
        // 10 × 0.00329 more, and 20.60 for each million of 2,000.
        (ibkr, qqq, closes, 10, "2.00", "7.00", "5.5471"),
        // 20 × (0.10 + 0.65 + 0.01925 + 0.0008)
        (tasty, spx, opens, 20, "4.00", "20.00", "15.401"),
        (tasty, spx, closes, 20, "4.00", "0", "15.4668"),
        // 20 × (0.10 + 0.0240 + 0.0008)
        (tasty, qqq, opens, 20, "2.00", "10.00", "2.496"),
        // 20 × 0.00329 more, and 20.60 for each million of 4,000.
        (tasty, spy, closes, 20, "2.00", "0", "2.6442"),
    ] {
        let fill = Fill {
            qty: Qty::new(qty),
            px: px.parse().unwrap(),
        };
        let fees = registry.fees(underlying, venue).unwrap();
        let fees = fees.of_execution(order, Multiplier::new(100), &[], fill);
        let expected = Fees {
            commission: money(commission),
            exchange: money(exchange),
        };
        assert_eq!(fees, Ok(expected), "{venue} {underlying} {qty} at {px}");
    }
    for underlying in [spx, spy, qqq] {
        let exercise = |venue| registry.fees(underlying, venue).map(|fees| fees.exercise);
        assert_eq!(exercise(ibkr), Some(money("0")));
        assert_eq!(exercise(tasty), Some(money("5.00")));
        assert_eq!(exercise(VenueId::Sim), None);
    }
}

#[test]
fn a_wrong_fee_file_is_refused_with_its_line_and_the_reason() {
    let audit = "{ per_contract = \"0.0022\" }";
    let least = "least_per_order = \"1.00\"";
    for (from, to, at, reason) in [
        (
            audit,
            "{ below = \"9\", per_contract = \"0.0022\" }",
            "\"9\"",
            "do not rise",
        ),
        (
            audit,
            "{ below = \"-1\", per_contract = \"9\" }, { per_contract = \"0.0022\" }",
            "\"-1\"",
            "do not rise from above zero",
        ),
        (audit, "{}", "[{}]", "either for a contract or"),
        (
            audit,
            "{ per_contract = \"0.0022\", per_million = \"1\" }",
            "per_million = \"1\"",
            "either for a contract or",
        ),
        (
            audit,
            "{ per_contract = \"-0.0022\" }",
            "-0.0022",
            "out of range",
        ),
        (
            audit,
            "{ per_contract = 0.0022 }",
            "= 0.0022",
            "invalid type",
        ),
        (
            least,
            "least_per_order = \"1.00\"\nmost_per_order = \"0.99\"",
            "\"0.99\"",
            "below its least",
        ),
        (
            "side = \"SELL\"",
            "side = \"SALE\"",
            "SALE",
            "unknown variant",
        ),
        (
            "closing_is_free = false\nsource",
            "closing_is_free = false\n# source",
            ".commission]",
            "`source`",
        ),
    ] {
        refused(IBKR_FILE, from, to, at, reason);
    }
    let named = "fee_schedule = \"US_OPTIONS_STD\"\n";
    let none = "content/fees/ibkr.toml has no fee schedule US_FUTURES";
    refused(SPX_FILE, "US_OPTIONS_STD", "US_FUTURES", "US_FUTURES", none);
    refused(SPX_FILE, named, "", "symbol", "and a fee schedule");
    let vix = format!("{named}display_order = 4");
    refused(
        VIX_FILE,
        "display_order = 4",
        &vix,
        "symbol",
        "the VIX has none",
    );

    let without = |(name, _): &(&str, &str)| *name != "content/fees/tastytrade.toml";
    let files: Vec<_> = SHIPPED.iter().copied().filter(without).collect();
    let error = Registry::read(&files).unwrap_err().to_string();
    assert_eq!(error, "there is no file content/fees/tastytrade.toml");
}

/// Every file of these folders is read, and none has changed without a new version: a change of a
/// file changes its line here, and with it the version.
#[test]
fn a_shipped_file_changes_only_with_its_version() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let mut on_disk = Vec::new();
    for folder in ["content/calendars", "content/fees", "content/instruments"] {
        for file in std::fs::read_dir(format!("{root}{folder}")).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            on_disk.push(format!("{folder}/{name}"));
        }
    }
    on_disk.sort();
    let names: Vec<_> = SHIPPED.iter().map(|(name, _)| *name).collect();
    assert_eq!(on_disk, names);

    let shown: Vec<_> = SHIPPED
        .iter()
        .map(|(name, text)| {
            let version = text
                .lines()
                .find(|line| line.starts_with("version = "))
                .unwrap();
            // Git may give the files other line ends on Windows.
            let digest = Sha256::digest(text.replace("\r\n", "\n"));
            let digest: String = digest
                .iter()
                .take(8)
                .map(|byte| format!("{byte:02x}"))
                .collect();
            format!("{name} {version} {digest}")
        })
        .collect();
    let pinned = [
        "content/calendars/cboe_index_options.toml version = 2 17b26b8cc9e92206",
        "content/calendars/us_equity_options.toml version = 2 411c58fb7dcf9f5b",
        "content/fees/ibkr.toml version = 1 9b6305368b0e7b94",
        "content/fees/tastytrade.toml version = 1 53c14245fd6b5800",
        "content/instruments/qqq.toml version = 1 d80f5e6e3f96ce5e",
        "content/instruments/spx.toml version = 1 b5c5f1cbb37fae95",
        "content/instruments/spy.toml version = 1 4fec85beab728d5f",
        "content/instruments/vix.toml version = 1 c893ab668060e74d",
    ];
    assert_eq!(shown, pinned);
}

/// 33 §3: the sample day is a session day of a calendar that ships. So is every earlier day whose
/// bars it holds, and its quotes stand on the price steps of their series. The same holds for the day
/// that only tests play. The reader of these files is in `adapters` and cannot ask the registry.
#[test]
fn the_session_files_fit_the_shipped_calendar_and_series() {
    let registry = shipped();
    for text in [
        include_str!("../../../../content/sessions/sample_day.txt"),
        include_str!("../../../../testdata/sessions/stopped_trade.txt"),
    ] {
        let field = |name| text.lines().find_map(|line| line.strip_prefix(name));
        let day = date(field("date ").unwrap());
        let midnight = field("midnight ").unwrap();
        let midnight = midnight.strip_suffix(" America/New_York").unwrap();
        let midnight: i64 = midnight.parse().unwrap();
        let at = |days: i64, clock: &str| {
            let clock: ClockTime = clock.parse().unwrap();
            let seconds = midnight + days * 86_400 + i64::from(clock.minutes()) * 60;
            TsNs(seconds * 1_000_000_000)
        };
        let session = registry.session(InstrumentId::Spx, at(0, "00:00")).unwrap();
        assert_eq!(session.date, day);
        assert_eq!(session.regular.open, at(0, "09:30"));
        assert_eq!(session.regular.close, at(0, "16:00"));

        let mut days = 0;
        for line in text.lines().filter_map(|line| line.strip_prefix("- ")) {
            let (before, line) = line.split_once('/').unwrap();
            let open = at(before.parse().unwrap(), line.split_once(' ').unwrap().0);
            let session = registry.session(InstrumentId::Spx, open).unwrap();
            assert_eq!(session.regular.open, open, "{before}");
            days += 1;
        }
        assert!(days > 0);

        assert_eq!(field("contracts "), Some("SPXW:SPX"));
        let series = registry.series(UnderlyingId::Spx, &class("SPXW"), day);
        let grid = series.unwrap().tick_grid;
        let mut prices = 0;
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        let sides = lines
            .flat_map(|line| line.split(' '))
            .filter_map(|it| it.split_once('x'));
        for (price, _) in sides {
            let price: Px = price.parse().unwrap();
            assert_eq!(grid.down(price), Some(price));
            prices += 1;
        }
        assert!(prices > 0);
    }
}

/// The two days of the year on which the clocks are changed have 23 and 25 hours.
#[test]
fn a_day_goes_from_midnight_to_midnight_on_the_clocks_of_its_zone() {
    let zone = "America/New_York".parse().unwrap();
    let registry = shipped();
    for (day, first, hours) in [
        ("20270310", "2027-03-10T00:00:00-05:00", 24),
        ("20270314", "2027-03-14T00:00:00-05:00", 23),
        ("20271107", "2027-11-07T00:00:00-04:00", 25),
        ("20271231", "2027-12-31T00:00:00-05:00", 24),
    ] {
        let day = date(day);
        let [begins, ends] = day_of(&zone, day).unwrap();
        assert_eq!(registry.local_time(InstrumentId::Spy, begins), first);
        assert_eq!(ends.0 - begins.0, hours * 3_600_000_000_000, "{first}");
        assert_eq!(super::date(&zone, begins), Some(day));
        assert_eq!(super::date(&zone, TsNs(ends.0 - 1)), Some(day));
        assert_ne!(super::date(&zone, ends), Some(day));
    }
    let nowhere = "America/Nowhere".parse().unwrap();
    assert_eq!(day_of(&nowhere, date("20270310")), None);
}
