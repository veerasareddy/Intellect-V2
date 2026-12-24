//! The desktop shell: one window that shows the approved screens. It holds no business logic.
//!
//! May depend on: `runtime`, `api` (04 §3).

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

// `tauri-build` sets `dev` whenever this feature is off, whatever the profile.
#[cfg(all(dev, not(debug_assertions)))]
compile_error!(
    "a release build needs the feature `tauri/custom-protocol`, which `tauri build` turns on: \
     without it the window loads the dev server (21 §4)"
);

pub mod bridge;

use tauri::webview::NewWindowResponse;
use tauri::{Config, Context, Runtime, Url, WebviewWindowBuilder};

/// Starts the app and returns when it has quit.
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .setup(|app| {
            let dev_server = dev_server(app.config(), tauri::is_dev());
            for window in &app.config().app.windows {
                let dev_server = dev_server.clone();
                WebviewWindowBuilder::from_config(app, window)?
                    .on_navigation(move |url| may_navigate(url, dev_server.as_ref()))
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .build()?;
            }
            Ok(())
        })
        .run(context())
}

/// The configuration, the capability, the icons and the built UI, compiled in. The macro may stand
/// only once, so the tests of the bridge get it from here.
pub fn context<R: Runtime>() -> Context<R> {
    tauri::generate_context!()
}

/// The dev server of a development build. A release build has none (21 §4).
fn dev_server(config: &Config, development: bool) -> Option<Url> {
    config.build.dev_url.clone().filter(|_| development)
}

/// Whether the window may go to `url`: to the bundled pages of the app, and in a development
/// build also to the dev server (21 §4).
pub fn may_navigate(url: &Url, dev_server: Option<&Url>) -> bool {
    // Tauri serves the bundled files here. The web view of Windows needs an http address.
    let (scheme, host) = if cfg!(windows) {
        ("http", "tauri.localhost")
    } else {
        ("tauri", "localhost")
    };
    let bundled = url.scheme() == scheme && url.host_str() == Some(host) && url.port().is_none();
    bundled || dev_server.is_some_and(|dev| url.origin() == dev.origin())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the web view of this system gets the bundled files from.
    const APP: &str = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    const DEV: &str = "http://127.0.0.1:5373";

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_window_stays_on_the_bundled_pages() {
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

    #[test]
    fn a_development_build_also_allows_the_dev_server() {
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

    #[test]
    fn a_release_build_knows_no_dev_server() {
        let context = context::<tauri::Wry>();
        assert_eq!(dev_server(context.config(), true), Some(url(DEV)));
        assert_eq!(dev_server(context.config(), false), None);
    }

    /// The values of the task's row. The policy allows no remote origin (21 §4).
    #[test]
    fn the_app_is_configured_as_specified() {
        let context = context::<tauri::Wry>();
        let (config, package) = (context.config(), context.package_info());
        assert_eq!(config.identifier, "com.intellect.v2");
        assert_eq!(package.name, "Intellect V2");
        assert_eq!(package.version.to_string(), "2.0.0");
        let dev_server = config.build.dev_url.as_ref().map(Url::as_str);
        assert_eq!(dev_server, Some("http://127.0.0.1:5373/"));
        let pages = config.build.frontend_dist.as_ref().map(ToString::to_string);
        assert_eq!(pages.as_deref(), Some("../ui/dist"));
        let policy = config.app.security.csp.as_ref().map(ToString::to_string);
        assert_eq!(
            policy.as_deref(),
            Some(
                "default-src 'self'; connect-src 'self' ipc: http://ipc.localhost; \
                 object-src 'none'; base-uri 'none'; form-action 'none'"
            )
        );
        assert!(config.app.security.dev_csp.is_none());
        assert!(config.plugins.0.is_empty());
        // `run` makes the windows, and the capability file names this one.
        let windows = config.app.windows.iter();
        let windows = windows.map(|window| (window.label.as_str(), window.create));
        assert!(windows.eq([("main", false)]));
        // It opens the bundled pages, at the address that `may_navigate` knows.
        let mut windows = config.app.windows.iter();
        assert!(windows.all(|w| w.url.to_string() == "index.html" && !w.use_https_scheme));
        // Only the bundler reads this part, so it is not compiled in.
        let written = include_str!("../tauri.conf.json");
        assert!(written.contains("\"active\": true,"));
        assert!(written.contains("\"targets\": [\"dmg\", \"msi\", \"appimage\", \"deb\"],"));
    }
}
