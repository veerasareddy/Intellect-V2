//! The values in force (06 L4). Only the ConfigAuthority makes an [`EffectiveConfig`]. Everybody
//! else asks [`InForce`] for the one that counts now.

use super::Values;
use super::flat::Scope;
use super::latest::Latest;
use intellect_core::config::Settings;
use intellect_core::id::ConfigVersion;
use intellect_core::scope::{UnderlyingId, VenueId};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The values that are in force at one moment. It never changes: a change makes another one.
/// Everybody can read it:
///
/// ```
/// use runtime::config_authority::InForce;
///
/// fn hours(in_force: &InForce) -> u32 {
///     in_force.now().settings().owner_session_hours
/// }
/// ```
///
/// Nobody but the ConfigAuthority can make one (T-A-004):
///
/// ```compile_fail,E0451
/// use intellect_core::config::Settings;
/// use intellect_core::id::ConfigVersion;
/// use runtime::config_authority::EffectiveConfig;
///
/// fn make(version: ConfigVersion, settings: Settings) -> EffectiveConfig {
///     EffectiveConfig { version, waiting: Vec::new(), risk: Default::default(), settings }
/// }
/// ```
///
/// Nobody can change a value in it (T-A-004):
///
/// ```compile_fail,E0594
/// use runtime::config_authority::EffectiveConfig;
///
/// fn write(config: &mut EffectiveConfig) {
///     config.settings().owner_session_hours = 24;
/// }
/// ```
#[derive(Debug)]
pub struct EffectiveConfig {
    version: ConfigVersion,
    waiting: Vec<String>,
    risk: Values,
    settings: Settings,
}

impl EffectiveConfig {
    /// `None` when a setting of this build has no value.
    pub(super) fn of(latest: &Latest) -> Option<Self> {
        let values = latest.in_force();
        Some(Self {
            version: latest.version(),
            waiting: latest.waiting.keys().cloned().collect(),
            settings: Settings::of(&values)?,
            risk: values
                .into_iter()
                .filter(|(id, _)| id.starts_with("risk."))
                .collect(),
        })
    }

    /// The latest version. The values are its values, except for the fields that wait.
    pub fn version(&self) -> ConfigVersion {
        self.version
    }

    /// The fields whose value in the latest version is not in force yet, in ascending order. A
    /// receipt names them (REQ-CFG-009).
    pub fn waiting(&self) -> &[String] {
        &self.waiting
    }

    /// Those of the section `risk` in force, by the ids of their fields.
    pub fn risk(&self) -> &Values {
        &self.risk
    }

    /// The values in force.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
}

/// Where every thread of the engine finds the values in force. The ConfigAuthority changes them
/// once their record is durable (18 §Activation), and nobody else can (T-A-004):
///
/// ```compile_fail,E0624
/// use runtime::config_authority::{EffectiveConfig, InForce};
///
/// fn put(in_force: &InForce, config: EffectiveConfig) {
///     in_force.replace(config);
/// }
/// ```
#[derive(Clone)]
pub struct InForce(Arc<Mutex<Now>>);

struct Now {
    config: Arc<EffectiveConfig>,
    /// Where a value of the class `NEXT_FLAT` is about to take effect.
    held: Vec<Scope>,
}

impl InForce {
    pub(super) fn new(config: EffectiveConfig) -> Self {
        Self::of(Arc::new(config))
    }

    /// The values of this moment for a preview, so that no change of the settings divides its result
    /// into two halves.
    pub(crate) fn as_they_are(&self) -> Self {
        Self::of(self.now())
    }

    fn of(config: Arc<EffectiveConfig>) -> Self {
        let held = Vec::new();
        Self(Arc::new(Mutex::new(Now { config, held })))
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Those of this moment. Whoever decides something by them asks again for the next decision.
    pub fn now(&self) -> Arc<EffectiveConfig> {
        Arc::clone(&self.lock().config)
    }

    /// The values that an entry there is decided by. `None`: a value is about to take effect there,
    /// so no entry may be approved now. The RiskAuthority asks it in the same step of its thread in
    /// which it reserves the exposure of the entry: what the thread tells of its accounts after
    /// that step then has the entry in it.
    pub fn for_entry(
        &self,
        venue: VenueId,
        underlying: UnderlyingId,
    ) -> Option<Arc<EffectiveConfig>> {
        let now = self.lock();
        let is_held = now.held.iter().any(|scope| scope.covers(venue, underlying));
        (!is_held).then(|| Arc::clone(&now.config))
    }

    /// From here on no entry is approved in these scopes, and in every other one again.
    pub(super) fn hold(&self, scopes: Vec<Scope>) {
        self.lock().held = scopes;
    }

    /// Puts these values in force, and nothing is held any more.
    pub(super) fn replace(&self, config: EffectiveConfig) {
        *self.lock() = Now {
            config: Arc::new(config),
            held: Vec::new(),
        };
    }
}

/// For the scenarios: no authority, no journal.
#[cfg(any(test, feature = "contract-suite"))]
impl InForce {
    /// The shipped values with these in their place. `None` when that is no whole configuration.
    pub(crate) fn shipped_but(changes: super::Values) -> Option<Self> {
        let mut values = super::defaults(intellect_core::config::MANIFEST);
        values.extend(changes);
        EffectiveConfig::of(&Latest::first(values)).map(Self::new)
    }
}

/// For the tests of whoever reads the values: no authority, no journal.
#[cfg(test)]
impl InForce {
    pub(crate) fn shipped() -> Self {
        Self::shipped_but(super::Values::new()).unwrap()
    }

    /// Puts the shipped values in force, with this one in its place.
    pub(crate) fn set(&self, id: &str, value: intellect_core::config::SettingValue) {
        let mut latest = Self::first_version();
        let before = latest.values.insert(id.to_owned(), value);
        assert!(before.is_some(), "{id}");
        self.replace(EffectiveConfig::of(&latest).unwrap());
    }

    /// A value is about to take effect everywhere.
    pub(crate) fn hold_everywhere(&self) {
        self.hold(vec![Scope::Platform]);
    }

    fn first_version() -> Latest {
        Latest::first(super::defaults(intellect_core::config::MANIFEST))
    }
}
