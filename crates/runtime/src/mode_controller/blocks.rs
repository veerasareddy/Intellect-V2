//! The blocks of 16 §7 and the safety state that they make. A block of the platform keeps every
//! entry out. A feed that is STALE or DOWN keeps out the entries on its instrument (REQ-MD-002,
//! `FEED_STALE`). Outside that scope it changes nothing but the state.
use super::state::{Start, State};
use super::{Action, ModeController, permits, text};
use api::types::system::{Safety, SafetyBlock, SafetyScope};
use api::types::text::{Text, Word};
use intellect_core::contract::ContractId;
use intellect_core::enums::{FeedQuality, SafetyState};
use intellect_core::reason::{Reason, ReasonCode};
use intellect_core::scope::InstrumentId;
use market::registry::Registry;

/// The instruments that are traded (ADR-0023). VIX is only read, so no entry waits for its feed.
const TRADED: [InstrumentId; 3] = [InstrumentId::Spx, InstrumentId::Spy, InstrumentId::Qqq];

/// The feed of each traded instrument, in the order of `TRADED`, as the newest snapshot of the
/// market says it. Before the trading core has seen one nothing is known, and that is DOWN.
#[derive(PartialEq, Eq)]
pub(super) struct Feeds([FeedQuality; 3]);

impl Default for Feeds {
    fn default() -> Self {
        Self([FeedQuality::Down; 3])
    }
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
        let mut state = self.lock();
        // Most snapshots change no feed, and then nothing is published.
        if state.feeds != feeds {
            state.feeds = feeds;
            self.settle(&mut state);
        }
    }

    /// What the table of 16 §7 says now, or the reason for its "Refused". Only the blocks of the
    /// whole platform keep an entry out here; `permits_on` adds those of its instrument.
    pub fn permits(&self, action: Action) -> Result<(), Reason> {
        permits::judge(action, &self.settled())
    }

    /// The same for an action on this contract.
    pub fn permits_on(&self, action: Action, contract: &ContractId) -> Result<(), Reason> {
        let on = InstrumentId::from(contract.underlying());
        permits::judge_on(action, Some(on), &self.settled())
    }
}

impl State {
    pub fn safety_state(&self) -> SafetyState {
        if !self.effective().halts.is_empty() {
            SafetyState::Halted
        } else if self.blocks().is_empty() && self.scoped().next().is_none() {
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
        self.stopping().into_iter().chain(others).collect()
    }

    /// Why no new entry is taken on each instrument whose feed is STALE or DOWN.
    pub fn scoped(&self) -> impl Iterator<Item = (InstrumentId, Reason)> {
        let stale = [FeedQuality::Stale, FeedQuality::Down];
        let feeds = TRADED.into_iter().zip(self.feeds.0);
        let feeds = feeds.filter(move |(_, feed)| stale.contains(feed));
        feeds.map(|(instrument, feed)| {
            let evidence = [
                ("instrument", text(&instrument.to_string())),
                ("feed", text(&feed.to_string())),
            ];
            (instrument, Reason::new(ReasonCode::FeedStale, evidence))
        })
    }

    pub fn safety(&self, registry: &Registry) -> Safety {
        let platform = self.blocks().into_iter();
        let platform = platform.map(|reason| (SafetyScope::Platform, reason));
        let scoped = self.scoped();
        let scoped = scoped.map(|(of, reason)| (SafetyScope::Instrument(Text(of)), reason));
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
