//! What a self-check does on the pages, as a person would (25 §4): it types, presses and looks.
//! Each script gives `null` until what it needs is there, and a press is made once.

use super::{Check, Page, Step};
use api::ops::session::Secret;
use serde_json::{Value, json};

/// Where the first step keeps its password for the later ones, in the stand-in for the store.
pub(super) const PASSWORD_ITEM: &str = "self-check.password";
/// Notes each error that the page does not catch, from here on.
pub(super) const LISTEN: &str = r#"(() => { const s = (window.__selfCheck ??= {}); if (!s.errors) { s.errors = []; window.addEventListener("error", (event) => s.errors.push(String(event.message))); window.addEventListener("unhandledrejection", (event) => s.errors.push(String(event.reason))) } return true })()"#;
pub(super) const ERRORS: &str = "window.__selfCheck?.errors ?? null";
/// A password made for this run: 48 characters, drawn at random.
pub(super) const DRAW: &str = r#"(() => { const s = (window.__selfCheck ??= {}); return (s.password ??= Array.from(crypto.getRandomValues(new Uint8Array(24)), (b) => b.toString(16).padStart(2, "0")).join("")) })()"#;
/// The pages that need a session are there.
pub(super) const SIGNED_IN: &str =
    r#"document.querySelector('nav[aria-label="Pages"]') ? true : null"#;
/// The heading of the page Config and, in its row, the value that the first step applied.
pub(super) const CONFIG_SHOWN: &str = r#"[...document.querySelectorAll("h1")].some((heading) => heading.textContent.includes("Configuration Console")) && document.querySelector('input[aria-label="Backups kept"]')?.value === "15" ? true : null"#;

/// The presses that open the row "Backups kept": a key, where the button is and a part of its text.
const CONFIG: [(&str, &str, &str); 3] = [
    ("config", r#"nav[aria-label="Pages"] button"#, "Config"),
    (
        "section",
        r#"nav[aria-label="Settings sections"] button"#,
        "System & profile",
    ),
    ("advanced", "button", "Advanced"),
];

impl Check {
    /// The first step makes the owner and says that the recovery code is written down; the second
    /// signs in with the password of the first.
    pub(super) fn enters(&self, page: &impl Page) -> Result<(), String> {
        self.value(page, LISTEN)?;
        let first = self.step == Step::First;
        let (password, fields) = if first {
            (self.draw_password(page)?, 2)
        } else {
            (self.stored_password()?, 1)
        };
        let filled = self.value(page, &fill(fields, &password));
        filled.map_err(|late| format!("no {fields} password fields {late}"))?;
        if first {
            self.press(page, "create", "button", "Create Password")?;
            self.press(page, "written", "button", "I have written it down")?;
        } else {
            self.press(page, "sign_in", "button", "Sign In")?;
        }
        let signed_in = self.value(page, SIGNED_IN);
        signed_in.map_err(|late| format!("the pages did not open {late}"))?;
        Ok(())
    }

    /// Opens each page that the milestone has built. A later screen task adds its page here.
    pub(super) fn opens_config(&self, page: &impl Page) -> Result<(), String> {
        for (key, within, text) in CONFIG {
            self.press(page, key, within, text)?;
        }
        let shown = self.value(page, CONFIG_SHOWN);
        shown.map_err(|late| format!("no heading, or no Backups kept of 15, {late}"))?;
        Ok(())
    }

    pub(super) fn raised_nothing(&self, page: &impl Page) -> Result<(), String> {
        let errors = self.value(page, ERRORS)?;
        if errors == json!([]) {
            Ok(())
        } else {
            Err(format!("the page raised {errors}"))
        }
    }

    fn draw_password(&self, page: &impl Page) -> Result<String, String> {
        let drawn = self.value(page, DRAW)?;
        let password = drawn.as_str().ok_or("the page drew no password")?;
        let item = Secret::new(password.to_owned());
        let store = self.store.get().ok_or("no stand-in for the secret store")?;
        let kept = store.write(PASSWORD_ITEM, &item);
        kept.map_err(|_| "the password was not kept")?;
        Ok(password.to_owned())
    }

    fn stored_password(&self) -> Result<String, String> {
        let store = self.store.get().ok_or("no stand-in for the secret store")?;
        let item = store.read(PASSWORD_ITEM).ok().flatten();
        let item = item.ok_or("no password of the first step")?;
        Ok(item.text().to_owned())
    }

    fn press(&self, page: &impl Page, key: &str, within: &str, text: &str) -> Result<(), String> {
        let pressed = self.value(page, &press(key, within, text));
        let pressed = pressed.map_err(|late| format!("no button {text} to press {late}"));
        pressed.map(|_| ())
    }
}

/// Types `text` into each of the `fields` password fields of the page, once they are there.
pub(super) fn fill(fields: usize, text: &str) -> String {
    let text = Value::from(text);
    format!(
        r#"(() => {{ const inputs = [...document.querySelectorAll('input[type="password"]')]; if (inputs.length !== {fields}) return null; const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set; for (const input of inputs) {{ set.call(input, {text}); input.dispatchEvent(new Event("input", {{ bubbles: true }})) }} return true }})()"#
    )
}

/// Presses the first button in `within` that can be pressed and reads `text`.
pub(super) fn press(key: &str, within: &str, text: &str) -> String {
    let (within, text) = (Value::from(within), Value::from(text));
    format!(
        r#"(() => {{ const s = (window.__selfCheck ??= {{}}); if (s.{key}) return true; const button = [...document.querySelectorAll({within})].find((one) => !one.disabled && one.textContent.includes({text})); if (!button) return null; s.{key} = true; button.click(); return true }})()"#
    )
}
