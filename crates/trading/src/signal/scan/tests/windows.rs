//! The trade windows: what a definition may write, and when they are open (12 §4, 05 §3a).

use super::*;
use intellect_core::calendar::{Span, ZoneName};

fn zone(name: &str) -> ZoneName {
    name.parse().unwrap()
}

fn read(texts: &[&str], zone: Option<&str>) -> Result<TradeWindows, Vec<WindowError>> {
    let texts: Vec<_> = texts.iter().map(|text| (*text).to_owned()).collect();
    TradeWindows::read(&texts, zone, clock_time)
}

const NEW_YORK: Option<&str> = Some("America/New_York");

/// The window that is open at this time of 2027-03-10 in New York.
fn open_at(windows: &TradeWindows, time: &str) -> Option<String> {
    windows.open_at(at(&format!("2027-03-10T{time}")), &today())
}

#[test]
fn a_window_is_read_in_each_way_that_the_specification_writes_it() {
    for (text, shown) in [
        ("09:35-15:30", "09:35-15:30"),
        ("09:35–15:30", "09:35-15:30"),
        ("09:35−15:30", "09:35-15:30"),
        ("open+5m–close−30m", "open+5m-close-30m"),
        ("open+5-close-30", "open+5m-close-30m"),
        ("open+0-close-0", "open+0m-close-0m"),
        ("open+5-open+60m", "open+5m-open+60m"),
        ("close-60-close-30", "close-60m-close-30m"),
        ("open+65535-close-65535", "open+65535m-close-65535m"),
    ] {
        let windows = read(&[text], NEW_YORK).unwrap();
        assert_eq!(windows.to_string(), format!("{shown} America/New_York"));
    }
    let both = read(&["09:35-11:30", "13:30-15:30"], Some("America/Chicago")).unwrap();
    assert_eq!(both.to_string(), "09:35-11:30, 13:30-15:30 America/Chicago");
    // Counted from the session it needs no zone of its own.
    let offsets = read(&["open+5-close-30"], None).unwrap();
    assert_eq!(offsets.to_string(), "open+5m-close-30m");
}

#[test]
fn a_text_that_is_no_window_is_refused() {
    for text in [
        "",
        "-",
        "09:35",
        "09:35-",
        "-15:30",
        "9:35-15:30",
        "09:35-24:00",
        "09:35 - 15:30",
        "09:35-15:30-16:00",
        "09:35-15:30 ET",
        "09:35/15:30",
        // One end by the clock and one by the session.
        "open+5-15:30",
        "09:35-close-30",
        "open-close",
        "open+5",
        "open-5-close-30",
        "open+5-close+30",
        "open+5m-close-30s",
        "open+5mm-close-30",
        "open+-close-30",
        "open++5-close-30",
        "open+05-close-30",
        "open+-5-close-30",
        "open+65536-close-30",
        "Open+5-close-30",
        "xopen+5-close-30",
    ] {
        let expected = WindowError::NotAWindow {
            place: 1,
            text: text.to_owned(),
        };
        let refused = read(&["09:35-15:30", text], NEW_YORK).unwrap_err();
        assert_eq!(refused, [expected], "{text:?}");
    }
}

#[test]
fn a_window_ends_after_its_start_on_one_day() {
    for text in [
        "15:30-09:35",
        "09:35-09:35",
        "22:00-04:00",
        "open+60-open+5",
        "open+5-open+5",
        "close-30-close-60",
        "close-30-close-30",
        "close-30-open+5",
    ] {
        let expected = WindowError::Empty {
            place: 0,
            text: text.to_owned(),
        };
        assert_eq!(read(&[text], NEW_YORK).unwrap_err(), [expected], "{text}");
    }
    for text in ["09:35-09:36", "open+5-open+6", "close-31-close-30"] {
        assert!(read(&[text], NEW_YORK).is_ok(), "{text}");
    }
}

#[test]
fn t_areq_032_a_window_without_a_zone_is_refused_and_none_is_guessed() {
    let no_zone = [WindowError::NoZone];
    assert_eq!(read(&["09:35-15:30"], None).unwrap_err(), no_zone);
    let mixed = ["open+5-close-30", "09:35-15:30", "10:00-11:00"];
    assert_eq!(read(&mixed, None).unwrap_err(), no_zone);
    // Short names do not say which rules of summer time hold.
    for zone in [
        "America/Nowhere",
        "",
        "et",
        "ET ",
        "EST",
        "EDT",
        "EST5EDT",
        "CT",
        "CST",
        "PT",
        "UTC",
        "New_York",
    ] {
        for windows in [["09:35-15:30"], ["open+5-close-30"]] {
            let refused = read(&windows, Some(zone)).unwrap_err();
            assert_eq!(refused, [WindowError::UnknownZone(zone.to_owned())]);
        }
    }
    assert_eq!(read(&[], NEW_YORK).unwrap_err(), [WindowError::None]);
}

#[test]
fn every_window_that_is_wrong_is_named_and_the_zone_beside_them() {
    let windows = ["9-10", "10:00-11:00", "15:30-09:35"];
    let wrong = |zone_error| {
        [
            WindowError::NotAWindow {
                place: 0,
                text: "9-10".to_owned(),
            },
            WindowError::Empty {
                place: 2,
                text: "15:30-09:35".to_owned(),
            },
            zone_error,
        ]
    };
    let refused = read(&windows, None).unwrap_err();
    assert_eq!(refused, wrong(WindowError::NoZone));
    let refused = read(&windows, Some("EST")).unwrap_err();
    assert_eq!(refused, wrong(WindowError::UnknownZone("EST".to_owned())));
}

/// 05 §3a: "ET" means exactly `America/New_York`. The record says the whole name.
#[test]
fn t_areq_032_et_is_new_york_in_winter_and_in_summer() {
    let windows = read(&["09:35-15:30"], Some("ET")).unwrap();
    assert_eq!(windows.to_string(), "09:35-15:30 America/New_York");
    for day in ["2027-03-10", "2027-07-07"] {
        let moment = |time: &str| {
            let (zone, day) = (zone("America/New_York"), day.replace('-', ""));
            let (day, time) = (day.parse().unwrap(), time.parse().unwrap());
            market::registry::instant(&zone, day, time).unwrap()
        };
        let session = REGISTRY
            .session(InstrumentId::Spx, moment("10:00"))
            .unwrap();
        for (time, open) in [("09:34", false), ("09:35", true), ("15:30", false)] {
            let window = windows.open_at(moment(time), session);
            assert_eq!(window.is_some(), open, "{day} {time}");
        }
    }
}

#[test]
fn t_areq_032_a_window_includes_its_start_and_excludes_its_end_in_its_own_zone() {
    let windows = |zone| read(&["09:35-11:30", "13:30-15:30"], Some(zone)).unwrap();
    let new_york = windows("America/New_York");
    let morning = Some("09:35-11:30".to_owned());
    let afternoon = Some("13:30-15:30".to_owned());
    for (time, expected) in [
        ("09:34", None),
        ("09:35", morning.clone()),
        ("11:29", morning.clone()),
        ("11:30", None),
        ("13:29", None),
        ("13:30", afternoon.clone()),
        ("15:29", afternoon),
        ("15:30", None),
    ] {
        assert_eq!(open_at(&new_york, time), expected, "{time}");
    }
    // The same texts in Chicago are an hour later on the clocks of New York.
    let chicago = windows("America/Chicago");
    for (time, expected) in [
        ("09:35", None),
        ("10:34", None),
        ("10:35", morning.clone()),
        ("12:29", morning),
        ("12:30", None),
    ] {
        assert_eq!(open_at(&chicago, time), expected, "{time}");
    }
    let last = TsNs(at("2027-03-10T11:30").0 - 1);
    assert_eq!(
        new_york.open_at(last, &today()).as_deref(),
        Some("09:35-11:30")
    );
}

#[test]
fn t_areq_032_an_offset_is_counted_from_the_session_and_follows_an_early_close() {
    let of = |text: &str| read(&[text], None).unwrap();
    let windows = of("open+5m-close-30m");
    let open = Some("open+5m-close-30m".to_owned());
    // From 09:30 to 16:00 in New York.
    for (time, expected) in [
        ("09:34", None),
        ("09:35", open.clone()),
        ("15:29", open.clone()),
        ("15:30", None),
    ] {
        assert_eq!(open_at(&windows, time), expected, "{time}");
    }
    let too_early = TsNs(at("2027-03-10T09:35").0 - 1);
    let last = TsNs(at("2027-03-10T15:30").0 - 1);
    assert_eq!(windows.open_at(too_early, &today()), None);
    assert_eq!(windows.open_at(last, &today()), open);
    let early = Session {
        regular: Span {
            open: at("2027-03-10T09:30"),
            close: at("2027-03-10T13:00"),
        },
        ..today()
    };
    let on_the_short_day = |windows: &TradeWindows, time: &str| {
        let open = windows.open_at(at(&format!("2027-03-10T{time}")), &early);
        open.is_some()
    };
    assert!(on_the_short_day(&windows, "12:29"));
    assert!(!on_the_short_day(&windows, "12:30"));
    let near_the_end = of("close-60-close-30");
    for (time, expected) in [("11:59", false), ("12:00", true), ("12:30", false)] {
        assert_eq!(on_the_short_day(&near_the_end, time), expected, "{time}");
    }
    let at_the_start = of("open+5-open+60");
    for (time, expected) in [("09:34", false), ("10:29", true), ("10:30", false)] {
        assert_eq!(on_the_short_day(&at_the_start, time), expected, "{time}");
    }
    // Longer than the short day: nothing is inside.
    let never = of("open+180-close-60");
    for time in ["12:00", "12:15", "12:30"] {
        assert!(!on_the_short_day(&never, time), "{time}");
    }
    // An offset that leads out of all time is not inside either.
    let far = Session {
        regular: Span {
            open: TsNs(i64::MAX - 1),
            close: TsNs(i64::MAX),
        },
        ..today()
    };
    assert_eq!(of("open+1-close-0").open_at(TsNs(i64::MAX), &far), None);
}

#[test]
fn a_time_is_said_in_the_zone_of_the_strategy_or_of_the_calendar() {
    let moment = at("2027-03-10T09:35");
    let shown = |windows: TradeWindows| windows.time_at(moment, &today());
    let new_york = read(&["09:35-15:30"], NEW_YORK).unwrap();
    assert_eq!(shown(new_york), "09:35 America/New_York");
    let offsets = read(&["open+5-close-30"], None).unwrap();
    assert_eq!(shown(offsets), "08:35 America/Chicago");
    // No calendar has such a zone.
    let nowhere = Session {
        zone: zone("America/Nowhere"),
        ..today()
    };
    let offsets = read(&["open+5-close-30"], None).unwrap();
    assert_eq!(offsets.time_at(moment, &nowhere), "now");
}

#[test]
fn t_a_018_refused_windows_say_in_plain_words_what_is_wrong() {
    let named = |place, text: &str| (place, text.to_owned());
    let (place, own) = named(2, "9-10");
    let not_a_window = WindowError::NotAWindow { place, text: own };
    let (place, own) = named(1, "15:30-09:35");
    let empty = WindowError::Empty { place, text: own };
    for (error, field, problem) in [
        (
            WindowError::None,
            "trade_windows",
            "There is no trade window. Add one",
        ),
        (
            not_a_window,
            "trade_windows[2]",
            "\"9-10\" is not a window. Write it as 09:35-15:30, or as open+5m-close-30m",
        ),
        (
            empty,
            "trade_windows[1]",
            "The window 15:30-09:35 does not end after its start on one day",
        ),
        (
            WindowError::NoZone,
            "time_zone",
            "A window with times of day needs its time zone",
        ),
        (
            WindowError::UnknownZone("EST".to_owned()),
            "time_zone",
            "\"EST\" is not a time zone. Write it as America/New_York, or as ET",
        ),
    ] {
        let reason = error.reason("spx_oss_2m");
        assert!(reason.fits_schema());
        assert_eq!(reason.code, ReasonCode::ConfigValidationFailed);
        let problems = [("field", text(field)), ("problem", text(problem))];
        let problems = EvidenceValue::Items(vec![evidence(problems)]);
        let expected = [("target", text("spx_oss_2m")), ("problems", problems)];
        assert_eq!(reason.evidence, evidence(expected));
    }
}
