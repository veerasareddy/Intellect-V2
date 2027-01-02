//! Records what this engine answers, for the browser tests of the UI: they replay the files and
//! never an answer that somebody wrote (REQ-UI-057). Time and ids are fixed, so every run gives the
//! same bytes on every system.

#![cfg(test)]
#![forbid(unsafe_code)]

mod in_force;
#[path = "../src/memory_store.rs"]
mod memory_store;

use api::envelope::{Refusal, read_request};
use api::ops::transport::{OneTopic, Topic, TopicCall, TopicList};
use in_force::put_in_force;
use intellect_core::event::EventType;
use intellect_core::id::{PayloadHash, SeededIds};
use intellect_core::reason::ReasonCode;
use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
use memory_store::MemoryStore;
use runtime::engine::{DataDir, Engine, InstanceLock, Starting, SubscriberId, Subscription};
use runtime::player::Restart;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::thread;
use std::time::Duration;
use storage::read::Reader;

/// From the folder of this crate, in which `cargo test` runs.
const FOLDER: &str = "../../ui/tests/fixtures";

const WRITE: &str = "cargo test -p runtime --test recordings -- --ignored";

/// 2026-01-01.
const NOW: TsNs = TsNs(1_767_225_600_000_000_000);

const CONFIG: &str = r#"{"op":"subscribe","topics":["config"]}"#;
const SCHEMA: &str = r#"{"op":"config.schema","request":{}}"#;

/// The test values that are sent. A file has `NOT_STORED` where one of them stood.
const PASSWORD: &str = "correct horse battery";
const WRONG: &str = "correct horse staple";
const SHORT: &str = "short";
const NOT_STORED: &str = "not stored";
/// The `reauth` of a change that asks for no password.
const NO_PASSWORD: &str = "null";
/// The keys of a request or an answer whose values are never written.
const SECRETS: [&str; 3] = ["password", "password_again", "recovery_code"];

/// Twelve hours and one second: a session that nobody used is over (21 §5).
const AFTER_A_SESSION_NS: i64 = 43_201 * 1_000_000_000;

/// The number of the first command that only sets the engine up.
const SETUP: u64 = 1000;

/// What the sign-in card asks. It asks for the state every few seconds until the pages open, so an
/// answer stands after each of its commands, also after the last one.
const STATUS: &str = r#"{"op":"system.status","request":{}}"#;
const VERSION: &str = r#"{"op":"system.version","request":{}}"#;

/// What has happened to the engine before the recording starts.
#[derive(Clone, Copy, PartialEq)]
enum Before {
    NoOwner,
    /// The owner exists, their code is confirmed, they left the set-up list with "Do not show this
    /// again" ticked, and nobody is signed in.
    SignedOut,
    /// As `SignedOut`, but the owner has not left the set-up list yet: it is due at the sign-in.
    SetupDue,
    /// The owner chose a password and the app was closed before the recovery code was confirmed.
    /// It is opened again and nobody is signed in.
    CodeNotConfirmed,
    /// The same, and the sample day (33 §5) is played from its first moment on.
    Playing,
    /// The same as `Playing`, but the day stands still in its first second. The venue has answered.
    Loaded,
    /// The same as `Loaded`, with a capital that reaches one contract (M1-44).
    LoadedForATrade,
    /// The day plays and has come to `HOLDS`, with a capital for orders by hand beside the trade.
    Holding,
    /// The same two seconds later. The owner has ordered this quantity at this limit, and each answer
    /// of the venue has left so many records.
    Ordered(&'static str, &'static str, &'static [usize]),
    /// The owner exists as above, and the last LOAD did not load its session.
    NotLoaded,
    /// As `SignedOut`, and the scanners and the strategy of SPX are ACTIVE. This test wrote the records
    /// that applied them, because no command of this build does (M1-20).
    InForce,
    /// The same, and another build wrote the version of a scanner that is ACTIVE.
    NotReadable,
}

/// Sends the lines of one recording.
type Script = fn(&mut Recorder);

const FEEDS: &str = r#"{"op":"market.feed_health","request":{}}"#;
/// It only turns a wait for records that never come into a failure.
const LIMIT: Duration = Duration::from_secs(60);
/// How long one look waits for the next record.
const LOOK: Duration = Duration::from_millis(10);

/// Every query of the market, for the sample day.
const MARKET: [&str; 12] = [
    r#"{"op":"market.quotes","request":{"symbols":["SPX","SPY","QQQ","VIX"]}}"#,
    r#"{"op":"market.expiries","request":{"symbol":"SPX"}}"#,
    r#"{"op":"market.chain","request":{"symbol":"SPX","expiry":"20270310"}}"#,
    r#"{"op":"market.bars","request":{"symbol":"SPX","tf":"5m","sessions":1}}"#,
    r#"{"op":"market.bars","request":{"symbol":"SPX","tf":"1m","sessions":1}}"#,
    concat!(
        r#"{"op":"market.bars","request":{"contract_id":"SPXW:SPX:20270310:5990:C","#,
        r#""tf":"2m","sessions":1}}"#,
    ),
    FEEDS,
    r#"{"op":"market.history_readiness","request":{}}"#,
    r#"{"op":"market.intelligence","request":{"symbol":"SPX"}}"#,
    r#"{"op":"market.strikes","request":{"symbol":"SPX"}}"#,
    r#"{"op":"market.context","request":{"symbol":"SPX"}}"#,
    r#"{"op":"tracking.market_context","request":{"symbol":"SPX"}}"#,
];

/// What the Manual page asks when its tab of an instrument without options is chosen.
const WITHOUT_OPTIONS: [&str; 2] = [
    r#"{"op":"market.expiries","request":{"symbol":"SPY"}}"#,
    r#"{"op":"market.bars","request":{"symbol":"SPY","tf":"1m","sessions":1}}"#,
];

/// The pages follow each price on its own topic, and let it go when they are left.
const PRICE_TOPICS: [&str; 8] = [
    r#"{"op":"subscribe","topics":["quotes:VIX"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:VIX"]}"#,
    r#"{"op":"subscribe","topics":["quotes:SPX"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:SPX"]}"#,
    r#"{"op":"subscribe","topics":["quotes:SPY"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:SPY"]}"#,
    r#"{"op":"subscribe","topics":["quotes:QQQ"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:QQQ"]}"#,
];

const MARKET_TOPICS: &str = concat!(
    r#"{"op":"subscribe","topics":["quotes:SPX","quotes:SPY","quotes:VIX","#,
    r#""chain:SPX:20270310","bars:SPX:5m"]}"#,
);

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";

/// What the pages of the Studio ask when they are shown.
const STUDIO: [&str; 4] = [
    r#"{"op":"subscribe","topics":["studio"]}"#,
    r#"{"op":"studio.definitions","request":{}}"#,
    r#"{"op":"studio.templates","request":{}}"#,
    r#"{"op":"studio.catalogue","request":{}}"#,
];

const DECISIONS: &str = concat!(
    r#"{"op":"decisions.list","request":{"instrument":"SPX","outcome":null,"#,
    r#""before":null,"limit":200}}"#,
);
const TRADES: &str = concat!(
    r#"{"op":"trades.list","request":{"day":null,"book":null,"side":null,"#,
    r#""strategy":null,"scanner":null,"result":null,"before":null}}"#,
);

/// With the fields that the page names: a recording is found by the whole line.
const DEFINITIONS: &str = r#"{"op":"studio.definitions","request":{"kind":null,"state":null}}"#;
const MODE: &str = r#"{"op":"mode.get","request":{}}"#;

/// The figures of the book PAPER, for each choice of the days.
const FIGURES: [&str; 3] = [
    r#"{"op":"stats.single","request":{"book":"PAPER","days":1}}"#,
    r#"{"op":"stats.single","request":{"book":"PAPER","days":7}}"#,
    r#"{"op":"stats.single","request":{"book":"PAPER","days":null}}"#,
];

/// The same of the book DRY, in which a played day is.
const FIGURES_OF_THE_DAY: [&str; 3] = [
    r#"{"op":"stats.single","request":{"book":"DRY","days":null}}"#,
    r#"{"op":"stats.single","request":{"book":"DRY","days":1}}"#,
    r#"{"op":"stats.single","request":{"book":"DRY","days":7}}"#,
];

/// The Trade Story page asks again when one of these has news, and lets them go when it is left. The
/// topic `mode` it shares with the top bar.
const STORY_TOPICS: [&str; 2] = [
    r#"{"op":"subscribe","topics":["trades","decisions","scanners"]}"#,
    r#"{"op":"unsubscribe","topics":["trades","decisions","scanners"]}"#,
];

/// What the Portfolio page asks besides the trades and the figures, and the topic that it and
/// Analytics follow. The unsubscribe is what they send when they are left.
const PORTFOLIO: [&str; 5] = [
    r#"{"op":"subscribe","topics":["trades"]}"#,
    r#"{"op":"unsubscribe","topics":["trades"]}"#,
    r#"{"op":"portfolio.summary","request":{}}"#,
    r#"{"op":"portfolio.growth","request":{}}"#,
    r#"{"op":"venues.list","request":{}}"#,
];

/// What the Trade Story page asks before it knows an id.
const STORY: [&str; 11] = [
    STORY_TOPICS[0],
    r#"{"op":"market.context","request":{"symbol":"SPX"}}"#,
    r#"{"op":"scanners.list","request":{}}"#,
    r#"{"op":"signals.tape","request":{"limit":200}}"#,
    DECISIONS,
    concat!(
        r#"{"op":"decisions.list","request":{"instrument":"SPY","outcome":null,"#,
        r#""before":null,"limit":200}}"#,
    ),
    concat!(
        r#"{"op":"decisions.list","request":{"instrument":"QQQ","outcome":null,"#,
        r#""before":null,"limit":200}}"#,
    ),
    TRADES,
    concat!(
        r#"{"op":"trades.list","request":{"day":"20270310","book":null,"side":null,"#,
        r#""strategy":null,"scanner":null,"result":null,"before":null}}"#,
    ),
    MODE,
    STATUS,
];

/// What the Dashboard asks when it is shown, and the topics it lets go when it is left; then what
/// the Positions page asks of the day, which a figure of the Dashboard opens.
const DASHBOARD: [&str; 8] = [
    r#"{"op":"subscribe","topics":["risk","trades","studio"]}"#,
    r#"{"op":"unsubscribe","topics":["risk","trades","studio"]}"#,
    r#"{"op":"dashboard.summary","request":{}}"#,
    r#"{"op":"market.history_readiness","request":{}}"#,
    TRADES,
    DEFINITIONS,
    STATUS,
    r#"{"op":"stats.single","request":{"book":"DRY","days":1}}"#,
];
/// What the top bar asks of the safety state when the pages open. It follows the topic from then on.
const SAFETY: [&str; 2] = [
    r#"{"op":"subscribe","topics":["safety"]}"#,
    r#"{"op":"unsubscribe","topics":["safety"]}"#,
];
/// What the Positions page and the top bar follow. The page has each list whole after a command
/// (`Recorder::comes_to`), so the recorder lets the topics go at once.
const POSITIONS_TOPICS: [&str; 10] = [
    r#"{"op":"subscribe","topics":["mode"]}"#,
    r#"{"op":"unsubscribe","topics":["mode"]}"#,
    SAFETY[0],
    SAFETY[1],
    r#"{"op":"subscribe","topics":["system"]}"#,
    r#"{"op":"unsubscribe","topics":["system"]}"#,
    r#"{"op":"subscribe","topics":["positions"]}"#,
    r#"{"op":"unsubscribe","topics":["positions"]}"#,
    r#"{"op":"subscribe","topics":["orders"]}"#,
    r#"{"op":"unsubscribe","topics":["orders"]}"#,
];

/// What that page asks every few seconds, so an answer stands after each command.
const POSITIONS_READS: [&str; 3] = [STATUS, PORTFOLIO[4], FIGURES_OF_THE_DAY[1]];

/// 11:50:58. The trade holds its contract since 11:45:57, and the ask is 4.90 for 12 contracts.
const HOLDS: i64 = at_ns(11, 50, 58);

const PLAYER: &str = r#"{"op":"subscribe","topics":["player"]}"#;
const PLAYER_ENDED: &str = r#"{"op":"unsubscribe","topics":["player"]}"#;
const EVENTS: &str = r#"{"op":"subscribe","topics":["events"]}"#;
const EVENTS_ENDED: &str = r#"{"op":"unsubscribe","topics":["events"]}"#;

/// A LOAD as the page sends it, with what the owner typed and no token.
fn load_of(capital: &str) -> String {
    let fields = r#""session":"sample-day","runs":"SHIPPED","token":null"#;
    format!(r#"{{"action":"LOAD",{fields},"start_capital":"{capital}"}}"#)
}

const LEAVE: &str = r#"{"action":"LEAVE","token":null}"#;

fn with_token(body: &str, token: &Value) -> String {
    body.replacen(r#""token":null"#, &format!(r#""token":{token}"#), 1)
}

/// From `NOW` to 10:00 in New York on 2026-01-02: the market is open.
const TO_AN_OPEN_MARKET_NS: i64 = 39 * 3_600 * 1_000_000_000;

/// From `NOW` to 20:00 in New York on that Friday: no market opens before Monday.
const TO_A_QUIET_EVENING_NS: i64 = 49 * 3_600 * 1_000_000_000;

const SECOND: i64 = 1_000_000_000;

/// The day begins at 09:29:00 in New York.
const fn at_ns(hour: i64, minute: i64, second: i64) -> i64 {
    ((hour * 60 + minute - (9 * 60 + 29)) * 60 + second) * 1_000_000_000
}

/// The venue answers after a quarter of a second, and the core looks at each tenth.
const ANSWERED: i64 = 300_000_000;

/// Every file, what came before it, and what is sent to a fresh engine for it.
const RECORDINGS: [(&str, Before, Script); 41] = [
    // The page lists the days, is refused an amount that is too large to hold, and loads the day.
    // Nothing asks for a confirmation of the restart.
    ("player-load.json", Before::SignedOut, |engine| {
        engine.later(TO_A_QUIET_EVENING_NS);
        engine.sign_in();
        engine.send(r#"{"op":"player.sessions","request":{}}"#);
        engine.command("player.control", &load_of(&"9".repeat(40)));
        engine.command("player.control", &load_of("25000"));
    }),
    // The same while the market is open: the engine asks first (19 §4). The question is closed and
    // comes again, the token of the first one is out of date, and that of the last one counts.
    ("player-load-asked.json", Before::SignedOut, |engine| {
        engine.later(TO_AN_OPEN_MARKET_NS);
        engine.sign_in();
        engine.send(r#"{"op":"player.sessions","request":{}}"#);
        let load = load_of("25000");
        let first = engine.is_asked(&load);
        engine.is_asked(&load);
        let last = engine.is_asked(&with_token(&load, &first));
        engine.command("player.control", &with_token(&load, &last));
    }),
    // The same with an open position and a sell that rests at the broker. A normal start has no
    // trading core yet (M2), so the test puts into the answer what a core has said to such a stop.
    (
        "player-load-open-position-by-the-test.json",
        Before::SignedOut,
        |engine| {
            engine.later(TO_AN_OPEN_MARKET_NS);
            engine.sign_in();
            engine.send(r#"{"op":"player.sessions","request":{}}"#);
            engine.has_a_position = true;
            engine.confirmed(&load_of("25000"));
        },
    ),
    // The new process at the sign-in card: the day is left without signing in (33 §5).
    ("player-locked-leave.json", Before::Loaded, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        engine.confirmed(LEAVE);
    }),
    // The new process: the day stands still, is stepped, played, paused and left.
    ("player-day.json", Before::Loaded, |engine| {
        engine.sign_in();
        engine.command("player.control", r#"{"action":"STEP"}"#);
        engine.command("player.control", r#"{"action":"PLAY"}"#);
        engine.command("player.control", r#"{"action":"PAUSE"}"#);
        engine.command("player.control", r#"{"action":"PLAY"}"#);
        // This capital reaches no contract, so none of the eleven signals is a trade. The step went
        // from where the day stood to the next whole second, so far is the day ahead of the clock.
        let at = |hour, minute, second| at_ns(hour, minute, second) + ANSWERED;
        for (hour, minute) in [(10, 21), (10, 23), (11, 43), (11, 45), (11, 49), (12, 57)] {
            engine.told(at(hour, minute, 59), 1);
        }
        for minute in [1, 7, 17, 21, 33] {
            engine.told(at(13, minute, 59), 1);
        }
        // The last message of the day comes at 16:00:59: the day is over, and SPX and VIX fall
        // silent.
        engine.told(at(16, 1, 14), 2);
        engine.later(at(16, 1, 20));
        engine.command("player.control", r#"{"action":"PAUSE"}"#);
        engine.confirmed(LEAVE);
        // The mark of the stop.
        engine.awaited(&Topic::Events, 1);
    }),
    // The trade of the day from its signal to its receipt, and the signals around it.
    ("player-trade.json", Before::LoadedForATrade, |engine| {
        engine.trades_once();
        engine.confirmed(LEAVE);
        // The mark of the stop.
        engine.awaited(&Topic::Events, 1);
    }),
    // The same day, and the Trade Story page is opened after the trade.
    ("trade-story.json", Before::LoadedForATrade, |engine| {
        engine.trades_once();
        engine.tells_the_story();
        engine.send(STORY_TOPICS[1]);
    }),
    // The same day, and the Dashboard is opened after the trade.
    // The top bar's safety state is the engine's, so that it and the Dashboard tell of one engine.
    ("dashboard.json", Before::LoadedForATrade, |engine| {
        engine.sign_in();
        engine.send_all(&SAFETY);
        engine.plays_the_trade();
        engine.send_all(&DASHBOARD);
        engine.tells_the_story();
        engine.send(STORY_TOPICS[1]);
        // The Options page, which the option history opens: its figures and the price of SPX.
        engine.send(MARKET[8]);
        engine.send_all(&PRICE_TOPICS[2..4]);
    }),
    // The same day with a capital that reaches no contract: two reasons and no trade.
    ("trade-story-no-trade.json", Before::Loaded, |engine| {
        engine.sign_in();
        engine.command("player.control", r#"{"action":"PLAY"}"#);
        for (hour, minute) in [(10, 22), (10, 24), (11, 44), (11, 46), (11, 50)] {
            engine.told(at_ns(hour, minute, 0), 1);
        }
        engine.command("player.control", r#"{"action":"PAUSE"}"#);
        engine.tells_the_story();
    }),
    // Every page is visited while the day stands in its first second.
    ("player-pages.json", Before::Loaded, |engine| {
        engine.sign_in();
        engine.config_opened();
        engine.send_all(&MARKET);
        engine.send_all(&WITHOUT_OPTIONS);
        engine.send_all(&PRICE_TOPICS);
        engine.send(MARKET_TOPICS);
        engine.send_all(&STORY_TOPICS);
        engine.send(MODE);
        engine.send_all(&FIGURES);
        engine.send_all(&FIGURES_OF_THE_DAY);
        engine.send(TRADES);
        engine.send_all(&PORTFOLIO);
    }),
    // An order by hand asks for more contracts than the ask has, so the rest works on.
    (
        "positions-partial-fill.json",
        Before::Ordered("20", "4.90", &[11, 2]),
        |engine| {
            engine.opens_positions();
        },
    ),
    // An entry below the market works without a position. The simulator changes no order that works,
    // so the change is refused, and the order is cancelled.
    (
        "positions-entry.json",
        Before::Ordered("1", "4.50", &[1]),
        |engine| {
            engine.opens_positions();
            let orders: Value = serde_json::from_str(&engine.settled(&Topic::Orders)).unwrap();
            let order = orders["data"]["orders"][0]["order_id"].clone();
            engine.reads_positions(&order);
            let change = format!(r#"{{"order_id":{order},"limit_px":"4.4","qty":"1"}}"#);
            engine.command("orders.modify", &change);
            engine.reads_positions(&order);
            let cancel = format!(r#"{{"order_id":{order}}}"#);
            engine.command("orders.cancel", &cancel);
            engine.comes_to(1, &[3], HOLDS + 3 * SECOND);
            engine.reads_positions(&order);
        },
    ),
    // The sale is on its way first, and ten seconds later it is done.
    ("positions-flatten.json", Before::Holding, |engine| {
        let trade = engine.opens_positions();
        engine.command("positions.flatten", &format!(r#"{{"trade_id":{trade}}}"#));
        engine.comes_to(3, &[], HOLDS);
        engine.comes_to(3, &[5, 9, 4], HOLDS + 10 * SECOND);
        engine.send_all(&POSITIONS_READS);
    }),
    // Two positions, sold with one command.
    (
        "positions-flatten-all.json",
        Before::Ordered("1", "4.90", &[12, 2]),
        |engine| {
            engine.opens_positions();
            engine.command("positions.flatten_all", "{}");
            engine.comes_to(6, &[10, 17, 8], HOLDS + 10 * SECOND);
            engine.send_all(&POSITIONS_READS);
        },
    ),
    // The owner takes the position over, gives it back and sells it at a price of their own.
    ("positions-manage.json", Before::Holding, |engine| {
        let trade = engine.opens_positions();
        let takes = r#""policy":"USER_MANAGED","target_on":true"#;
        let gives = r#""policy":"SYSTEM_MANAGED""#;
        for (at, policy) in [(1, takes), (2, gives)] {
            let body = format!(r#"{{"trade_id":{trade},{policy}}}"#);
            engine.command("positions.set_policy", &body);
            engine.comes_to(1, &[], HOLDS + at * SECOND);
            engine.send_all(&POSITIONS_READS);
        }
        let exit = format!(r#"{{"trade_id":{trade},"price":{{"limit_px":"6.1"}}}}"#);
        engine.command("positions.limit_exit", &exit);
        engine.comes_to(3, &[5, 1], HOLDS + 3 * SECOND);
        engine.send_all(&POSITIONS_READS);
    }),
    // The normal start after a LOAD that could not be loaded.
    ("player-not-loaded.json", Before::NotLoaded, |engine| {
        engine.sign_in();
        engine.send(r#"{"op":"player.sessions","request":{}}"#);
    }),
    // From nothing to a draft that is good and one that is not, and what is refused on the way.
    ("studio-drafts.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&STUDIO);
        engine.make(BOTH);
        engine.make(CALL);
        engine.make(PUT);
        engine.make(BOTH);
        engine.about("studio.definition", BOTH);
        engine.command("studio.create", r#"{"kind":"SCANNER","name":"My scanner"}"#);
        // Nobody has made this one.
        engine.of_it("studio.duplicate", "spy_move_put_5m");
        let copy = engine.of_it("studio.duplicate", CALL)["id"].clone();
        let copy = copy.as_str().unwrap();
        let rename = format!(r#"{{"id":"{copy}","name":"SPX calls, slower"}}"#);
        engine.command("studio.rename", &rename);
        engine.validate(copy, 1);
        // Two values that cannot be used, named at once.
        let mut body = engine.about("studio.definition", copy)["body"].clone();
        body["cooldown_seconds"] = Value::from(0);
        body["direction"] = Value::Null;
        let draft = format!(r#"{{"id":"{copy}","base_version":null,"body":{body}}}"#);
        engine.command("studio.save_draft", &draft);
        engine.validate(copy, 2);
        engine.validate(copy, 1);
        engine.of_it("studio.discard_draft", copy);
        engine.about("studio.archive_impact", copy);
        engine.of_it("studio.archive", copy);
        engine.about("studio.definition", copy);
        engine.send_all(&STUDIO[1..3]);
    }),
    // From a template to a scanner that runs, and one that no stored session can try out.
    (
        "studio-preview-and-apply.json",
        Before::SignedOut,
        |engine| {
            engine.sign_in();
            engine.send_all(&STUDIO[..2]);
            engine.make(CALL);
            let apply = |hash: &Value| {
                format!(r#"{{"id":"{CALL}","draft_hash":{hash},"base_version":null}}"#)
            };
            engine.command("studio.apply", &apply(&"0".repeat(64).into()));
            let hash = engine.of_it("studio.preview", CALL)["draft_hash"].clone();
            engine.command("studio.apply", &apply(&hash));
            engine.make("spy_move_put_5m");
            engine.of_it("studio.preview", "spy_move_put_5m");
            engine.send(STUDIO[1]);
        },
    ),
    // From an empty list to a scanner and a strategy that run: each is made blank, built in the
    // builder, saved, checked, previewed and applied, as the page sends it.
    ("studio-builder.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        engine.send_all(&[STUDIO[0], DEFINITIONS]);
        let scanner = engine.builds(r#"{"kind":"SCANNER","name":"My scanner"}"#, |body| {
            body["instrument"] = "SPX".into();
            body["direction"] = "CALL".into();
            body["condition"] = serde_json::json!({"group": "ALL", "members": [{
                "type": "ema_cross", "look_at": "SPX", "time_frame": "2m",
                "fast": 9, "slow": 21, "direction": "above",
            }]});
        });
        engine.builds(r#"{"kind":"STRATEGY","name":"My strategy"}"#, |body| {
            body["scanner_ids"] = serde_json::json!([scanner]);
            body["strike_from_signal"] = true.into();
        });
    }),
    // What runs is edited, paused, resumed, archived and brought back.
    (
        "studio-in-force-first-records-by-the-test.json",
        Before::InForce,
        |engine| {
            engine.sign_in();
            engine.send_all(&STUDIO);
            engine.about("studio.definition", CALL);
            engine.about("studio.archive_impact", CALL);
            engine.of_it("studio.archive", CALL);
            let mut body = engine.about("studio.definition", BOTH)["body"].clone();
            body["cooldown_minutes"] = Value::from(30);
            let save =
                |base: u32| format!(r#"{{"id":"{BOTH}","base_version":{base},"body":{body}}}"#);
            engine.command("studio.save_draft", &save(1));
            engine.command("studio.save_draft", &save(2));
            engine.validate(BOTH, 3);
            engine.of_it("studio.discard_draft", BOTH);
            let shown = format!(r#"{{"id":"{BOTH}","version":2}}"#);
            engine.command("studio.pause", &shown);
            engine.command("studio.pause", &shown);
            engine.command("studio.resume", &shown);
            engine.about("studio.archive_impact", BOTH);
            engine.of_it("studio.archive", BOTH);
            engine.of_it("studio.archive", CALL);
            engine.send(STUDIO[1]);
            let restore = |reauth: &str| format!(r#"{{"id":"{CALL}","reauth":{reauth}}}"#);
            engine.command("studio.restore", &restore("null"));
            for password in [WRONG, PASSWORD] {
                let reauth = format!(r#"{{"password":"{password}"}}"#);
                engine.command("studio.restore", &restore(&reauth));
            }
            engine.about("studio.definition", CALL);
            engine.send(r#"{"op":"resync","topic":"studio"}"#);
        },
    ),
    // A version that another build wrote does not run. The pages say which one, and why.
    (
        "studio-not-readable-first-records-by-the-test.json",
        Before::NotReadable,
        |engine| {
            engine.sign_in();
            engine.send_all(&STUDIO);
            engine.about("studio.definition", CALL);
            engine.about("studio.definition", BOTH);
            // The change has the code of the problem and no text.
            let rename = format!(r#"{{"id":"{CALL}","name":"SPX calls"}}"#);
            engine.command("studio.rename", &rename);
            engine.send(STUDIO[1]);
        },
    ),
    // A normal start: no session is played and no broker is connected, so there are no prices.
    ("no-prices.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&MARKET);
        engine.send_all(&PRICE_TOPICS);
    }),
    // Nothing of today is there but the prices.
    (
        "sample-day-before-the-open.json",
        Before::Playing,
        |engine| {
            engine.sign_in();
            engine.later(at_ns(9, 29, 7));
            engine.send_all(&MARKET);
            engine.send_all(&PRICE_TOPICS);
            engine.send(MARKET_TOPICS);
        },
    ),
    // Every figure that this build has. The last answer comes a minute later, and with it what the
    // topics said in between: each price, and a new bar.
    ("sample-day-afternoon.json", Before::Playing, |engine| {
        engine.sign_in();
        engine.later(at_ns(12, 59, 32));
        engine.send_all(&MARKET);
        engine.send_all(&WITHOUT_OPTIONS);
        engine.send_all(&PRICE_TOPICS);
        engine.send(MARKET_TOPICS);
        engine.later(at_ns(13, 0, 32));
        engine.send(r#"{"op":"market.quotes","request":{"symbols":["SPX"]}}"#);
    }),
    // The feed has been silent for more than a minute.
    ("sample-day-over.json", Before::Playing, |engine| {
        engine.sign_in();
        engine.later(at_ns(16, 2, 30));
        engine.send_all(&MARKET);
        engine.send_all(&PRICE_TOPICS);
        engine.send(MARKET_TOPICS);
    }),
    ("sign-in-first.json", Before::NoOwner, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        engine.create(SHORT, SHORT);
        engine.send(STATUS);
        let code = engine.create(PASSWORD, PASSWORD)["recovery_code"].clone();
        engine.send(STATUS);
        let body = format!(r#"{{"recovery_code":{code}}}"#);
        engine.command("owner.confirm_recovery_code", &body);
        engine.send(STATUS);
        engine.setup_list(true);
        engine.pages_open();
    }),
    // A fresh install with no broker (scenario 103, 28 F1a): the owner is made, and every page is
    // shown before anything is set up.
    ("fresh-install.json", Before::NoOwner, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        let code = engine.create(PASSWORD, PASSWORD)["recovery_code"].clone();
        engine.send(STATUS);
        let body = format!(r#"{{"recovery_code":{code}}}"#);
        engine.command("owner.confirm_recovery_code", &body);
        engine.send(STATUS);
        engine.setup_list(true);
        engine.pages_open();
        engine.send_all(&POSITIONS_TOPICS[2..]);
        engine.send_all(&DASHBOARD);
        engine.send_all(&MARKET);
        engine.send_all(&WITHOUT_OPTIONS);
        engine.send_all(&PRICE_TOPICS);
        engine.send(MARKET_TOPICS);
        engine.send_all(&STORY);
        engine.send(STORY_TOPICS[1]);
        engine.send_all(&FIGURES);
        engine.send_all(&FIGURES_OF_THE_DAY);
        engine.send_all(&PORTFOLIO);
        engine.send(r#"{"op":"player.sessions","request":{}}"#);
        engine.config_opened();
        engine.send_all(&STUDIO);
    }),
    // The next start of an owner who has not ticked "Do not show this again": the list comes after
    // the sign-in, and this time it is ticked.
    ("setup-list-ticked.json", Before::SetupDue, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        engine.login(PASSWORD);
        engine.send(STATUS);
        engine.setup_list(false);
        engine.pages_open();
    }),
    // The owner opens the session player from a line of the list: nothing is sent to leave the list.
    ("setup-list-line.json", Before::SetupDue, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        engine.login(PASSWORD);
        engine.send(STATUS);
        engine.setup_list_shown();
        engine.pages_open();
        engine.send(r#"{"op":"player.sessions","request":{}}"#);
    }),
    // Scenario 103: the app was closed after the password, before the code was confirmed. The sign-in
    // gives a new code, and the list comes after it.
    (
        "first-run-reopened.json",
        Before::CodeNotConfirmed,
        |engine| {
            engine.send(VERSION);
            engine.send(STATUS);
            let code = engine.login(PASSWORD)["recovery_code"].clone();
            engine.send(STATUS);
            let body = format!(r#"{{"recovery_code":{code}}}"#);
            engine.command("owner.confirm_recovery_code", &body);
            engine.send(STATUS);
            engine.setup_list(true);
            engine.pages_open();
        },
    ),
    ("sign-in-wrong-and-wait.json", Before::SignedOut, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        for _ in 0..5 {
            engine.login(WRONG);
            engine.send(STATUS);
        }
        engine.login(PASSWORD);
        engine.send(STATUS);
        engine.later(31_000_000_000);
        engine.login(PASSWORD);
        engine.send(STATUS);
        engine.pages_open();
    }),
    ("sign-in-and-out.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        engine.command("session.logout", "{}");
        engine.send(r#"{"op":"unsubscribe","topics":["config"]}"#);
        engine.send(PLAYER_ENDED);
        engine.sign_in();
        engine.config_opened();
        engine.review_and_save(r#"{"backups.keep":15}"#, NO_PASSWORD);
    }),
    ("sign-in-session-over.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        engine.later(AFTER_A_SESSION_NS);
        engine.command("config.save_draft", r#"{"values":{"backups.keep":15}}"#);
        engine.send(r#"{"op":"unsubscribe","topics":["config"]}"#);
        engine.send(PLAYER_ENDED);
        engine.send(VERSION);
        engine.send(STATUS);
    }),
    ("config-apply.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        for keep in [15, 16] {
            engine.review_and_save(&format!(r#"{{"backups.keep":{keep}}}"#), NO_PASSWORD);
        }
        engine.send(r#"{"op":"resync","topic":"config"}"#);
        engine.send(r#"{"op":"unsubscribe","topics":["config"]}"#);
    }),
    ("config-refused.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        engine.send(r#"{"op":"config.section","request":{"section":"No such section"}}"#);
        engine.command("config.apply", r#"{"draft_hash":"none"}"#);
    }),
    // Fewer backups than the least that is allowed: the check refuses it, and no apply follows.
    ("config-rejected.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        engine.check(r#"{"backups.keep":2}"#);
    }),
    // One change of each class: in force now, from the next trade, and after a restart.
    ("settings-waiting.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        let values = r#"{"owner.session_hours":10,"shield.rapid.hard_stop_pct":"0.25","market.option_bar_sessions":7}"#;
        engine.review_and_save(values, NO_PASSWORD);
    }),
    // A change that raises a risk limit asks for the password, and a wrong one is refused.
    ("settings-reauth.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        let hash = engine.check(r#"{"risk.max_daily_loss_owner":"1500"}"#);
        engine.apply(&hash, &format!(r#"{{"password":"{WRONG}"}}"#));
        engine.apply(&hash, &format!(r#"{{"password":"{PASSWORD}"}}"#));
        engine.read_sections();
    }),
    // History, restore and export: version 2 is made, read, and put back as version 3.
    ("settings-history.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        engine.review_and_save(r#"{"backups.keep":15}"#, NO_PASSWORD);
        engine.send(r#"{"op":"config.versions","request":{}}"#);
        engine.send(r#"{"op":"config.export","request":{}}"#);
        engine.command("config.validate", r#"{"rollback_to":1,"values":{}}"#);
        engine.command(
            "config.rollback",
            r#"{"version":1,"values":{},"base":2,"reauth":null}"#,
        );
        engine.read_sections();
        engine.send(r#"{"op":"config.versions","request":{}}"#);
    }),
    // A played day is loaded: its settings are shown, and the state of the engine says that it is.
    ("settings-played-day.json", Before::Loaded, |engine| {
        engine.sign_in();
        engine.config_opened();
    }),
    // A bundle of version 1 is imported when version 2 stands, and a bundle that was changed is not read.
    ("settings-import.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.config_opened();
        let exported = engine.send(r#"{"op":"config.export","request":{}}"#);
        engine.review_and_save(r#"{"backups.keep":15}"#, NO_PASSWORD);
        let bundle = exported["bundle"].clone();
        let damaged = Value::from(bundle.as_str().unwrap().replace("14", "15"));
        engine.command(
            "config.import",
            &format!(r#"{{"bundle":{damaged},"values":{{}}}}"#),
        );
        let saved = engine.command(
            "config.import",
            &format!(r#"{{"bundle":{bundle},"values":{{}}}}"#),
        );
        let hash = saved["draft_hash"].clone();
        engine.command("config.validate", &format!(r#"{{"draft_hash":{hash}}}"#));
        engine.apply(&hash, "null");
        engine.read_sections();
    }),
];

/// A fresh folder under the system's temporary folder, removed at the end of the recording.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Recorder {
    data: PathBuf,
    engine: Engine,
    clock: Arc<VirtualClock>,
    /// The newest of each topic, also when it has ended.
    subscriptions: BTreeMap<Topic, Subscription>,
    commands: u64,
    /// The events that no line has yet.
    told: Vec<String>,
    exchanges: Vec<String>,
    /// Every recovery code the engine gave, to check that none is in a file.
    codes: Vec<String>,
    /// Whether the engine of the recording has a day loaded.
    day_loaded: bool,
    /// Whether that day plays from the start of the recording on.
    day_plays: bool,
    /// Whether a list of what is open names `OPEN`.
    has_a_position: bool,
    /// The headings of the manifest, in the order the Config page asks for their sections.
    headings: Vec<String>,
}

/// What a trading core with a position has answered to a stop. Its test compares it
/// (`trading_core/tests/planned_stop.rs`).
const OPEN: &str = include_str!("open_at_stop.json");

/// The answer with `OPEN` in the list that the owner has to confirm.
fn with_a_position(answer: &str) -> String {
    let mut answer: Value = serde_json::from_str(answer).unwrap();
    if let Some(list) = answer.get_mut("evidence").and_then(Value::as_object_mut) {
        let open: Map<String, Value> = serde_json::from_str(OPEN).unwrap();
        assert!(list["token"].is_string());
        list.extend(open);
    }
    answer.to_string()
}

/// The text without the value of a secret key, or unchanged where it holds none.
fn stored(text: &str) -> String {
    fn hide(value: &mut Value) -> bool {
        let mut hidden = false;
        match value {
            Value::Object(fields) => {
                for (key, inner) in fields {
                    if SECRETS.contains(&key.as_str()) {
                        *inner = Value::from(NOT_STORED);
                        hidden = true;
                    } else {
                        hidden |= hide(inner);
                    }
                }
            }
            Value::Array(items) => {
                for item in items {
                    hidden |= hide(item);
                }
            }
            _ => {}
        }
        hidden
    }
    let Ok(mut value) = serde_json::from_str::<Value>(text) else {
        return text.to_owned();
    };
    if hide(&mut value) {
        value.to_string()
    } else {
        text.to_owned()
    }
}

impl Recorder {
    fn send_all(&mut self, lines: &[&str]) {
        for line in lines {
            self.send(line);
        }
    }

    /// What the page sends from its start until it is signed in and its pages open.
    fn sign_in(&mut self) {
        self.send(VERSION);
        self.send(STATUS);
        self.login(PASSWORD);
        self.send(STATUS);
        self.pages_open();
    }

    /// What the set-up list (25 §2) reads when it is shown.
    fn setup_list_shown(&mut self) {
        self.send_all(&[DEFINITIONS, STUDIO[2]]);
        self.send_all(&POSITIONS_TOPICS[..2]);
    }

    /// The set-up list: what it reads, the owner's choice, and the answer after it.
    fn setup_list(&mut self, show_again: bool) {
        self.setup_list_shown();
        self.command(
            "owner.finish_setup",
            &format!(r#"{{"show_again":{show_again}}}"#),
        );
        self.send(STATUS);
        // The top bar follows the mode from the first page on, and the route of the paper account is
        // the simulator now, since the list ended the first run.
        self.send_all(&POSITIONS_TOPICS[..2]);
    }

    /// The banner stands on every page, so the pages ask which day is played. A page subscribes,
    /// leaves and subscribes again when React checks it. While a day is loaded, the drawer of the
    /// events follows them in the same way.
    fn pages_open(&mut self) {
        self.send_all(&[PLAYER, PLAYER_ENDED, PLAYER]);
        if self.day_loaded {
            self.day_has_begun();
            self.send_all(&[EVENTS, EVENTS_ENDED, EVENTS]);
        }
        // An event is told after its commit, so a playing day would put it behind one line or
        // behind the next. No test that plays reads the events: the recording stops following them.
        if self.day_plays {
            self.send(EVENTS_ENDED);
        }
    }

    /// Waits for the four records of the first moment: the feeds of SPX and VIX each warm up and go
    /// live. An event is told after its commit, and nothing else says when that is.
    fn day_has_begun(&self) {
        self.has_stored(EventType::FeedQualityChanged, 4);
    }

    /// The connection to the venue is ready after its first answers. The day goes on so far, or the
    /// recording would tell of it at any moment of its first step or minute.
    fn venue_has_answered(&mut self) {
        self.day_has_begun();
        self.command("player.control", r#"{"action":"PLAY"}"#);
        self.later(ANSWERED);
        self.has_stored(EventType::VenueStateChanged, 5);
        self.command("player.control", r#"{"action":"PAUSE"}"#);
    }

    /// Waits until the journal of the day has this many events of a type. It reads the file, because
    /// a subscriber who is there when an event comes changes the `seq` of every later message.
    fn has_stored(&self, kind: EventType, count: usize) {
        let journal = Reader::open(&self.run()).unwrap();
        for _ in 0..1_000 {
            // A call to the market plays the day up to now.
            self.engine.dispatch(FEEDS).unwrap();
            let records = journal.records_after(0).unwrap();
            let of_it = records
                .iter()
                .filter(|(_, it)| it.event.event_type() == kind);
            if of_it.count() >= count {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("not {count} times {kind:?}");
    }

    /// The folder of the day that is played, which is named after the data directory.
    fn run(&self) -> DataDir {
        let hash = PayloadHash::of(self.data.as_os_str().as_encoded_bytes());
        let hash = hash.as_bytes().iter().map(|byte| format!("{byte:02x}"));
        let name = format!("intellect-run-{}-", hash.collect::<String>());
        let entries = fs::read_dir(std::env::temp_dir()).unwrap();
        let mut paths = entries.map(|entry| entry.unwrap().path());
        let is_it = |path: &PathBuf| {
            let found = path.file_name().unwrap().to_string_lossy();
            found.starts_with(&name)
        };
        DataDir::open(Some(&paths.find(is_it).unwrap())).unwrap()
    }

    /// Signs in and plays the day until its one trade is closed.
    fn trades_once(&mut self) {
        self.sign_in();
        self.plays_the_trade();
    }

    /// Plays the day until its one trade is closed.
    fn plays_the_trade(&mut self) {
        self.command("player.control", r#"{"action":"PLAY"}"#);
        self.told(at_ns(10, 22, 0), 1);
        self.told(at_ns(10, 24, 0), 1);
        // The venue answers after a quarter of a second, and the core looks at each tenth.
        self.told(at_ns(11, 44, 0), 5);
        self.told(at_ns(11, 44, 0) + 300_000_000, 1);
        // The entry is filled and its target goes out.
        self.told(at_ns(11, 45, 57), 12);
        self.told(at_ns(11, 45, 57) + 300_000_000, 2);
        self.told(at_ns(11, 46, 0), 1);
        self.told(at_ns(11, 50, 0), 1);
        // The target is filled, and the trade is closed.
        self.told(at_ns(11, 55, 42), 8);
        self.told(at_ns(11, 55, 42) + 300_000_000, 4);
        self.later(at_ns(11, 56, 0));
        self.command("player.control", r#"{"action":"PAUSE"}"#);
    }

    /// What the page asks at once, then the newest Decision of each reason and every trade.
    fn tells_the_story(&mut self) {
        self.send_all(&STORY);
        self.send_all(&FIGURES);
        self.send_all(&FIGURES_OF_THE_DAY);
        self.send(DEFINITIONS);
        self.send_all(&PORTFOLIO);
        let decisions = self.unrecorded(DECISIONS)["decisions"].take();
        let mut reasons = BTreeSet::new();
        for decision in decisions.as_array().unwrap() {
            if reasons.insert(decision["ended_by"]["reason_code"].to_string()) {
                self.asks("decisions.get", "decision_id", &decision["decision_id"]);
            }
        }
        let trades = self.unrecorded(TRADES)["trades"].take();
        for trade in trades.as_array().unwrap() {
            for op in ["trades.get", "trades.timeline", "trades.study"] {
                self.asks(op, "trade_id", &trade["trade_id"]);
            }
            let receipt = &trade["receipt"]["receipt_id"];
            self.asks("receipts.get", "receipt_id", receipt);
        }
    }

    /// Signs in on the Positions page. Gives the id of the trade that is held.
    fn opens_positions(&mut self) -> Value {
        self.sign_in();
        self.send_all(&POSITIONS_TOPICS);
        self.send_all(&POSITIONS_READS);
        let held = self.unrecorded(r#"{"op":"positions.list","request":{}}"#);
        held["positions"][0]["trade_id"].clone()
    }

    fn reads_positions(&mut self, order: &Value) {
        self.send_all(&POSITIONS_READS);
        self.asks("orders.trace", "order_id", order);
    }

    /// An order from the ticket: the check, and the order with its token. Gives the id of the order.
    fn buys(&mut self, qty: &str, limit: &str) -> Value {
        let ticket = format!(
            concat!(
                r#""account":"sim:paper:RUN1","contract":"SPXW:SPX:20270310:6015:C","side":"BUY","#,
                r#""qty":"{}","type":"LMT","limit_px":"{}","target":{{"enabled":true,"pct":"0.25"}}"#,
            ),
            qty, limit
        );
        let check = self.command("orders.preflight", &format!("{{{ticket}}}"));
        assert_eq!(check["can_submit"], true, "{check}");
        self.send_all(&POSITIONS_READS);
        let token = &check["token"];
        let order = format!(r#"{{{ticket},"preflight_token":{token}}}"#);
        let placed = self.command("orders.place", &order);
        placed["order_id"].clone()
    }

    /// Waits until the last line holds the records that a command leaves at once, some of which can be
    /// there with its answer. Then it plays the day to each answer of the venue, `ANSWERED` apart,
    /// which brings so many records, and on to this moment. It adds them with both lists as they are
    /// then. An event has the time of the day when it is told, so the day stops at each answer. The
    /// lists come whole: how many changes there are between two moments depends on which commits
    /// fall together, another number in every run.
    fn comes_to(&mut self, at_once: usize, answers: &[usize], ns: i64) {
        self.awaited(&Topic::Events, at_once);
        let from = self.clock.mono_ns().0;
        for (answer, count) in (1..).zip(answers) {
            self.told(from + answer * ANSWERED, *count);
        }
        self.told(ns, 0);
        for message in mem::take(&mut self.told) {
            self.adds(&message);
        }
        for topic in [Topic::Positions, Topic::Orders] {
            let list = self.settled(&topic);
            self.adds(&list);
        }
    }

    /// The state of a topic once the last commit is in it: two looks see the same.
    fn settled(&self, topic: &Topic) -> String {
        let look = || {
            let open = self.engine.subscribe(topic.clone()).unwrap();
            self.engine.unsubscribe(open.id).unwrap();
            open.messages.try_iter().next()
        };
        let mut before = look();
        for _ in 0..1_000 {
            thread::sleep(Duration::from_millis(20));
            let now = look();
            if let Some(state) = now.clone().filter(|_| now == before) {
                return state;
            }
            before = now;
        }
        panic!("{topic} never stands still");
    }

    fn asks(&mut self, op: &str, field: &str, id: &Value) {
        self.send(&format!(r#"{{"op":"{op}","request":{{"{field}":{id}}}}}"#));
    }

    fn unrecorded(&mut self, line: &str) -> Value {
        serde_json::from_str(&self.answer(line)).unwrap()
    }

    fn create(&mut self, password: &str, again: &str) -> Value {
        let body = format!(r#"{{"password":"{password}","password_again":"{again}"}}"#);
        self.command("owner.create", &body)
    }

    fn login(&mut self, password: &str) -> Value {
        self.command("session.login", &format!(r#"{{"password":"{password}"}}"#))
    }

    fn later(&self, ns: i64) {
        self.clock.set(TsNs(NOW.0 + ns), MonoNs(ns));
    }

    /// What the Config page sends when it is shown: the topic, the manifest, each of its sections and
    /// the state of the engine.
    fn config_opened(&mut self) {
        self.send(CONFIG);
        let schema = self.send(SCHEMA);
        let mut headings: Vec<String> = Vec::new();
        for field in schema["fields"].as_array().unwrap() {
            let heading = field["section"].as_str().unwrap().to_owned();
            if !headings.contains(&heading) {
                headings.push(heading);
            }
        }
        self.headings = headings;
        self.read_sections();
        self.send(STATUS);
    }
    /// The page reads every section anew when the topic tells of a change.
    fn read_sections(&mut self) {
        for heading in self.headings.clone() {
            let section = format!(r#"{{"section":"{heading}"}}"#);
            self.send(&format!(r#"{{"op":"config.section","request":{section}}}"#));
        }
    }
    /// The draft of these values and its check. Gives the name of the draft.
    fn check(&mut self, values: &str) -> Value {
        let saved = self.command("config.save_draft", &format!(r#"{{"values":{values}}}"#));
        let hash = saved["draft_hash"].clone();
        self.command("config.validate", &format!(r#"{{"draft_hash":{hash}}}"#));
        hash
    }
    fn apply(&mut self, hash: &Value, reauth: &str) {
        let body = format!(r#"{{"draft_hash":{hash},"reauth":{reauth}}}"#);
        self.command("config.apply", &body);
    }
    /// Review & save: the draft, its check and the apply, and then the sections again.
    fn review_and_save(&mut self, values: &str, reauth: &str) {
        let hash = self.check(values);
        self.apply(&hash, reauth);
        self.read_sections();
    }

    /// A draft from this template.
    fn make(&mut self, template: &str) {
        self.command("studio.create", &format!(r#"{{"template":"{template}"}}"#));
    }

    /// A command that names one definition and nothing else.
    fn of_it(&mut self, op: &str, id: &str) -> Value {
        self.command(op, &format!(r#"{{"id":"{id}"}}"#))
    }

    /// What the Studio reads after a command while one definition is open: the list, and the
    /// definition with its history.
    fn reads(&mut self, id: &str) -> Value {
        self.send(DEFINITIONS);
        self.about("studio.definition", id)
    }
    /// A blank definition made in the dialog, opened in the builder, changed by `edit` and taken
    /// through save, check, preview and apply. Gives its id.
    fn builds(&mut self, blank: &str, edit: impl FnOnce(&mut Value)) -> String {
        self.send(STUDIO[2]);
        let made = self.command("studio.create", blank);
        let id = made["id"].as_str().unwrap().to_owned();
        let mut body = self.reads(&id)["body"].clone();
        self.send(STUDIO[3]);
        edit(&mut body);
        let draft = format!(r#"{{"id":"{id}","base_version":null,"body":{body}}}"#);
        self.command("studio.save_draft", &draft);
        let draft = self.reads(&id)["draft_version"].as_u64().unwrap();
        self.validate(&id, u32::try_from(draft).unwrap());
        self.reads(&id);
        let hash = self.of_it("studio.preview", &id)["draft_hash"].clone();
        assert!(hash.is_string(), "{id} was not previewed");
        self.reads(&id);
        let apply = format!(r#"{{"id":"{id}","draft_hash":{hash},"base_version":null}}"#);
        self.command("studio.apply", &apply);
        self.reads(&id);
        id
    }
    /// A query about one definition.
    fn about(&mut self, op: &str, id: &str) -> Value {
        self.send(&format!(r#"{{"op":"{op}","request":{{"id":"{id}"}}}}"#))
    }

    fn validate(&mut self, id: &str, draft: u32) {
        let body = format!(r#"{{"id":"{id}","draft_version":{draft}}}"#);
        self.command("studio.validate", &body);
    }

    fn command(&mut self, op: &str, body: &str) -> Value {
        self.commands += 1;
        let n = self.commands;
        let id = format!("019b76da-a87b-7f5a-875c-{n:012x}");
        let envelope =
            format!(r#"{{"command_id":"{id}","idempotency_key":"{n:064x}","body":{body}}}"#);
        self.send(&format!(r#"{{"op":"{op}","request":{envelope}}}"#))
    }

    /// Gives the token of the list that the owner has to confirm.
    fn is_asked(&mut self, body: &str) -> Value {
        let asked = self.command("player.control", body);
        assert_eq!(asked["reason_code"], "STOP_NEEDS_CONFIRMATION", "{asked}");
        asked["evidence"]["token"].clone()
    }

    /// A LOAD or a LEAVE that the owner confirms. `body` has no token yet.
    fn confirmed(&mut self, body: &str) {
        let token = self.is_asked(body);
        let done = self.command("player.control", &with_token(body, &token));
        assert!(done["command_id"].is_string(), "{done}");
    }

    /// Takes the line as the headless engine reads it. The texts go into the file as they are.
    fn send(&mut self, line: &str) -> Value {
        let mut answer = self.answer(line);
        if self.has_a_position {
            answer = with_a_position(&answer);
        }
        // Each thread sends the messages of a call before the call returns, and a call to the
        // market thread plays the day up to now first. So none comes later.
        let messages = self.subscriptions.values();
        let messages = messages.flat_map(|open| open.messages.try_iter());
        let messages: Vec<_> = self.told.drain(..).chain(messages).collect();
        let events = messages.join(",\n  ");
        let (line, written) = (stored(line), stored(&answer));
        self.exchanges.push(format!(
            "{{\"line\":{line},\n \"answer\":{written},\n \"events\":[{events}]}}"
        ));
        let answer: Value = serde_json::from_str(&answer).unwrap();
        if let Some(code) = answer["recovery_code"].as_str() {
            self.codes.push(code.to_owned());
        }
        answer
    }

    fn answer(&mut self, line: &str) -> String {
        match read_request(serde_json::from_str(line).unwrap()) {
            Ok(TopicCall::Subscribe(TopicList { topics })) => {
                for topic in topics {
                    let new = self.engine.subscribe(topic.clone()).unwrap();
                    self.subscriptions.insert(topic, new);
                }
            }
            Ok(TopicCall::Unsubscribe(TopicList { topics })) => {
                for topic in topics {
                    self.engine.unsubscribe(self.subscriber(&topic)).unwrap();
                }
            }
            Ok(TopicCall::Resync(OneTopic { topic })) => {
                self.engine.resync(Some(self.subscriber(&topic))).unwrap();
            }
            Ok(TopicCall::Heartbeat(_)) => {}
            Err(_) => return self.engine.dispatch(line).unwrap(),
        }
        "null".to_owned()
    }

    /// Plays the day up to a moment that writes this many records, and waits until each is told. An
    /// event is told after its commit and has the time of the day then, so the day must not have gone
    /// on. The next line holds them.
    fn told(&mut self, ns: i64, count: usize) {
        self.later(ns);
        let open = &self.subscriptions[&Topic::Events].messages;
        let all = self.told.len() + count;
        // The records come as fast as this computer plays and commits them. Only a wait in which
        // none comes fails.
        let mut quiet = Duration::ZERO;
        while quiet < LIMIT {
            self.engine.dispatch(FEEDS).unwrap();
            match open.recv_timeout(LOOK) {
                Ok(message) => {
                    self.told.push(message);
                    quiet = Duration::ZERO;
                }
                Err(_) => quiet += LOOK,
            }
            if self.told.len() == all {
                return;
            }
        }
        panic!("{} of {all} at {ns}", self.told.len());
    }

    /// Waits until the last line holds this many messages of a topic: one that is told after a
    /// commit can come behind the answer.
    fn awaited(&mut self, topic: &Topic, count: usize) {
        let named = format!(r#""topic":"{topic}""#);
        while self.exchanges.last().unwrap().matches(&named).count() < count {
            let open = &self.subscriptions[topic].messages;
            let message = open.recv_timeout(Duration::from_secs(10)).unwrap();
            self.adds(&message);
        }
    }

    /// Adds a message to the last line.
    fn adds(&mut self, message: &str) {
        let last = self.exchanges.pop().unwrap();
        let held = last.strip_suffix("]}").unwrap();
        let comma = if held.ends_with('[') { "" } else { ",\n  " };
        self.exchanges.push(format!("{held}{comma}{message}]}}"));
    }

    fn subscriber(&self, topic: &Topic) -> SubscriberId {
        self.subscriptions[topic].id
    }
}

/// The text of every file, by its name, and every recovery code that was given out while they
/// were recorded. Each file has an engine of its own, so they are recorded side by side, but no
/// more at once than the machine has cores: a starved engine misses the planned stop's `NO_ANSWER`
/// and its session is not loaded.
fn recorded() -> (BTreeMap<String, String>, Vec<String>) {
    let width = thread::available_parallelism().map_or(1, |it| it.get());
    let lanes = (0..width).map(|lane| {
        let files = RECORDINGS.into_iter().skip(lane).step_by(width);
        thread::spawn(move || files.map(record).collect::<Vec<_>>())
    });
    let lanes: Vec<_> = lanes.collect();
    let recorded = lanes.into_iter().flat_map(|it| it.join().unwrap());
    let recorded: Vec<_> = recorded.collect();
    let codes = recorded.iter().flat_map(|(_, codes)| codes.clone());
    let codes = codes.collect();
    (recorded.into_iter().map(|(file, _)| file).collect(), codes)
}

/// The file with its text, and the recovery codes.
fn record((file, before, send): (&str, Before, Script)) -> ((String, String), Vec<String>) {
    let name = format!("intellect-recordings-{}-{file}", std::process::id());
    let path = std::env::temp_dir().join(name);
    fs::create_dir(&path).unwrap();
    let dir = Temp(path);
    let data = DataDir::open(Some(&dir.0)).unwrap();
    let clock = Arc::new(VirtualClock::new(NOW, MonoNs(0)));
    let store = Arc::new(MemoryStore::default());
    let start = |restart| {
        let lock = InstanceLock::take(&data).unwrap();
        let (clock, ids) = (clock.clone(), Box::new(SeededIds::new(1)));
        let (starting, store) = (Starting::default(), store.clone());
        Engine::start_locked(lock, &starting, &data, clock, ids, store, restart).unwrap()
    };
    let mut recorder = Recorder {
        data: data.path().to_owned(),
        engine: start(Restart::Normal),
        clock: clock.clone(),
        subscriptions: BTreeMap::new(),
        commands: 0,
        told: Vec::new(),
        exchanges: Vec::new(),
        codes: Vec::new(),
        day_loaded: false,
        day_plays: false,
        has_a_position: false,
        headings: Vec::new(),
    };
    if before != Before::NoOwner {
        // Numbers that the recording never reaches, so that it counts from 1.
        recorder.commands = SETUP;
        let created = recorder.create(PASSWORD, PASSWORD);
        let code = created["recovery_code"].clone();
        assert!(code.is_string(), "{created}");
        let confirms = before != Before::CodeNotConfirmed;
        if confirms {
            let body = format!(r#"{{"recovery_code":{code}}}"#);
            recorder.command("owner.confirm_recovery_code", &body);
        }
        let capital = match before {
            Before::Playing | Before::Loaded => Some("25000"),
            Before::LoadedForATrade => Some("50000"),
            Before::Holding | Before::Ordered(..) => Some("200000"),
            _ => None,
        };
        // A loaded day leaves the list not due by itself, and the records of its recording keep their
        // order. Every other owner has left the list, unless the recording starts at it.
        if capital.is_none() && confirms && before != Before::SetupDue {
            recorder.command("owner.finish_setup", r#"{"show_again":false}"#);
        }
        if let Some(capital) = capital {
            recorder.confirmed(&load_of(capital));
            let restart = recorder.engine.shutdown_for_restart();
            assert!(matches!(restart, Restart::Load(_)), "{restart:?}");
            recorder.engine = start(restart);
            recorder.day_loaded = true;
            recorder.day_plays = before == Before::Playing;
            recorder.login(PASSWORD);
            if before == Before::Playing {
                recorder.command("player.control", r#"{"action":"PLAY"}"#);
            } else {
                recorder.venue_has_answered();
            }
            if matches!(before, Before::Holding | Before::Ordered(..)) {
                recorder.command("player.control", r#"{"action":"PLAY"}"#);
                recorder.later(HOLDS);
                recorder.has_stored(EventType::ExecutionConfirmed, 1);
                recorder.settled(&Topic::Positions);
            }
            if let Before::Ordered(qty, limit, records) = before {
                recorder.send(EVENTS);
                recorder.buys(qty, limit);
                recorder.comes_to(5, records, HOLDS + 2 * SECOND);
                recorder.send(EVENTS_ENDED);
            }
        }
        if before == Before::NotLoaded {
            recorder.engine.shutdown().unwrap();
            let blocking =
                serde_json::json!(["ibkr:paper:DU***567: what is open there is not known"]);
            let evidence = [("blocking".to_owned(), blocking)].into_iter().collect();
            let why = Refusal::new(ReasonCode::ReplayNotFlat, evidence);
            recorder.engine = start(Restart::NotLoaded(serde_json::json!(why).to_string()));
        }
        if [Before::InForce, Before::NotReadable].contains(&before) {
            for template in [CALL, PUT, BOTH] {
                recorder.make(template);
            }
            recorder.engine.shutdown().unwrap();
            let mut ids = SeededIds::new(2);
            let of_a_later_build = |body: &str| body.replacen('{', r#"{"later":true,"#, 1);
            let is_later = before == Before::NotReadable;
            put_in_force(&data, &mut ids, &[CALL], |body| {
                if is_later {
                    of_a_later_build(body)
                } else {
                    body.to_owned()
                }
            });
            put_in_force(&data, &mut ids, &[PUT, BOTH], str::to_owned);
            recorder.engine = start(Restart::Normal);
            recorder.login(PASSWORD);
        }
        if confirms {
            recorder.command("session.logout", "{}");
        } else {
            recorder.engine.shutdown().unwrap();
            recorder.engine = start(Restart::Normal);
        }
        // What came before the recording is not in the file.
        recorder.exchanges.clear();
        recorder.commands = 0;
    }
    send(&mut recorder);
    recorder.engine.shutdown().unwrap();
    let codes = mem::take(&mut recorder.codes);
    let exchanges = recorder.exchanges.join(",\n");
    let text = format!("{{\"exchanges\":[\n{exchanges}\n]}}\n");
    ((file.to_owned(), text), codes)
}

/// Once for every test here: the days that are played take most of the time.
static RECORDED: LazyLock<(BTreeMap<String, String>, Vec<String>)> = LazyLock::new(recorded);

#[test]
fn no_password_and_no_recovery_code_is_in_a_recording() {
    let (files, codes) = &*RECORDED;
    assert!(!codes.is_empty());
    for (name, text) in files {
        for secret in [PASSWORD, WRONG, SHORT]
            .into_iter()
            .chain(codes.iter().map(String::as_str))
        {
            // As a value: the engine's own words may hold a word such as "short".
            let value = format!("\"{secret}\"");
            assert!(!text.contains(&value), "{name} holds a secret");
        }
    }
    let first = &files["sign-in-first.json"];
    assert!(first.contains(r#""password":"not stored""#));
    assert!(first.contains(r#""password_again":"not stored""#));
    assert!(first.contains(r#""recovery_code":"not stored""#));
}

#[test]
fn t_ui_057_the_browser_tests_replay_what_this_engine_answers() {
    let (recorded, _) = &*RECORDED;
    // Without the folder every file is missing.
    let files = fs::read_dir(FOLDER).into_iter().flatten();
    let committed: BTreeMap<_, _> = files
        .map(|file| {
            let file = file.unwrap();
            let name = file.file_name().into_string().unwrap();
            (name, fs::read(file.path()).unwrap())
        })
        .collect();
    let names: BTreeSet<_> = recorded.keys().chain(committed.keys()).collect();
    let is_stale = |name: &&String| {
        recorded.get(*name).map(String::as_bytes) != committed.get(*name).map(Vec::as_slice)
    };
    let stale: Vec<_> = names.into_iter().filter(is_stale).collect();
    assert!(
        stale.is_empty(),
        "in `ui/tests/fixtures`, not what this engine answers: {stale:?}. `{WRITE}` writes every \
         file of this test anew; read what changed, and remove a file that is not one of them."
    );
}

#[test]
#[ignore = "writes the files"]
fn write_the_recordings() {
    fs::create_dir_all(FOLDER).unwrap();
    for (file, text) in &RECORDED.0 {
        fs::write(Path::new(FOLDER).join(file), text).unwrap();
    }
}
