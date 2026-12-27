//! What the Studio says about a definition (19 §4). The messages are in [`crate::types::studio`].

use crate::envelope::Refusal;
use crate::types::studio::{
    ConditionGroup, ConditionNode, ConditionOutcome, ConditionResult, DefinitionBody,
    DefinitionCause, DefinitionKind, DefinitionProblem, DefinitionStanding, ScannerBody,
    StrategyBody, StrategyDirection, StudioOutcome,
};
use crate::types::text::{OptionSide, Text, Word};
use intellect_core::enums::DefinitionState;
use intellect_core::event;
use intellect_core::num::Pct;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::rule::LookAt;
use intellect_core::signal_types::{Node, NodeResult, SkipReason, Verdict};

/// What a definition does, in one line. Each condition has a sentence of its own in the editor.
pub fn sentence(body: &DefinitionBody) -> String {
    let parts = match body {
        DefinitionBody::Scanner(scanner) => of_scanner(scanner),
        DefinitionBody::Strategy(strategy) => of_strategy(strategy),
    };
    parts.unwrap_or_else(|| "Empty draft: nothing to run yet".to_owned())
}

/// `None`: nothing is chosen yet.
fn of_scanner(body: &ScannerBody) -> Option<String> {
    let (count, strikes) = body.condition.as_ref().map_or((0, false), conditions);
    if body.direction.is_none() && body.instrument.is_none() && count == 0 {
        return None;
    }
    let side = match body.direction {
        Some(OptionSide::Call) => "calls",
        Some(OptionSide::Put) => "puts",
        None => "direction not chosen",
    };
    let instrument = body.instrument.as_deref().unwrap_or("no instrument yet");
    let conditions = match count {
        0 => "no conditions yet".to_owned(),
        1 => "1 condition".to_owned(),
        count => format!("{count} conditions"),
    };
    let strikes = strikes.then(|| "looks at option strikes".to_owned());
    let parts = [
        Some(format!("{side} on {instrument}")),
        Some(conditions),
        strikes,
    ];
    Some(joined(parts))
}

/// How many there are, and whether one of them looks at the option strike.
fn conditions(group: &ConditionGroup) -> (usize, bool) {
    let members = group.members.iter().map(|member| match member {
        ConditionNode::Group(inner) => conditions(inner),
        ConditionNode::Condition(own) => (1, own.look_at == String::from(LookAt::OptionStrike)),
    });
    members.fold((0, false), |(count, strikes), (more, too)| {
        (count + more, strikes || too)
    })
}

/// `None`: no scanner is chosen yet. Every other value of a blank one is the shipped one.
fn of_strategy(body: &StrategyBody) -> Option<String> {
    let scanners = match body.scanner_ids.len() {
        0 => return None,
        1 => "listens to 1 scanner".to_owned(),
        count => format!("listens to {count} scanners"),
    };
    let direction = body.direction.map(|direction| match direction {
        StrategyDirection::Call => "calls",
        StrategyDirection::Put => "puts",
        StrategyDirection::Both => "calls and puts",
    });
    let shield = body
        .shield
        .as_ref()
        .map(|shield| format!("{} shield", shield.0));
    let target = body.target_pct.as_ref().and_then(|share| {
        let percent = share.0.micros().checked_mul(100)?;
        // A decimal always prints two places.
        let percent = Pct::from_micros(percent).to_string();
        let percent = percent.trim_end_matches('0').trim_end_matches('.');
        Some(format!("target {percent}%"))
    });
    let direction = direction.map(str::to_owned);
    Some(joined([Some(scanners), direction, shield, target]))
}

fn joined<const N: usize>(parts: [Option<String>; N]) -> String {
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Why this build does not run or show something, or which condition of what runs never gives a
/// result. When single values are wrong it names them all. The texts of these codes speak of a
/// change, and here nobody changed anything.
pub fn problem(reason: &Reason) -> DefinitionProblem {
    let text = |name| match reason.evidence.get(name) {
        Some(EvidenceValue::Text(text)) => text.as_str(),
        _ => "—",
    };
    let message = match (reason.code, reason.evidence.get("problems")) {
        (_, Some(EvidenceValue::Items(problems))) => {
            let problems = problems.iter().filter_map(|one| match one.get("problem") {
                Some(EvidenceValue::Text(problem)) => Some(problem.as_str()),
                _ => None,
            });
            problems.collect::<Vec<_>>().join(". ")
        }
        (ReasonCode::RuleUnsupported, _) => format!(
            "This version of the app does not have the condition \"{}\", so that condition never \
             gives a result. Take it out, or choose another one",
            text("rule_type")
        ),
        (ReasonCode::RuleParameterInvalid, _) => format!(
            "This version of the app cannot use the value {} for \"{}\", so that condition never \
             gives a result. Allowed is {}",
            text("got"),
            // The path ends with the name of the parameter.
            text("path").rsplit('.').next().unwrap_or("—"),
            text("allowed")
        ),
        _ => Refusal::from(reason.clone()).to_string(),
    };
    DefinitionProblem {
        reason_code: Text(reason.code),
        message,
    }
}

/// The state of a definition as the topic `studio` tells it.
pub fn stands(state: DefinitionState, standing: DefinitionStanding) -> StudioOutcome {
    match state {
        DefinitionState::Draft => StudioOutcome::Draft(standing),
        DefinitionState::Active => StudioOutcome::Active(standing),
        DefinitionState::Paused => StudioOutcome::Paused(standing),
        DefinitionState::Archived => StudioOutcome::Archived(standing),
    }
}

/// The results of the conditions of one tree, without those of its groups.
pub fn condition_results(tree: &[NodeResult]) -> Vec<ConditionResult> {
    let shown = tree.iter().filter_map(|one| match &one.node {
        Node::Group(_) => None,
        Node::Condition {
            look_at,
            time_frame,
            rule_type,
            ..
        } => {
            let (result, reason) = match one.verdict {
                None => (ConditionOutcome::NotEvaluated, None),
                Some(Verdict::Pass) => (ConditionOutcome::Pass, None),
                Some(Verdict::Fail) => (ConditionOutcome::Fail, None),
                Some(Verdict::Skip(why)) => {
                    let reason = format!("{why}: {}", skip_text(why));
                    (ConditionOutcome::Skip, Some(reason))
                }
            };
            Some(ConditionResult {
                path: one.path.clone(),
                on: *look_at,
                frame: Word(*time_frame),
                rule_type: rule_type.clone(),
                result,
                reason,
            })
        }
    });
    shown.collect()
}

fn skip_text(why: SkipReason) -> &'static str {
    match why {
        SkipReason::InsufficientBars => "not enough completed bars yet",
        SkipReason::Stale => "the newest bar was too old to use",
        SkipReason::NoBars => "no completed bar yet",
        SkipReason::NoValue => "the indicator had no value on that bar",
        SkipReason::NoVolume => "the feed supplies no volume",
        SkipReason::FrameNotBuilt => "no bars of this time frame are built",
        SkipReason::NotBuilt => "this build does not have it yet",
        SkipReason::RuleUnsupported => "this build cannot judge this condition",
    }
}

impl From<&event::DefinitionId> for DefinitionKind {
    fn from(id: &event::DefinitionId) -> Self {
        match id {
            event::DefinitionId::Scanner(_) => Self::Scanner,
            event::DefinitionId::Strategy(_) => Self::Strategy,
        }
    }
}

impl From<event::DefinitionCause> for DefinitionCause {
    fn from(cause: event::DefinitionCause) -> Self {
        match cause {
            event::DefinitionCause::OwnerEdit => Self::OwnerEdit,
            event::DefinitionCause::Rollback => Self::Rollback,
            event::DefinitionCause::Restore => Self::Restore,
            event::DefinitionCause::Import => Self::Import,
            event::DefinitionCause::Template => Self::Template,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, from_value, json, to_value};

    fn said(body: Value) -> String {
        sentence(&from_value(body).unwrap())
    }

    fn scanner(more: &Value) -> String {
        let mut body = json!({
            "kind": "SCANNER", "name": "a", "catalogue_version": 1, "instrument": null,
            "direction": null, "cooldown_seconds": 90, "price_min": null, "price_max": null,
            "delta_min": null, "delta_max": null, "condition": null,
        });
        for (name, value) in more.as_object().unwrap() {
            body[name] = value.clone();
        }
        said(body)
    }

    fn strategy(more: &Value) -> String {
        let mut body = json!({
            "kind": "STRATEGY", "name": "a", "catalogue_version": 1, "scanner_ids": [],
            "direction": "BOTH", "shield": "DAY", "target_pct": "0.25", "trade_windows": [],
            "vog": {},
        });
        for (name, value) in more.as_object().unwrap() {
            body[name] = value.clone();
        }
        said(body)
    }

    #[test]
    fn t_api_099_the_sentence_of_a_scanner_says_what_it_looks_for() {
        assert_eq!(scanner(&json!({})), "Empty draft: nothing to run yet");
        let empty = json!({"group": "ALL", "members": []});
        assert_eq!(
            scanner(&json!({"condition": empty})),
            "Empty draft: nothing to run yet"
        );
        let on = |look_at: &str| json!({"type": "x", "look_at": look_at, "time_frame": "2m"});
        let one = json!({"group": "ALL", "members": [on("SPX")]});
        for (more, expected) in [
            (
                json!({"instrument": "SPX"}),
                "direction not chosen on SPX · no conditions yet",
            ),
            (
                json!({"direction": "PUT"}),
                "puts on no instrument yet · no conditions yet",
            ),
            (
                json!({"condition": one}),
                "direction not chosen on no instrument yet · 1 condition",
            ),
        ] {
            assert_eq!(scanner(&more), expected);
        }
        let inner = json!({"group": "ANY", "members": [on("SPX"), on("OPTION_STRIKE")]});
        for members in [json!([on("VIX"), inner]), json!([inner, on("VIX")])] {
            let group = json!({"group": "ALL", "members": members});
            let more = json!({"instrument": "SPX", "direction": "CALL", "condition": group});
            let expected = "calls on SPX · 3 conditions · looks at option strikes";
            assert_eq!(scanner(&more), expected);
        }
    }

    #[test]
    fn t_api_099_the_sentence_of_a_strategy_says_whom_it_hears_and_what_it_trades() {
        assert_eq!(strategy(&json!({})), "Empty draft: nothing to run yet");
        for (more, expected) in [
            (
                json!({"scanner_ids": ["a", "b"]}),
                "listens to 2 scanners · calls and puts · DAY shield · target 25%",
            ),
            (
                json!({"scanner_ids": ["a"], "direction": "CALL", "shield": "RAPID",
                       "target_pct": "0.125"}),
                "listens to 1 scanner · calls · RAPID shield · target 12.5%",
            ),
            (
                json!({"scanner_ids": ["a"], "direction": "PUT", "shield": null, "target_pct": null}),
                "listens to 1 scanner · puts",
            ),
            (
                json!({"scanner_ids": ["a"], "direction": null, "target_pct": "1"}),
                "listens to 1 scanner · DAY shield · target 100%",
            ),
            (
                json!({"scanner_ids": ["a"], "direction": null, "target_pct": "9000000000000"}),
                "listens to 1 scanner · DAY shield",
            ),
        ] {
            assert_eq!(strategy(&more), expected);
        }
    }

    #[test]
    fn a_problem_names_every_value_or_has_the_text_of_its_code() {
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let one = |problem: &str| {
            let one = [("field", text("body.x")), ("problem", text(problem))];
            one.map(|(name, value)| (name.to_owned(), value)).into()
        };
        let problems = EvidenceValue::Items(vec![one("The first"), one("The second")]);
        let evidence = [("target", text("sc_a")), ("problems", problems)];
        let reason = Reason::new(ReasonCode::ConfigValidationFailed, evidence);
        let expected =
            json!({"reason_code": "CONFIG_VALIDATION_FAILED", "message": "The first. The second"});
        assert_eq!(to_value(problem(&reason)).unwrap(), expected);

        let path = || ("path", text("condition.members[0].slow"));
        let unknown = [path(), ("rule_type", text("no_such"))];
        let value = [path(), ("allowed", text("2–500")), ("got", text("900"))];
        for (reason, message) in [
            (
                Reason::new(ReasonCode::RuleUnsupported, unknown),
                "This version of the app does not have the condition \"no_such\", so that \
                 condition never gives a result. Take it out, or choose another one",
            ),
            (
                Reason::new(ReasonCode::RuleParameterInvalid, value),
                "This version of the app cannot use the value 900 for \"slow\", so that condition \
                 never gives a result. Allowed is 2–500",
            ),
        ] {
            let expected = json!({"reason_code": reason.code.to_string(), "message": message});
            assert_eq!(to_value(problem(&reason)).unwrap(), expected);
        }

        let reason = Reason::new(ReasonCode::NoDraft, [("id", text("sc_a"))]);
        let expected = Refusal::from(reason.clone()).to_string();
        let shown = problem(&reason);
        assert_eq!(
            (shown.reason_code.0, shown.message),
            (reason.code, expected)
        );
    }

    #[test]
    fn t_api_106_a_condition_is_shown_with_its_place_and_what_it_gave_and_a_group_is_not() {
        let condition = |path: &[u16], verdict| {
            json!({"path": path, "verdict": verdict, "node": {"Condition": {
                "look_at": "OPTION_STRIKE", "time_frame": "5m", "rule_type": "adx", "values": {},
            }}})
        };
        let group = json!({"path": [], "verdict": "PASS", "node": {"Group": "ALL"}});
        let tree = json!([
            group,
            condition(&[0], json!("PASS")),
            condition(&[1, 0], json!("FAIL")),
            condition(&[1, 1], json!({"SKIP": "STALE"})),
            condition(&[2], Value::Null),
        ]);
        let tree: Vec<NodeResult> = from_value(tree).unwrap();
        let shown = to_value(condition_results(&tree)).unwrap();
        let one = |path: &[u16], result: &str, reason: Value| {
            json!({"path": path, "on": "OPTION_STRIKE", "frame": "5m", "type": "adx",
                   "result": result, "reason": reason})
        };
        let stale = json!("STALE: the newest bar was too old to use");
        let expected = json!([
            one(&[0], "PASS", Value::Null),
            one(&[1, 0], "FAIL", Value::Null),
            one(&[1, 1], "SKIP", stale),
            one(&[2], "NOT_EVALUATED", Value::Null),
        ]);
        assert_eq!(shown, expected);
    }

    #[test]
    fn a_state_a_kind_and_a_cause_keep_their_names() {
        use DefinitionState::{Active, Archived, Draft, Paused};
        for state in [Draft, Active, Paused, Archived] {
            let standing = DefinitionStanding {
                draft_version: None,
                live_approved: None,
                open_trades: None,
                reason_code: None,
            };
            let written = to_value(stands(state, standing)).unwrap();
            assert_eq!(written["state"], state.to_string());
        }
        for (kind, name) in [
            (
                event::DefinitionId::Scanner("sc_a".parse().unwrap()),
                "SCANNER",
            ),
            (
                event::DefinitionId::Strategy("st_a".parse().unwrap()),
                "STRATEGY",
            ),
        ] {
            assert_eq!(to_value(DefinitionKind::from(&kind)).unwrap(), name);
        }
        use event::DefinitionCause::{Import, OwnerEdit, Restore, Rollback, Template};
        for cause in [OwnerEdit, Rollback, Restore, Import, Template] {
            let written = to_value(DefinitionCause::from(cause)).unwrap();
            assert_eq!(written, cause.to_string());
        }
    }
}
