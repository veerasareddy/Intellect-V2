//! The blocks of 16 §7 and the safety state that they make. A block of the platform keeps every
//! entry out. A feed that is STALE or DOWN, and an option history below its gate, keep out the
//! entries on their instrument (REQ-MD-002, REQ-MD-022). A quote that is not execution-qualified
//! makes the platform DEGRADED only for a contract that holds something or that an order can still
//! fill on (ADR-0044); the entry on it is refused by the quote gate. Outside its scope a block
//! changes nothing but the state.
use super::state::{Start, State};
use super::{Action, ModeController, permits, text};
use api::types::system::{Safety, SafetyBlock, SafetyScope};
use api::types::text::{Masked, Text, Word};
use intellect_core::contract::{ContractId, ExposureKey};
use intellect_core::enums::{FeedQuality, SafetyState};
use intellect_core::reason::{Reason, ReasonCode};
use intellect_core::scope::InstrumentId;
use market::registry::Registry;
use std::path::Path;

/// The instruments that are traded (ADR-0023). VIX is only read, so no entry waits for its feed.
pub(crate) const TRADED: [InstrumentId; 3] =
    [InstrumentId::Spx, InstrumentId::Spy, InstrumentId::Qqq];

/// The feed of each traded instrument, in the order of `TRADED`, as the newest snapshot of the
/// market says it. Before the trading core has seen one nothing is known, and that is DOWN.
#[derive(PartialEq, Eq)]
struct Feeds([FeedQuality; 3]);

impl Default for Feeds {
    fn default() -> Self {
        Self([FeedQuality::Down; 3])
    }
}

/// What the other parts of the engine have found that blocks entries. None of it is stored: each
/// is judged where it is held, and it says it again when it changes.
#[derive(Default)]
pub(super) struct Seen {
    feeds: Feeds,
    /// Each instrument whose option history is below the gate, with the reason. Before the first
    /// snapshot it names none, because the feeds keep every entry out then.
    histories: Vec<(InstrumentId, Reason)>,
    /// Why the committed risk of an account keeps every entry out (30 §4).
    over_capital: Option<Reason>,
    /// The contracts with exposure or a pending entry whose quote is not execution-qualified.
    unqualified: Vec<(ExposureKey, Reason)>,
    /// The longs without full cover above the critical limit of
    /// `unprotected_exposure_seconds_over_budget` (20, 13 §6).
    uncovered: Vec<(ExposureKey, Reason)>,
    /// Why the lock file is no longer the one that this process holds. Until the next start.
    lock_lost: Option<Reason>,
}

/// Where a block that is narrower than the platform holds.
#[derive(Clone)]
pub enum Scope {
    Instrument(InstrumentId),
    Exposure(ExposureKey),
}

impl Scope {
    fn covers(&self, contract: &ContractId) -> bool {
        match self {
            Self::Instrument(of) => *of == InstrumentId::from(contract.underlying()),
            // The quote gate refuses an entry on that contract by the quote of its own moment, and
            // this look can be a second older (ADR-0044). The account refuses one on a long without
            // full cover by its own net.
            Self::Exposure(_) => false,
        }
    }
}

/// `true` when the new value is another one, which then stands.
fn changes<T: PartialEq>(old: &mut T, new: T) -> bool {
    let is_new = *old != new;
    if is_new {
        *old = new;
    }
    is_new
}

impl ModeController {
    /// What the newest snapshot of the market says of each feed. An instrument that it does not
    /// name has none. The trading core says it before it judges anything on that snapshot.
    pub(crate) fn feeds(&self, newest: impl IntoIterator<Item = (InstrumentId, FeedQuality)>) {
        let newest: Vec<_> = newest.into_iter().collect();
        let feed = |of| {
            let found = newest.iter().find(|(instrument, _)| *instrument == of);
            found.map_or(FeedQuality::Down, |(_, feed)| *feed)
        };
        let feeds = Feeds(TRADED.map(feed));
        self.sees(|seen| changes(&mut seen.feeds, feeds));
    }

    /// The instruments whose option history is below the gate of REQ-MD-022, each with its
    /// `HISTORY_NOT_READY`, as the newest snapshot says it.
    pub(crate) fn histories(&self, below: Vec<(InstrumentId, Reason)>) {
        self.sees(|seen| changes(&mut seen.histories, below));
    }

    /// Why the committed risk is above the risk capital of an account, or `None` (30 §4).
    pub(crate) fn over_capital(&self, over: Option<Reason>) {
        self.sees(|seen| changes(&mut seen.over_capital, over));
    }

    /// The contracts with exposure or a pending entry whose quote is not execution-qualified.
    pub(crate) fn unqualified(&self, held: Vec<(ExposureKey, Reason)>) {
        self.sees(|seen| changes(&mut seen.unqualified, held));
    }

    /// The longs without full cover for too long. The account refuses the entry on each.
    pub(crate) fn uncovered(&self, longs: Vec<(ExposureKey, Reason)>) {
        self.sees(|seen| changes(&mut seen.uncovered, longs));
    }
    /// The same as the health thread reads it for its alert.
    pub(crate) fn unqualified_quotes(&self) -> Vec<(ExposureKey, Reason)> {
        self.lock().seen.unqualified.clone()
    }

    /// The lock file in this data folder is no longer the one that this process holds (21 §3).
    /// Only a start ends it.
    pub(crate) fn lock_is_lost(&self, folder: &Path) {
        let folder = text(&folder.display().to_string());
        let lost = Reason::new(ReasonCode::InstanceLockLost, [("folder", folder)]);
        self.sees(|seen| seen.lock_lost.is_none() && changes(&mut seen.lock_lost, Some(lost)));
    }

    /// Most news changes nothing, and then nothing is published.
    fn sees(&self, change: impl FnOnce(&mut Seen) -> bool) {
        let mut state = self.lock();
        if change(&mut state.seen) {
            self.settle(&mut state);
        }
    }

    /// What the table of 16 §7 says now, or the reason for its "Refused". Only the blocks of the
    /// whole platform keep an entry out here; `permits_on` adds those of its contract.
    pub fn permits(&self, action: Action) -> Result<(), Reason> {
        permits::judge(action, &self.settled())
    }

    /// The same for an action on this contract.
    pub fn permits_on(&self, action: Action, contract: &ContractId) -> Result<(), Reason> {
        permits::judge_on(action, Some(contract), &self.settled())
    }
}

impl State {
    pub fn safety_state(&self) -> SafetyState {
        if !self.effective().halts.is_empty() {
            SafetyState::Halted
        } else if self.blocks().is_empty() && self.scoped().is_empty() {
            SafetyState::Normal
        } else {
            SafetyState::Degraded
        }
    }

    /// Why no new entry is taken on the whole platform.
    pub fn blocks(&self) -> Vec<Reason> {
        let code_if = |blocks: bool, code| blocks.then_some(code);
        let codes = [
            code_if(self.effective().kill_switch, ReasonCode::KillSwitch),
            code_if(self.start != Start::Ready, ReasonCode::PlatformNotReady),
        ];
        let mode = self.platform_mode().to_string();
        let reason = |code| Reason::new(code, [("platform_mode", text(&mode))]);
        let others = codes.into_iter().flatten().map(reason);
        let lost = self.seen.lock_lost.iter().cloned();
        let over = self.seen.over_capital.iter().cloned();
        let stopping = self.stopping().into_iter();
        stopping.chain(others).chain(over).chain(lost).collect()
    }

    /// Why no new entry is taken in a scope narrower than the platform: on each instrument whose
    /// feed is STALE or DOWN or whose option history is below the gate, and on each contract at
    /// stake whose quote is not qualified or whose long has had no full cover for too long.
    pub fn scoped(&self) -> Vec<(Scope, Reason)> {
        let stale = [FeedQuality::Stale, FeedQuality::Down];
        let feeds = TRADED.into_iter().zip(self.seen.feeds.0);
        let feeds = feeds.filter(|(_, feed)| stale.contains(feed));
        let feeds = feeds.map(|(instrument, feed)| {
            let evidence = [
                ("instrument", text(&instrument.to_string())),
                ("feed", text(&feed.to_string())),
            ];
            (instrument, Reason::new(ReasonCode::FeedStale, evidence))
        });
        let histories = self.seen.histories.iter().cloned();
        let instruments = feeds.chain(histories);
        let instruments = instruments.map(|(of, reason)| (Scope::Instrument(of), reason));
        let exposures = self.seen.unqualified.iter().chain(&self.seen.uncovered);
        let exposures =
            exposures.map(|(key, reason)| (Scope::Exposure(key.clone()), reason.clone()));
        instruments.chain(exposures).collect()
    }

    /// The blocks of the scope of an action on this contract. Go Live and an update meet every one
    /// (16 §7, "in scope").
    pub fn scoped_on(&self, action: Action, on: Option<&ContractId>) -> Vec<Reason> {
        let is_everywhere = matches!(action, Action::GoLive | Action::InstallUpdate);
        let scoped = self.scoped().into_iter();
        let covers = |scope: &Scope| is_everywhere || on.is_some_and(|it| scope.covers(it));
        let scoped = scoped.filter(|(scope, _)| covers(scope));
        scoped.map(|(_, reason)| reason).collect()
    }

    pub fn safety(&self, registry: &Registry) -> Safety {
        let platform = self.blocks().into_iter();
        let platform = platform.map(|reason| (SafetyScope::Platform, reason));
        let scoped = self
            .scoped()
            .into_iter()
            .map(|(scope, reason)| match scope {
                Scope::Instrument(of) => (SafetyScope::Instrument(Text(of)), reason),
                Scope::Exposure(key) => (SafetyScope::Exposure(Masked(key)), reason),
            });
        let blocks = platform.chain(scoped).map(|(scope, reason)| SafetyBlock {
            scope,
            reason: reason.into(),
        });
        Safety {
            state: Word(self.safety_state()),
            blocks: blocks.collect(),
            halt: self.shown_halt(registry),
        }
    }
}
