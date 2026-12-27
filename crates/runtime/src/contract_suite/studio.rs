//! The Studio: `studio.*` and its topic.

use super::{
    Failure, PASSWORD, Page, Transport, accepted, command, different, id, is_event, is_refusal,
    is_registered, is_text, list, part, same, subscribe, unknown,
};
use serde_json::{Value, json};

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";
const SPY_PUT: &str = "spy_move_put_5m";
const SPY_NAME: &str = "SPY puts after a fast move down (5 minutes)";
const SPY_SENTENCE: &str = "puts on SPY · 1 condition";
const ANY: &str = "scanner or strategy";

/// The body of the template of `SPY_PUT`, made under the catalogue of today.
fn spy_put(cooldown_seconds: u32) -> Value {
    json!({
        "kind": "SCANNER", "name": SPY_NAME, "catalogue_version": 2, "instrument": "SPY",
        "direction": "PUT", "cooldown_seconds": cooldown_seconds,
        "price_min": null, "price_max": null, "delta_min": null, "delta_max": null,
        "condition": {"group": "ALL", "members": [{
            "type": "price_move", "look_at": "SPY", "time_frame": "5m", "direction": "down",
            "points": "5", "bars": 1,
        }]},
    })
}

/// The row of `SPY_PUT` in the state DRAFT, with its draft at this version.
fn spy_row(version: u32) -> Value {
    json!({
        "id": SPY_PUT, "kind": "SCANNER", "name": SPY_NAME, "state": "DRAFT", "version": version,
        "draft_version": version, "live_approved": null, "open_trades": null,
        "sentence": SPY_SENTENCE, "problem": null,
    })
}

/// The value with these fields in place of its own.
fn with(mut value: Value, fields: Value) -> Value {
    if let (Some(value), Value::Object(fields)) = (value.as_object_mut(), fields) {
        value.extend(fields);
    }
    value
}

/// A moment of today in New York.
fn is_new_york_time(found: &Value) -> Result<&str, Failure> {
    let text = is_text(found)?;
    let has_zone = ["-05:00", "-04:00"].iter().any(|zone| text.ends_with(zone));
    if text.starts_with("20") && text.len() == 25 && has_zone {
        return Ok(text);
    }
    Err(different("a time with its distance to UTC", found))
}

impl<T: Transport> Page<T> {
    fn studio(&mut self, n: u32, operation: &str, body: Value) -> Result<Value, Failure> {
        self.request(&format!("studio.{operation}"), command(n, body))
    }

    fn is_done(&mut self, n: u32, operation: &str, body: Value) -> Result<(), Failure> {
        same(&self.studio(n, operation, body)?, accepted(n))
    }

    /// Gives the id of the new draft.
    fn makes(&mut self, n: u32, body: Value) -> Result<String, Failure> {
        let found = self.studio(n, "create", body)?;
        let new = is_text(part(&found, "/id"))?;
        same(&found, json!({"command_id": id(n), "id": new}))?;
        Ok(new.to_owned())
    }

    fn makes_the_spy_put(&mut self, n: u32) -> Result<(), Failure> {
        let new = self.makes(n, json!({"template": SPY_PUT}))?;
        same(&new.into(), SPY_PUT.into())
    }

    fn rows(&mut self, request: Value) -> Result<Value, Failure> {
        let mut found = self.request("studio.definitions", request)?;
        let rows = part(&found, "/definitions").clone();
        same(&found.take(), json!({"definitions": rows}))?;
        Ok(rows)
    }

    fn definition(&mut self, id: &str) -> Result<Value, Failure> {
        self.request("studio.definition", json!({"id": id}))
    }

    /// The commands and the queries of one definition name an id that is there.
    fn needs_a_definition(&mut self, n: u32, operation: &str, more: Value) -> Result<(), Failure> {
        let body = with(json!({"id": "none"}), more);
        same(&self.studio(n, operation, body)?, unknown(ANY, "none"))
    }
}

/// The refusal of a value of the request, with these words.
fn is_not_accepted(found: &Value, field: &str) -> Result<(), Failure> {
    same(part(found, "/reason_code"), "INVALID_SHAPE".into())?;
    same(part(found, "/evidence/field"), field.into())?;
    is_registered(found)
}

pub fn t_api_098_studio_catalogue<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-098")?;
    let found = page.request("studio.catalogue", json!({}))?;
    let rules = list(part(&found, "/rules"))?;
    let families = ["1m", "2m", "5m", "10m", "15m", "30m", "1h", "1d"];
    let on = |look_at: &str| json!({"look_at": look_at, "time_frames": families});
    let number = |name: &str, label: &str, min: u32, max: u32, default: u32| {
        let int = json!({"min": min, "max": max, "default": default});
        json!({"name": name, "label": label, "value_type": {"int": int}})
    };
    let side = |key: &str, text: &str| json!({"key": key, "text": text});
    let sides = [side("above", "above"), side("below", "below")];
    let sides = json!({"options": sides, "default": "above"});
    let first = json!({
        "type": "ema_cross",
        "label": "EMA crosses EMA",
        "family": "EMA, SMA, Hull, VWAP",
        "sentence": "EMA {fast} crosses {direction} EMA {slow}",
        "params": [
            number("fast", "Fast EMA", 2, 100, 8),
            number("slow", "Slow EMA", 3, 300, 21),
            {"name": "direction", "label": "Direction", "value_type": {"choice": sides}},
        ],
        "inputs": [on("SPX"), on("SPY"), on("QQQ"), on("VIX"),
            {"look_at": "OPTION_STRIKE", "time_frames": ["2m", "5m", "15m"]}],
        "relations": [
            {"relation": "crosses_above", "at_equality": "OLD_SIDE"},
            {"relation": "crosses_below", "at_equality": "OLD_SIDE"},
        ],
        "warmup_bars": 301,
        "semantics": is_text(part(&found, "/rules/0/semantics"))?,
        "since": 1,
    });
    // Every other one has the fields of the first.
    let fields = |rule: &Value| {
        let fields = rule.as_object().into_iter().flatten();
        fields.map(|(name, _)| name.clone()).collect::<Value>()
    };
    for rule in rules {
        same(&fields(rule), fields(&first))?;
    }
    same(part(&found, "/rules/0"), first)?;
    let above = |look_at: &str, relation: &str| {
        json!({"type": "price_vs_ema", "look_at": look_at, "time_frame": "5m", "length": 21,
            "relation": relation})
    };
    let call = json!({"group": "ALL", "members": [above("SPY", "above"), above("VIX", "below")]});
    let put = json!({"group": "ALL", "members": [above("SPY", "below"), above("VIX", "above")]});
    same(part(&found, "/presets/only_if/call/standard"), call)?;
    same(part(&found, "/presets/only_if/put/standard"), put)?;
    let both = |of: &str| {
        let [standard, strict] = ["standard", "strict"]
            .map(|level| part(&found, &format!("/presets/{of}/{level}")).clone());
        for gate in [&standard, &strict] {
            same(part(gate, "/group"), "ALL".into())?;
            list(part(gate, "/members"))?;
        }
        Ok(json!({"standard": standard, "strict": strict}))
    };
    let presets = json!({
        "only_if": {"call": both("only_if/call")?, "put": both("only_if/put")?},
        "confirm": both("confirm")?,
    });
    same(
        &found,
        json!({"version": 2, "rules": rules, "presets": presets}),
    )
}

pub fn t_api_179_studio_templates<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-179")?;
    let scanner = |template: &str, name: &str, reads: &str, definition: Value| {
        json!({
            "template": template, "kind": "SCANNER", "name": name, "reads": [reads],
            "listens_to": [], "definition": definition,
        })
    };
    let offered = |made: [Value; 2]| {
        let [call, both] = made;
        json!({"templates": [
            scanner(CALL, "SPX calls when the option's price turns up (2 minutes)", "SPX", call),
            scanner(PUT, "SPX puts when the option's price turns up (2 minutes)", "SPX", json!(PUT)),
            scanner(
                "spy_move_call_5m", "SPY calls after a fast move up (5 minutes)", "SPY",
                Value::Null,
            ),
            scanner(SPY_PUT, SPY_NAME, "SPY", Value::Null),
            {
                "template": BOTH, "kind": "STRATEGY",
                "name": "SPX calls and puts from the two option price scanners",
                "reads": ["SPX"], "listens_to": [CALL, PUT], "definition": both,
            },
        ]})
    };
    page.makes(1, json!({"template": PUT}))?;
    let found = page.request("studio.templates", json!({}))?;
    same(&found, offered([Value::Null, Value::Null]))?;
    page.makes(2, json!({"template": CALL}))?;
    page.makes(3, json!({"template": BOTH}))?;
    let found = page.request("studio.templates", json!({}))?;
    same(&found, offered([json!(CALL), json!(BOTH)]))
}

pub fn t_api_099_studio_definitions<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-099")?;
    same(&page.rows(json!({}))?, json!([]))?;
    page.makes_the_spy_put(1)?;
    let mine = page.makes(2, json!({"kind": "STRATEGY", "name": "Mine"}))?;
    let mine = json!({
        "id": mine, "kind": "STRATEGY", "name": "Mine", "state": "DRAFT", "version": 1,
        "draft_version": 1, "live_approved": false, "open_trades": 0,
        "sentence": "Empty draft: nothing to run yet", "problem": null,
    });
    let of = |kind: Value, state: Value| json!({"kind": kind, "state": state});
    same(&page.rows(json!({}))?, json!([spy_row(1), mine]))?;
    same(
        &page.rows(of(json!("STRATEGY"), Value::Null))?,
        json!([mine]),
    )?;
    same(
        &page.rows(of(json!("SCANNER"), json!("DRAFT")))?,
        json!([spy_row(1)]),
    )?;
    same(&page.rows(of(Value::Null, json!("ACTIVE")))?, json!([]))
}

pub fn t_api_100_studio_definition<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-100")?;
    page.makes_the_spy_put(1)?;
    let found = page.definition(SPY_PUT)?;
    let created = is_new_york_time(part(&found, "/history/0/at"))?;
    let more = json!({
        "body": spy_put(60), "versions": [], "history": [{"at": created, "event": "CREATED"}],
    });
    same(&found, with(spy_row(1), more))?;
    same(&page.definition("none")?, unknown(ANY, "none"))
}

pub fn t_api_101_studio_create<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-101")?;
    page.makes_the_spy_put(1)?;
    // The same command again: its first answer, and no second one.
    page.makes_the_spy_put(1)?;
    same(&page.rows(json!({}))?, json!([spy_row(1)]))?;
    // A second one from the same template has an id of its own.
    let second = page.makes(2, json!({"template": SPY_PUT}))?;
    if second == SPY_PUT {
        return Err(different("another id", &second.into()));
    }
    let found = page.studio(3, "create", json!({"template": "none"}))?;
    same(&found, unknown("template", "none"))?;
    // Its scanners come first, and the words name them.
    let found = page.studio(4, "create", json!({"template": BOTH}))?;
    let (call, put) = (
        "\"SPX calls when the option's price turns up (2 minutes)\"",
        "\"SPX puts when the option's price turns up (2 minutes)\"",
    );
    let kind = format!("strategy template before its scanners {call} and {put} are made");
    same(&found, unknown(&kind, &format!("{CALL}, {PUT}")))?;
    let found = page.studio(5, "create", json!({"kind": "SCANNER", "name": ""}))?;
    is_not_accepted(&found, "name")
}

pub fn t_api_102_studio_duplicate<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-102")?;
    page.makes_the_spy_put(1)?;
    let found = page.studio(2, "duplicate", json!({"id": SPY_PUT}))?;
    let copy = is_text(part(&found, "/id"))?;
    same(&found, json!({"command_id": id(2), "id": copy}))?;
    let name = format!("{SPY_NAME} (copy)");
    let row = with(spy_row(1), json!({"id": copy, "name": name}));
    // In the order of the ids, and that of the copy is `sc_` with random letters.
    same(&page.rows(json!({}))?, json!([row, spy_row(1)]))?;
    let body = with(spy_put(60), json!({"name": name}));
    same(part(&page.definition(copy)?, "/body"), body)?;
    page.needs_a_definition(3, "duplicate", json!({}))
}

pub fn t_api_103_studio_save_draft<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-103")?;
    page.makes_the_spy_put(1)?;
    let save =
        |base: Value, body: Value| json!({"id": SPY_PUT, "base_version": base, "body": body});
    // The name in a body is not the way to rename it.
    let body = with(spy_put(90), json!({"name": "Other"}));
    page.is_done(2, "save_draft", save(Value::Null, body))?;
    let found = page.definition(SPY_PUT)?;
    same(part(&found, "/body"), spy_put(90))?;
    same(&page.rows(json!({}))?, json!([spy_row(2)]))?;
    // Nothing is in force yet, so no page can have seen a version that is.
    let found = page.studio(3, "save_draft", save(json!(1), spy_put(70)))?;
    same(&found, unknown("version", "1"))?;
    same(&page.rows(json!({}))?, json!([spy_row(2)]))?;
    let more = json!({"base_version": null, "body": spy_put(60)});
    page.needs_a_definition(4, "save_draft", more)
}

pub fn t_api_104_studio_rename<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-104")?;
    page.makes_the_spy_put(1)?;
    page.is_done(2, "rename", json!({"id": SPY_PUT, "name": "Mine"}))?;
    let row = with(spy_row(1), json!({"name": "Mine"}));
    same(&page.rows(json!({}))?, json!([row]))?;
    let found = page.studio(3, "rename", json!({"id": SPY_PUT, "name": " "}))?;
    is_not_accepted(&found, "name")?;
    page.needs_a_definition(4, "rename", json!({"name": "Mine"}))
}

pub fn t_api_119_studio_discard_draft<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-119")?;
    page.makes_the_spy_put(1)?;
    let found = page.studio(2, "discard_draft", json!({"id": SPY_PUT}))?;
    let message = "This draft was not discarded, because it has never been applied, so there is \
                   nothing that would take its place. If you do not need it, archive it";
    is_refusal(&found, "NEVER_APPLIED", message, json!({"id": SPY_PUT}))?;
    page.needs_a_definition(3, "discard_draft", json!({}))
}

pub fn t_api_105_studio_validate<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-105")?;
    page.makes_the_spy_put(1)?;
    page.done(subscribe(&["studio"]))?;
    let (seq, _) = page.snapshot_of("studio")?;
    let check = |version: u32| json!({"id": SPY_PUT, "draft_version": version});
    page.is_done(2, "validate", check(1))?;
    let (seq, found) = page.delta_of("studio", seq)?;
    let hash = part(&found, "/draft_hash");
    let is_hash = is_text(hash)?.len() == 64;
    if !is_hash {
        return Err(different("64 characters", hash));
    }
    // No data provider is linked, so nobody can say how much of its room this would take.
    let validated = json!({
        "id": SPY_PUT, "kind": "SCANNER", "name": SPY_NAME, "version": 1, "state": "VALIDATED",
        "draft_version": 1, "warmup_bars": {SPY_PUT: 2}, "slot_use": null, "draft_hash": hash,
    });
    same(&found, validated)?;

    // All problems of a draft at once.
    let body = with(spy_put(0), json!({"direction": null}));
    let save = json!({"id": SPY_PUT, "base_version": null, "body": body});
    page.is_done(3, "save_draft", save)?;
    let (seq, _) = page.delta_of("studio", seq)?;
    page.is_done(4, "validate", check(2))?;
    let (_, found) = page.delta_of("studio", seq)?;
    same(part(&found, "/state"), "REJECTED".into())?;
    same(
        part(&found, "/reason_code"),
        "CONFIG_VALIDATION_FAILED".into(),
    )?;
    is_registered(&found)?;
    let problems = list(part(&found, "/evidence/problems"))?.iter();
    let fields: Vec<_> = problems.map(|it| part(it, "/field").clone()).collect();
    same(&fields.into(), json!(["direction", "cooldown_seconds"]))?;
    // The page is behind: another draft was saved since.
    same(
        &page.studio(5, "validate", check(1))?,
        unknown("draft", "1"),
    )?;
    page.needs_a_definition(6, "validate", json!({"draft_version": 1}))
}

pub fn t_api_106_studio_preview<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-106")?;
    page.makes(1, json!({"template": CALL}))?;
    let before = page.definition(CALL)?;
    let found = page.studio(2, "preview", json!({"id": CALL}))?;
    // The one session of this build was made and not recorded, and the page has to say so.
    let known = json!({
        "command_id": id(2), "engine": "REPLAY", "kind": "SCANNER",
        "label": "SIMULATED · replayed over SYNTHETIC sessions",
        "sessions": 1, "synthetic_sessions": 1,
    });
    let hash = part(&found, "/draft_hash");
    if is_text(hash)?.len() != 64 {
        return Err(different("64 characters", hash));
    }
    let keys = list(part(&found, "/counts"))?.iter();
    let keys: Vec<_> = keys.map(|it| part(it, "/key").clone()).collect();
    same(
        &keys.into(),
        json!(["moments", "passed", "cooled", "fired"]),
    )?;
    for moment in ["/from", "/to", "/samples/0/at"] {
        is_new_york_time(part(&found, moment))?;
    }
    same(part(&found, "/samples/0/outcome"), "SIGNAL".into())?;
    same(part(&found, "/samples/0/scanner"), CALL.into())?;
    same(part(&found, "/samples/0/gates/0/name"), "signal".into())?;
    list(part(&found, "/samples/0/gates/0/recorded"))?;
    list(part(&found, "/conditions"))?;
    let rest = [
        "draft_hash",
        "from",
        "to",
        "counts",
        "samples",
        "samples_total",
        "skipped",
        "conditions",
        "notes",
    ];
    let rest = rest.map(|name| (name.to_owned(), part(&found, &format!("/{name}")).clone()));
    same(
        &found,
        with(known, Value::Object(rest.into_iter().collect())),
    )?;
    // The same command again: its first answer.
    same(&page.studio(2, "preview", json!({"id": CALL}))?, found)?;
    // It changed nothing.
    same(&page.definition(CALL)?, before)?;

    // The only session has no SPY.
    page.makes_the_spy_put(3)?;
    let found = page.studio(4, "preview", json!({"id": SPY_PUT}))?;
    same(part(&found, "/reason_code"), "NO_SESSION_TO_REPLAY".into())?;
    same(part(&found, "/evidence"), json!({"missing": ["SPY"]}))?;
    is_registered(&found)?;
    page.needs_a_definition(5, "preview", json!({}))
}

pub fn t_api_107_studio_apply<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-107")?;
    page.makes(1, json!({"template": CALL}))?;
    page.done(subscribe(&["studio"]))?;
    let (seq, _) = page.snapshot_of("studio")?;
    let not_seen = json!({"id": CALL, "draft_hash": "0".repeat(64), "base_version": null});
    let found = page.studio(2, "apply", not_seen.clone())?;
    same(part(&found, "/reason_code"), "PREVIEW_REQUIRED".into())?;
    same(part(&found, "/evidence"), json!({"id": CALL}))?;
    is_registered(&found)?;
    let (seq, _) = page.delta_of("studio", seq)?;

    let hash = page.previews(3, CALL)?;
    // It shows another draft than the one that was previewed.
    let found = page.studio(4, "apply", not_seen)?;
    same(part(&found, "/reason_code"), "PREVIEW_REQUIRED".into())?;
    let (seq, _) = page.delta_of("studio", seq)?;

    let apply = json!({"id": CALL, "draft_hash": hash, "base_version": null});
    page.is_done(5, "apply", apply.clone())?;
    let (_, found) = page.delta_of("studio", seq)?;
    let applied = json!({
        "id": CALL, "kind": "SCANNER", "name": part(&found, "/name"), "version": 2,
        "state": "APPLIED", "config_version": 1, "live_approved": null,
    });
    same(&found, applied)?;
    let rows = page.rows(json!({}))?;
    same(part(&rows, "/0/state"), "ACTIVE".into())?;
    same(part(&rows, "/0/version"), 2.into())?;
    same(part(&rows, "/0/draft_version"), Value::Null)?;
    // The same command again is accepted. A new one names a version that is not in force.
    page.is_done(5, "apply", apply.clone())?;
    same(&page.studio(6, "apply", apply)?, unknown("version", "none"))?;
    let more = json!({"draft_hash": hash, "base_version": null});
    page.needs_a_definition(7, "apply", more)
}

impl<T: Transport> Page<T> {
    /// Gives the hash that the page shows with the result.
    fn previews(&mut self, n: u32, id: &str) -> Result<String, Failure> {
        let found = self.studio(n, "preview", json!({"id": id}))?;
        Ok(is_text(part(&found, "/draft_hash"))?.to_owned())
    }

    fn state_of(&mut self, id: &str) -> Result<Value, Failure> {
        Ok(part(&self.definition(id)?, "/state").clone())
    }
}

/// The pause that is accepted stands in T-API-109: what runs needs a preview, and in a build for
/// tests one takes a minute.
pub fn t_api_108_studio_pause<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-108")?;
    page.needs_one_in_force(1, "pause", "active scanner or strategy")
}

pub fn t_api_109_studio_resume<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-109")?;
    page.needs_one_in_force(1, "resume", "paused scanner or strategy")?;
    page.makes(10, json!({"template": CALL}))?;
    let hash = page.previews(11, CALL)?;
    let apply = json!({"id": CALL, "draft_hash": hash, "base_version": null});
    page.is_done(12, "apply", apply)?;
    let shown = json!({"id": CALL, "version": 2});
    let found = page.studio(20, "resume", shown.clone())?;
    same(&found, unknown("paused scanner or strategy", CALL))?;
    page.is_done(21, "pause", shown.clone())?;
    same(&page.state_of(CALL)?, "PAUSED".into())?;
    let found = page.studio(22, "pause", shown.clone())?;
    same(&found, unknown("active scanner or strategy", CALL))?;
    page.is_done(23, "resume", shown)?;
    same(&page.state_of(CALL)?, "ACTIVE".into())
}

impl<T: Transport> Page<T> {
    /// The command asks for one in another state than DRAFT, and says so.
    fn needs_one_in_force(&mut self, n: u32, operation: &str, kind: &str) -> Result<(), Failure> {
        self.makes_the_spy_put(n)?;
        let shown = json!({"id": SPY_PUT, "version": 1});
        let found = self.studio(n + 1, operation, shown)?;
        same(&found, unknown(kind, SPY_PUT))?;
        same(&self.rows(json!({}))?, json!([spy_row(1)]))?;
        self.needs_a_definition(n + 2, operation, json!({"version": 1}))
    }
}

pub fn t_api_110_studio_archive_impact<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-110")?;
    page.makes_the_spy_put(1)?;
    let impact = json!({
        "id": SPY_PUT, "kind": "SCANNER", "state": "DRAFT", "version": 1,
        "referenced_by": [], "alert_routes": [],
        "open": {"open_trades": 0, "working_orders": 0},
        "history_kept": {"decisions": 0, "trades": 0, "versions": 1},
    });
    let ask = |id: &str| json!({"id": id});
    same(
        &page.request("studio.archive_impact", ask(SPY_PUT))?,
        impact,
    )?;
    let found = page.request("studio.archive_impact", ask("none"))?;
    same(&found, unknown(ANY, "none"))
}

pub fn t_api_111_studio_archive<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-111")?;
    page.makes_the_spy_put(1)?;
    let of_it = json!({"id": SPY_PUT});
    page.is_done(2, "archive", of_it.clone())?;
    let row = with(
        spy_row(1),
        json!({"state": "ARCHIVED", "draft_version": null}),
    );
    same(&page.rows(json!({}))?, json!([row]))?;
    // The same command again is accepted; a new one finds it archived.
    page.is_done(2, "archive", of_it.clone())?;
    let found = page.studio(3, "archive", of_it)?;
    same(part(&found, "/reason_code"), "DEFINITION_ARCHIVED".into())?;
    let archived = json!({"archived": [{"id": SPY_PUT, "name": SPY_NAME}]});
    same(part(&found, "/evidence"), archived)?;
    is_registered(&found)?;
    // It stays readable.
    same(part(&page.definition(SPY_PUT)?, "/body"), spy_put(60))?;
    page.needs_a_definition(4, "archive", json!({}))
}

pub fn t_api_112_studio_restore<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-112")?;
    page.makes_the_spy_put(1)?;
    let restore = |password: Option<&str>| {
        let reauth = password.map(|password| json!({"password": password}));
        json!({"id": SPY_PUT, "reauth": reauth})
    };
    // One that is not archived is refused before the password is looked at.
    let found = page.studio(2, "restore", restore(Some("a wrong password")))?;
    same(&found, unknown("archived scanner or strategy", SPY_PUT))?;
    page.is_done(3, "archive", json!({"id": SPY_PUT}))?;
    let found = page.studio(4, "restore", restore(None))?;
    let message = "This step asks for your password again, and for the code of your authenticator \
                   app if you use one. Enter them to go on";
    let evidence = json!({"operation": "studio.restore"});
    is_refusal(&found, "REAUTH_REQUIRED", message, evidence)?;
    let found = page.studio(5, "restore", restore(Some("a wrong password")))?;
    same(part(&found, "/reason_code"), "SIGN_IN_REFUSED".into())?;
    same(part(&found, "/evidence/wrong_in_a_row"), 1.into())?;
    page.is_done(6, "restore", restore(Some(PASSWORD)))?;
    same(&page.rows(json!({}))?, json!([spy_row(2)]))
}

pub fn t_api_160_topic_studio<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-160")?;
    page.done(subscribe(&["studio"]))?;
    let first = page.next_event()?;
    let seq = part(&first, "/seq");
    let seq = seq.as_u64().ok_or_else(|| different("a number", seq))?;
    is_event(
        &first,
        "studio",
        "snapshot",
        seq,
        json!({"definitions": []}),
    )?;
    let told = |state: &str, version: u32, draft: Value| {
        json!({
            "id": SPY_PUT, "kind": "SCANNER", "name": SPY_NAME, "version": version,
            "state": state, "draft_version": draft, "live_approved": null, "open_trades": null,
            "reason_code": null,
        })
    };
    page.makes_the_spy_put(1)?;
    is_event(
        &page.next_event()?,
        "studio",
        "delta",
        seq + 1,
        told("DRAFT", 1, json!(1)),
    )?;
    // A command that comes again has no message: the next number is that of the next change.
    page.makes_the_spy_put(1)?;
    let save = json!({"id": SPY_PUT, "base_version": null, "body": spy_put(90)});
    page.is_done(2, "save_draft", save)?;
    is_event(
        &page.next_event()?,
        "studio",
        "delta",
        seq + 2,
        told("DRAFT", 2, json!(2)),
    )?;
    page.is_done(3, "rename", json!({"id": SPY_PUT, "name": "Mine"}))?;
    let mine = json!({"name": "Mine"});
    let renamed = with(told("RENAMED", 2, json!(2)), mine.clone());
    is_event(&page.next_event()?, "studio", "delta", seq + 3, renamed)?;

    // What asked for another state and was refused is told too, with the reason.
    let refused = page.studio(4, "pause", json!({"id": SPY_PUT, "version": 2}))?;
    let rejected = json!({
        "id": SPY_PUT, "kind": "SCANNER", "name": "Mine", "version": 2, "state": "REJECTED",
        "reason_code": part(&refused, "/reason_code"), "evidence": part(&refused, "/evidence"),
    });
    is_event(&page.next_event()?, "studio", "delta", seq + 4, rejected)?;

    page.is_done(5, "archive", json!({"id": SPY_PUT}))?;
    let archived = with(told("ARCHIVED", 2, Value::Null), mine.clone());
    is_event(&page.next_event()?, "studio", "delta", seq + 5, archived)?;
    page.done(json!({"op": "resync", "topic": "studio"}))?;
    let row = with(
        spy_row(2),
        with(mine, json!({"state": "ARCHIVED", "draft_version": null})),
    );
    let all = json!({"definitions": [row]});
    is_event(&page.next_event()?, "studio", "snapshot", seq + 5, all)?;
    page.done(json!({"op": "unsubscribe", "topics": ["studio"]}))?;
    page.is_not_subscribed("studio")
}
