//! A closed or minimized window comes forward once each time a CRITICAL alert starts to wait for the
//! owner, and not for each repeat (17 §1a). A window that is open stays where it is. The topic
//! `alerts` holds the alerts that wait, and an alert that stops waiting leaves it.
use super::raise;
use api::ops::transport::Topic;
use runtime::engine::Engine;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use tauri::{AppHandle, Manager, Runtime};

/// Follows the topic as long as the engine runs.
pub(super) fn watch<R: Runtime>(app: AppHandle<R>, engine: Arc<Engine>) {
    thread::spawn(move || {
        let Ok(alerts) = engine.subscribe(Topic::Alerts) else {
            return;
        };
        let mut waiting = BTreeSet::new();
        for message in alerts.messages {
            if starts_to_wait(&mut waiting, &message) && is_away(&app) {
                let _ = raise(&app);
            }
        }
    });
}

/// Whether no window is in front of the owner.
fn is_away<R: Runtime>(app: &AppHandle<R>) -> bool {
    let windows = app.webview_windows();
    windows.values().all(|window| {
        matches!(window.is_visible(), Ok(false)) || matches!(window.is_minimized(), Ok(true))
    })
}

/// Reads one message of the topic and says whether a CRITICAL alert has just begun to wait. The
/// snapshot only tells what waited already.
fn starts_to_wait(waiting: &mut BTreeSet<String>, message: &str) -> bool {
    let Ok(message) = serde_json::from_str::<Value>(message) else {
        return false;
    };
    let data = message.get("data");
    match message.get("kind").and_then(Value::as_str) {
        Some("snapshot") => {
            let alerts = data.and_then(|data| data.get("alerts"));
            let alerts = alerts.and_then(Value::as_array);
            *waiting = alerts.into_iter().flatten().filter_map(critical).collect();
            false
        }
        Some("delta") => {
            let Some(data) = data else { return false };
            match critical(data) {
                Some(id) => waiting.insert(id),
                None => {
                    let id = data.get("alert_id").and_then(Value::as_str);
                    if let Some(id) = id {
                        waiting.remove(id);
                    }
                    false
                }
            }
        }
        _ => false,
    }
}

/// The id of an alert that is CRITICAL and waits for the owner.
fn critical(alert: &Value) -> Option<String> {
    let is_critical = alert.get("severity").and_then(Value::as_str) == Some("CRITICAL");
    let waits = alert.get("waits_for_owner").and_then(Value::as_bool) == Some(true);
    let id = alert.get("alert_id").and_then(Value::as_str);
    id.filter(|_| is_critical && waits).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn alert(id: &str, severity: &str, waits: bool) -> Value {
        json!({"alert_id": id, "severity": severity, "waits_for_owner": waits, "times": 1})
    }

    fn message(kind: &str, data: Value) -> String {
        json!({"v": 1, "topic": "alerts", "kind": kind, "seq": 0, "ts_ns": 1, "data": data})
            .to_string()
    }

    #[test]
    fn t_ui_061_the_window_comes_forward_once_each_time_a_critical_alert_starts_to_wait() {
        let mut waiting = BTreeSet::new();
        let mut begins =
            |kind: &str, data: Value| starts_to_wait(&mut waiting, &message(kind, data));
        // What waited before the topic was followed is no news.
        let before = json!({"alerts": [alert("a", "CRITICAL", true)]});
        assert!(!begins("snapshot", before));
        assert!(!begins("delta", alert("a", "CRITICAL", true)));
        // A new one is, and its repeats are not.
        assert!(begins("delta", alert("b", "CRITICAL", true)));
        assert!(!begins("delta", alert("b", "CRITICAL", true)));
        // Lower ones only wait in the inbox.
        assert!(!begins("delta", alert("c", "WARNING", true)));
        assert!(!begins("delta", alert("d", "CRITICAL", false)));
        // One that was acknowledged and waits again begins again.
        assert!(!begins("delta", alert("b", "CRITICAL", false)));
        assert!(begins("delta", alert("b", "CRITICAL", true)));
        // A word that is no message changes nothing.
        assert!(!starts_to_wait(&mut BTreeSet::new(), "not json"));
        assert!(!begins("heartbeat", json!({})));
    }
}
