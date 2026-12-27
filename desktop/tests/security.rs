//! What the page may do (T-SEC-002, M0 part; 21 §4): the operations of this build and the
//! transport calls of 19 §5 from the window `main` and nothing else, no other origin, and no remote
//! origin in the policy. That the engine opens no socket is checked from outside (M0-48).

#![cfg(test)]
#![forbid(unsafe_code)]

use desktop::{may_follow, may_navigate};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse, RuntimeAuthority};
use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder};
use tauri::utils::acl::capability::{Capability, PermissionEntry};
use tauri::utils::acl::manifest::Manifest;
use tauri::utils::acl::resolved::Resolved;
use tauri::utils::acl::{APP_ACL_KEY, Commands, Permission};
use tauri::utils::config::DisabledCspModificationKind;
use tauri::utils::platform::Target;
use tauri::webview::InvokeRequest;
use tauri::{App, Context, Url, WebviewWindow, WebviewWindowBuilder};

/// The operations and the transport calls of 19 §5, as the commands of the shell.
const COMMANDS: [&str; 95] = [
    "system_version",
    "system_status",
    "system_restart",
    "system_shutdown",
    "system_answer_stop",
    "owner_create",
    "owner_confirm_recovery_code",
    "owner_set_password",
    "owner_recover",
    "owner_new_recovery_code",
    "owner_finish_setup",
    "session_login",
    "session_logout",
    "config_schema",
    "config_section",
    "config_save_draft",
    "config_validate",
    "config_apply",
    "config_rollback",
    "config_versions",
    "config_export",
    "config_import",
    "mode_get",
    "mode_set_dry_run",
    "mode_set_kill_switch",
    "safety_state",
    "safety_resume",
    "alerts_inbox",
    "alerts_ack",
    "health_summary",
    "health_invariants",
    "health_latency",
    "doctor_run",
    "doctor_report",
    "market_quotes",
    "market_expiries",
    "market_chain",
    "market_bars",
    "market_feed_health",
    "market_history_readiness",
    "market_intelligence",
    "market_strikes",
    "market_context",
    "tracking_market_context",
    "positions_list",
    "positions_limit_exit",
    "positions_flatten",
    "positions_flatten_all",
    "positions_set_policy",
    "positions_assign_execution",
    "orders_preflight",
    "orders_place",
    "orders_modify",
    "orders_cancel",
    "orders_cancel_all",
    "orders_trace",
    "orders_owner_resolution",
    "trades_list",
    "trades_get",
    "trades_timeline",
    "trades_study",
    "receipts_get",
    "portfolio_summary",
    "scanners_list",
    "signals_tape",
    "decisions_list",
    "decisions_get",
    "stats_single",
    "portfolio_growth",
    "dashboard_summary",
    "risk_settings",
    "venues_list",
    "studio_catalogue",
    "studio_definitions",
    "studio_templates",
    "studio_definition",
    "studio_create",
    "studio_duplicate",
    "studio_save_draft",
    "studio_rename",
    "studio_discard_draft",
    "studio_validate",
    "studio_preview",
    "studio_apply",
    "studio_pause",
    "studio_resume",
    "studio_archive_impact",
    "studio_archive",
    "studio_restore",
    "player_sessions",
    "player_control",
    "subscribe",
    "unsubscribe",
    "resync",
    "heartbeat",
];

/// What `tauri-build` wrote of the permissions and of every file in `capabilities/`.
const MANIFESTS: &str = include_str!("../gen/schemas/acl-manifests.json");
const CAPABILITIES: &str = include_str!("../gen/schemas/capabilities.json");

/// Where the web view of this system gets the bundled files from.
const APP: &str = if cfg!(windows) {
    "http://tauri.localhost"
} else {
    "tauri://localhost"
};
const DEV: &str = "http://127.0.0.1:5373";

fn manifests() -> BTreeMap<String, Manifest> {
    serde_json::from_str(MANIFESTS).unwrap()
}

fn capabilities() -> BTreeMap<String, Capability> {
    serde_json::from_str(CAPABILITIES).unwrap()
}

#[test]
fn t_sec_002_the_capabilities_grant_these_calls_to_the_window_main_and_nothing_else() {
    // The file says these keys and no other: no `remote`, no `webviews`, no platform.
    let written: Value = serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
    let granted = COMMANDS.map(|command| format!("allow-{}", command.replace('_', "-")));
    let mut expected =
        json!({"identifier": "main", "windows": ["main"], "permissions": &granted[..]});
    expected["description"] = written["description"].clone();
    assert_eq!(written, expected);

    // `build.rs` declares no other command: each declared one has these two permissions.
    let declared = &manifests()[APP_ACL_KEY].permissions;
    let both = granted.iter().flat_map(|allow| {
        let deny = allow.replacen("allow", "deny", 1);
        [allow.clone(), deny]
    });
    assert_eq!(
        declared.keys().cloned().collect::<BTreeSet<_>>(),
        both.collect::<BTreeSet<_>>()
    );

    assert_eq!(capabilities().keys().collect::<Vec<_>>(), ["main"]);
}

/// What the file of the build cannot show: the configuration can add to it, and can loosen what
/// the page may load.
#[test]
fn t_sec_002_the_configuration_adds_no_capability_and_allows_no_remote_origin() {
    let context = desktop::context::<MockRuntime>();
    let app = &context.config().app;
    let security = &app.security;
    // Without this list every file in `capabilities/` counts; with it only this one.
    let named = serde_json::to_value(&security.capabilities).unwrap();
    assert_eq!(named, json!(["main"]));
    assert!(!app.with_global_tauri);
    assert_eq!(
        security.dangerous_disable_asset_csp_modification,
        DisabledCspModificationKind::Flag(false)
    );
    assert!(security.headers.is_none());
    assert!(!security.asset_protocol.enable);
    let policy = security.csp.as_ref().unwrap().to_string();
    let directives: BTreeMap<&str, Vec<&str>> = policy
        .split(';')
        .filter_map(|directive| {
            let mut words = directive.split_whitespace();
            Some((words.next()?, words.collect()))
        })
        .collect();
    // What no other directive names falls back to this one.
    assert_eq!(directives["default-src"], ["'self'"]);
    for (directive, sources) in directives {
        for source in sources {
            // The last two are the bridge itself: it has this address on Windows.
            assert!(
                ["'self'", "'none'", "ipc:", "http://ipc.localhost"].contains(&source),
                "{directive} allows {source}"
            );
        }
    }
}

/// The compiled app with a handler that only writes down what reaches it.
struct Page {
    app: App<MockRuntime>,
    main: WebviewWindow<MockRuntime>,
    reached: Arc<Mutex<Vec<String>>>,
}

impl Page {
    fn new(context: Context<MockRuntime>) -> Self {
        let reached = Arc::new(Mutex::new(Vec::new()));
        let seen = reached.clone();
        let app = mock_builder()
            .invoke_handler(move |invoke| {
                let command = invoke.message.command().to_owned();
                seen.lock().unwrap().push(command);
                invoke.resolver.resolve("ran");
                true
            })
            .build(context)
            .unwrap();
        let main = window(&app, "main");
        Self { app, main, reached }
    }

    /// `Err` is the text of the rejection.
    fn call(&self, window: &WebviewWindow<MockRuntime>, from: &str, command: &str) -> Answer {
        let request = InvokeRequest {
            cmd: command.to_owned(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: from.parse().unwrap(),
            body: InvokeBody::Json(json!({})),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        };
        let (answered, answers) = channel();
        let respond = Box::new(move |_, _, response, _, _| {
            let _ = answered.send(response);
        });
        window.as_ref().clone().on_message(request, respond);
        match answers.recv_timeout(Duration::from_secs(60)).unwrap() {
            InvokeResponse::Ok(_) => Ok(()),
            InvokeResponse::Err(error) => Err(error.0.as_str().unwrap().to_owned()),
        }
    }

    fn reached(&self) -> Vec<String> {
        self.reached.lock().unwrap().clone()
    }
}

type Answer = Result<(), String>;

fn window(app: &App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
    let builder = WebviewWindowBuilder::new(app, label, Default::default());
    builder.build().unwrap()
}

fn assert_refused(answer: Answer, case: &str) {
    let message = answer.expect_err(case);
    assert!(message.contains("not allowed"), "{case}: {message}");
}

#[test]
fn t_sec_002_a_call_that_is_not_granted_is_refused_before_any_handler() {
    let page = Page::new(desktop::context());
    let other = window(&page.app, "other");
    for command in COMMANDS {
        assert_refused(page.call(&other, APP, command), command);
        // Another origin in the granted window.
        let remote = page.call(&page.main, "https://example.com/", command);
        assert_refused(remote, command);
    }
    for command in [
        "plugin:event|listen",
        "plugin:event|emit",
        "plugin:window|close",
        "plugin:webview|create_webview_window",
        "config_delete",
    ] {
        assert_refused(page.call(&page.main, APP, command), command);
    }
    assert!(page.reached().is_empty(), "{:?}", page.reached());
    // The handler is there, and the window `main` gets each of them.
    for command in COMMANDS {
        assert_eq!(page.call(&page.main, APP, command), Ok(()));
    }
    assert_eq!(page.reached(), COMMANDS);
}

/// The app with one command more, declared as `build.rs` declares the others: it has a permission
/// of its own, which the capability of `main` grants only if `granted`. No shipped build has it.
fn with_probe(granted: bool) -> Context<MockRuntime> {
    let mut manifests = manifests();
    let permission = Permission {
        identifier: "allow-probe".to_owned(),
        commands: Commands {
            allow: vec!["probe".to_owned()],
            deny: Vec::new(),
        },
        ..Permission::default()
    };
    let declared = manifests.get_mut(APP_ACL_KEY).unwrap();
    declared
        .permissions
        .insert("allow-probe".to_owned(), permission);
    let mut capabilities = capabilities();
    if granted {
        let entry = PermissionEntry::PermissionRef("allow-probe".to_owned().try_into().unwrap());
        capabilities
            .get_mut("main")
            .unwrap()
            .permissions
            .push(entry);
    }
    let resolved = Resolved::resolve(&manifests, capabilities, Target::current()).unwrap();
    let mut context = desktop::context();
    *context.runtime_authority_mut() = RuntimeAuthority::new(manifests, resolved);
    context
}

/// An unknown command is refused as well, so the refusal must be the one of the access control
/// for a command that exists, and the same command must run once it is granted.
#[test]
fn t_sec_002_a_declared_command_runs_only_once_it_is_granted() {
    let page = Page::new(with_probe(false));
    let message = page.call(&page.main, APP, "probe").unwrap_err();
    assert!(message.starts_with("probe not allowed."), "{message}");
    assert!(
        message.ends_with("Permissions associated with this command: allow-probe"),
        "{message}"
    );
    let unknown = page.call(&page.main, APP, "nothing").unwrap_err();
    assert!(unknown.ends_with("Command not found"), "{unknown}");
    assert!(page.reached().is_empty(), "{:?}", page.reached());

    let page = Page::new(with_probe(true));
    assert_eq!(page.call(&page.main, APP, "probe"), Ok(()));
    assert_eq!(page.reached(), ["probe"]);
}

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

#[test]
fn t_sec_002_the_window_stays_on_the_bundled_pages() {
    assert!(may_navigate(&url(APP), None));
    assert!(may_navigate(
        &url(&format!("{APP}/spreads?tab=1#top")),
        None
    ));
    let foreign = if cfg!(windows) {
        ["tauri://localhost", "https://tauri.localhost"]
    } else {
        ["http://tauri.localhost", "https://localhost"]
    };
    for other in [
        "https://example.com/",
        "http://localhost/",
        "tauri://example.com/",
        "http://tauri.localhost.example.com/",
        "about:blank",
        "data:text/html,x",
        "file:///etc/hosts",
        "blob:tauri://localhost/0",
        DEV,
    ]
    .into_iter()
    .chain(foreign)
    {
        assert!(!may_navigate(&url(other), None), "{other}");
    }
    assert!(!may_navigate(&url(&format!("{APP}:81")), None));
}

/// The one address the window follows beside its pages is a `blob:` of such a page, and only on
/// Linux, where the web view asks before it saves a download link.
#[test]
fn t_sec_002_for_a_download_nothing_of_another_origin_is_followed() {
    let own = url(&format!("blob:{APP}/0"));
    assert_eq!(may_follow(&own, None), cfg!(target_os = "linux"));
    assert!(may_follow(&url(APP), None));
    for other in [
        "blob:https://example.com/0",
        "blob:null/0",
        "data:text/html,x",
        "https://example.com/",
        "file:///etc/hosts",
    ] {
        assert!(!may_follow(&url(other), None), "{other}");
    }
}

#[test]
fn t_sec_002_a_development_build_also_allows_the_dev_server_and_nothing_more() {
    let dev = url(DEV);
    let allows = |text: &str| may_navigate(&url(text), Some(&dev));
    assert!(allows(DEV) && allows(&format!("{DEV}/spreads")) && allows(APP));
    for other in [
        "http://127.0.0.1:5374/",
        "https://127.0.0.1:5373/",
        "http://localhost:5373/",
        "https://example.com/",
    ] {
        assert!(!allows(other), "{other}");
    }
}
