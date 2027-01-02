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
mod download;
mod lifecycle;
mod restart;
mod self_check;
mod start_screen;

pub use lifecycle::run;
use tauri::{Config, Context, Runtime, Url};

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

/// What the window lets the web view follow. WebKitGTK asks here about a download link before it
/// turns it into a download (`download`), so on Linux what a page of the app made is followed too.
/// The other two web views do not ask.
pub fn may_follow(url: &Url, dev_server: Option<&Url>) -> bool {
    may_navigate(url, dev_server)
        || (cfg!(target_os = "linux") && download::from_the_app(url, dev_server))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEV: &str = "http://127.0.0.1:5373";

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    // The navigation rule is tested in `tests/security.rs`.

    #[test]
    fn a_release_build_knows_no_dev_server() {
        let context = context::<tauri::Wry>();
        assert_eq!(dev_server(context.config(), true), Some(url(DEV)));
        assert_eq!(dev_server(context.config(), false), None);
    }

    /// The web view of Windows also works on the network when the page asks for nothing, and may
    /// then hold a UDP socket (21 §4, REQ-UI-043), so it resolves no host but that of the dev
    /// server. The names of the app, `tauri.localhost` and `ipc.localhost`, need no address: wry
    /// answers a request to them itself, before it reaches the network. While they had one, the
    /// web view connected to port 80 of this computer, where any program may listen; the smoke
    /// test found it. The value replaces the default of wry 0.58.2 and therefore repeats it whole;
    /// compare the two again when wry changes.
    #[test]
    fn the_web_view_of_windows_resolves_no_network_host() {
        let context = context::<tauri::Wry>();
        let windows = &context.config().app.windows;
        assert!(!windows.is_empty());
        for window in windows {
            let value = window.additional_browser_args.as_deref();
            assert_eq!(
                value,
                Some(
                    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
                     --autoplay-policy=no-user-gesture-required \
                     --host-resolver-rules=\"MAP * ^NOTFOUND, EXCLUDE 127.0.0.1\""
                )
            );
        }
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
