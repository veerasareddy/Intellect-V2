//! What a bundle holds, and that nothing is read of one that is not whole.

use super::*;
use intellect_core::config::SettingValue;

/// `sha256` is computed outside this program with `shasum -a 256`, of the text without it.
const WRITTEN: &str = concat!(
    r#"{"build":"1.2.3","format":"intellect-settings","format_version":1,"#,
    r#""scanners_and_strategies":[],"#,
    r#""sha256":"78a3bdc1e67af91cd298835d16350e5006ddb5a153e3559df20a33b0e601d443","#,
    r#""values":{"backups.keep":15}}"#,
);

const CHANGED: &str = "the file was changed after Intellect wrote it. Use the one that was \
                       exported, or export again";

/// A scanner that says nothing but its name.
fn scanner() -> Value {
    json!({
        "id": "sc_00000001",
        "body": {
            "kind": "SCANNER", "name": "Mine", "catalogue_version": 1, "instrument": null,
            "direction": null, "cooldown_seconds": null, "price_min": null, "price_max": null,
            "delta_min": null, "delta_max": null, "condition": null,
        },
    })
}

fn values(more: &[&str]) -> Values {
    let ids = ["backups.keep"].iter().chain(more);
    let values = ids.map(|id| ((*id).to_owned(), SettingValue::Int(15)));
    values.collect()
}

/// The text of a bundle with this change in it and a checksum that fits.
fn changed(change: impl FnOnce(&mut Value)) -> String {
    let mut bundle: Value = serde_json::from_str(WRITTEN).unwrap();
    bundle.as_object_mut().unwrap().remove(CHECKSUM);
    change(&mut bundle);
    let sum = checksum(&bundle);
    bundle[CHECKSUM] = sum.into();
    bundle.to_string()
}

fn problem(text: &str) -> String {
    read(text).unwrap_err().to_string()
}

#[test]
fn t_fsm_101_a_bundle_names_its_build_and_comes_back_as_it_was_written() {
    let written = write(&values(&[]), Vec::new(), "1.2.3");
    assert_eq!(written, WRITTEN);
    let (values_of_it, carried) = read(&written).unwrap();
    assert_eq!(json!(values_of_it), json!({"backups.keep": 15}));
    assert!(carried.is_empty());

    let text = changed(|bundle| bundle["scanners_and_strategies"] = json!([scanner()]));
    let (_, carried) = read(&text).unwrap();
    let ids: Vec<_> = carried.iter().map(|one| one.id.to_string()).collect();
    assert_eq!(ids, ["sc_00000001"]);
    assert_eq!(write(&values(&[]), carried, "1.2.3"), text);
}

#[test]
fn t_fsm_103_each_scanner_and_strategy_of_a_bundle_has_an_id_of_its_own() {
    let with = |ids: &[&str]| {
        let own = ids.iter().map(|id| {
            let mut own = scanner();
            own["id"] = json!(id);
            own
        });
        let own: Vec<_> = own.collect();
        changed(|bundle| bundle["scanners_and_strategies"] = own.into())
    };
    assert!(read(&with(&["sc_00000001", "sc_00000002"])).is_ok());
    for (ids, wrong) in [
        (&["sc_00000001", "sc_00000001"][..], "sc_00000001"),
        (&["No id"], "No id"),
        (&[""], ""),
    ] {
        let expected = format!(
            "the file has a scanner or a strategy with the id {wrong:?}, which is no such id or \
             stands there twice"
        );
        assert_eq!(problem(&with(ids)), expected);
    }
}

#[test]
fn t_fsm_101_a_bundle_leaves_out_the_modes_and_the_facts_of_the_instruments() {
    let left_out = [
        "instrument.SPX.multiplier",
        "instrument.SPX.strike_step",
        "instrument.SPX.tick_grid",
        "instrument.SPX.calendar",
    ];
    let mut every = values(&left_out);
    every.extend(values(&MODE_FIELDS));
    assert_eq!(write(&every, Vec::new(), "1.2.3"), WRITTEN);
    // A setting of an instrument is the owner's.
    let window = values(&["instrument.SPX.strike_window"]);
    let (read, _) = read(&write(&window, Vec::new(), "1.2.3")).unwrap();
    assert!(read.contains_key("instrument.SPX.strike_window"));
}

#[test]
fn t_fsm_103_a_bundle_that_is_not_whole_is_not_read() {
    let other = "the file is no settings export of Intellect";
    for text in [
        "{}".to_owned(),
        changed(|bundle| bundle["format"] = "other".into()),
        changed(|bundle| bundle["format"] = 1.into()),
        changed(|bundle| bundle["format_version"] = 0.into()),
        changed(|bundle| bundle["format_version"] = "1".into()),
    ] {
        assert_eq!(problem(&text), other, "{text}");
    }
    for text in ["", "[]", "15", "{", "{} {}"] {
        let problem = problem(text);
        assert!(
            problem.starts_with("the file is no JSON object: "),
            "{text}: {problem}"
        );
    }

    for (from, to) in [(":15", ":16"), ("1.2.3", "1.2.4"), ("sha256", "sha257")] {
        let text = WRITTEN.replace(from, to);
        assert_ne!(text, WRITTEN);
        assert_eq!(problem(&text), CHANGED, "{text}");
    }

    let shape = "the file does not have the right parts: ";
    for text in [
        changed(|bundle| bundle["more"] = 1.into()),
        changed(|bundle| bundle["build"] = 1.into()),
        changed(|bundle| bundle["values"] = json!([])),
        changed(|bundle| bundle["values"]["backups.keep"] = json!(15.5)),
        changed(|bundle| bundle["values"]["backups.keep"] = json!({})),
        changed(|bundle| drop(bundle.as_object_mut().unwrap().remove("values"))),
        changed(|bundle| {
            let bundle = bundle.as_object_mut().unwrap();
            bundle.remove("scanners_and_strategies");
        }),
        changed(|bundle| {
            let mut own = scanner();
            own["more"] = 1.into();
            bundle["scanners_and_strategies"] = json!([own]);
        }),
        changed(|bundle| {
            let mut own = scanner();
            own["body"]["more"] = 1.into();
            bundle["scanners_and_strategies"] = json!([own]);
        }),
        changed(|bundle| {
            let mut own = scanner();
            own["body"]["kind"] = "OTHER".into();
            bundle["scanners_and_strategies"] = json!([own]);
        }),
    ] {
        let problem = problem(&text);
        assert!(problem.starts_with(shape), "{text}: {problem}");
    }
}

/// The checksum is right each time: it is that of what is read. A program that opens the file can
/// put a mark before it or other line ends into it.
#[test]
fn t_fsm_103_a_bundle_in_another_form_is_not_read() {
    let keep = r#""backups.keep":15"#;
    let format = r#""format_version":1"#;
    for (from, to) in [
        (keep, r#""backups.keep":90,"backups.keep":15"#),
        (format, r#""format_version":2,"format_version":1"#),
        (r#""sha256""#, r#""sha256":"","sha256""#),
        (keep, r#""backups.keep": 15"#),
        (",", ",\r\n"),
        (r#"{"build""#, "\u{feff}{\"build\""),
        ("15}}", "15}}\r\n"),
        ("15}}", "15}}\n\n"),
        ("15}}", "15}} "),
    ] {
        let text = WRITTEN.replace(from, to);
        assert_ne!(text, WRITTEN);
        assert_eq!(problem(&text), CHANGED, "{text}");
    }
    assert!(read(&format!("{WRITTEN}\n")).is_ok());
}

/// An owner keeps such a file for years. This one is of the first build and is never changed: a
/// build that writes another form gets another number for it and reads this one all the same. Its
/// bodies are those of `testdata/golden/definitions.json`, and its checksum was computed outside
/// this program. No build has the settings `old.…`.
#[test]
fn t_fsm_101_every_build_reads_the_first_format_and_this_one_writes_it() {
    let stored = include_str!("../../../../../testdata/exports/settings-1.json");
    let (values, carried) = read(stored).unwrap();
    let ids: Vec<_> = carried.iter().map(|one| one.id.to_string()).collect();
    assert_eq!(ids, ["sc_7f3k2q4m", "st_m2x9d1ab"]);
    let half = SettingValue::Pct("0.50".parse().unwrap());
    let same = [
        ("backups.keep", SettingValue::Int(15)),
        ("old.name", SettingValue::Flag(true)),
        ("old.share", half),
        ("old.unset", SettingValue::Unset),
    ];
    let same: Values = same.map(|(id, value)| (id.to_owned(), value)).into();
    assert_eq!(values.len(), same.len());
    assert_eq!(write(&same, carried, "0.1.0"), stored);
}

/// Its checksum can be another one, so that is not looked at.
#[test]
fn t_fsm_103_a_bundle_of_a_newer_build_says_so() {
    let newer = WRITTEN.replace(r#""format_version":1"#, r#""format_version":2"#);
    let expected = "a newer Intellect made the file: its format is 2, and this one reads 1";
    assert_eq!(problem(&newer), expected);
}

#[test]
fn t_fsm_103_a_bundle_is_read_up_to_one_mebibyte_and_not_above() {
    let build = "1".repeat(MAX_BYTES - WRITTEN.len());
    let whole = changed(|bundle| bundle["build"] = format!("1.2.3{build}").into());
    assert_eq!(whole.len(), MAX_BYTES);
    assert!(read(&whole).is_ok());
    let expected = "the file has 1048577 bytes, and no more than 1048576 are read";
    assert_eq!(problem(&format!("{whole}\n")), expected);
}
