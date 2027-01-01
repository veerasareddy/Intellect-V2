//! What a self-check does on the pages, as a person would (25 §4): it types, presses and looks.
//! The page's side of it is `pages.js`; each question gives `null` until what it needs is there.

use super::{Check, Page, Step};
use api::ops::session::Secret;
use serde_json::{Value, json};

/// Where the first step keeps its password for the later ones, in the stand-in for the store.
pub(super) const PASSWORD_ITEM: &str = "self-check.password";
/// The errors that the page did not catch, from its first line on.
pub(super) const ERRORS: &str = "window.__selfCheck?.errors ?? null";
/// A password made for this run.
pub(super) const DRAW: &str = "window.__selfCheck.draw()";
/// The pages that need a session are there.
pub(super) const SIGNED_IN: &str = "window.__selfCheck.signedIn()";
/// The heading of the page Config and, in its row, the value that the first step applied.
pub(super) const CONFIG_SHOWN: &str = "window.__selfCheck.configShown()";

/// The heading of the page Options and the signal, as the engine answers without prices.
pub(super) const OPTIONS_SHOWN: &str = "window.__selfCheck.optionsShown()";

/// The heading of the page Manual and that the engine has no option chain.
pub(super) const MANUAL_SHOWN: &str = "window.__selfCheck.manualShown()";

/// The presses that open the row "Backups kept".
const CONFIG: [&str; 2] = ["config", "section"];

impl Check {
    /// The first step makes the owner and says that the recovery code is written down; the second
    /// signs in with the password of the first. After each, the set-up list comes at every start
    /// (25 §2, ADR-0063), and each leaves it by "Go to the Dashboard" without the tick.
    pub(super) fn enters(&self, page: &impl Page) -> Result<(), String> {
        let first = self.step == Step::First;
        let (password, fields) = if first {
            (self.draw_password(page)?, 2)
        } else {
            (self.stored_password()?, 1)
        };
        let filled = self.value(page, &fill(fields, &password));
        filled.map_err(|late| format!("no {fields} password fields {late}"))?;
        if first {
            self.press(page, "create")?;
            self.press(page, "written")?;
        } else {
            self.press(page, "sign_in")?;
        }
        self.press(page, "dashboard")?;
        let signed_in = self.value(page, SIGNED_IN);
        signed_in.map_err(|late| format!("the pages did not open {late}"))?;
        Ok(())
    }

    /// Opens each page that the milestone has built. A later screen task adds its page here.
    pub(super) fn opens_config(&self, page: &impl Page) -> Result<(), String> {
        for key in CONFIG {
            self.press(page, key)?;
        }
        let shown = self.value(page, CONFIG_SHOWN);
        shown.map_err(|late| format!("no heading, or no Backups kept of 15, {late}"))?;
        Ok(())
    }

    pub(super) fn opens_options(&self, page: &impl Page) -> Result<(), String> {
        self.press(page, "options")?;
        let shown = self.value(page, OPTIONS_SHOWN);
        shown.map_err(|late| format!("no heading, or no signal on the page Options, {late}"))?;
        Ok(())
    }

    pub(super) fn opens_manual(&self, page: &impl Page) -> Result<(), String> {
        self.press(page, "manual")?;
        let shown = self.value(page, MANUAL_SHOWN);
        shown.map_err(|late| format!("no heading, or not why there is no chain, {late}"))?;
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

    fn press(&self, page: &impl Page, key: &str) -> Result<(), String> {
        let pressed = self.value(page, &press(key));
        let pressed = pressed.map_err(|late| format!("no button to press for {key} {late}"));
        pressed.map(|_| ())
    }
}

/// Types `text` into each of the `fields` password fields of the page, once they are there.
pub(super) fn fill(fields: usize, text: &str) -> String {
    let text = Value::from(text);
    format!("window.__selfCheck.fill({fields}, {text})")
}

/// Presses the button that `pages.js` names `key`, once.
pub(super) fn press(key: &str) -> String {
    let key = Value::from(key);
    format!("window.__selfCheck.press({key})")
}
