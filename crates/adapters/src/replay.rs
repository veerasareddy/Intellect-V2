//! `Replay`: a recorded or an invented day, played through the port of a live feed (33 §3).
//!
//! It never waits and reads no clock of the machine. It sets the virtual clock instead: to the time
//! of each message, or on by the time that the engine would have waited. So whoever drives the engine
//! has one loop for a live feed and for a replay. How fast a day goes by is what the driver sleeps
//! between two calls, and a step is a call without a limit.

mod given;
pub mod text;

use crate::feed::{FeedError, MarketFeed, Next};
use given::{Given, value_of};
use intellect_core::contract::ContractId;
use intellect_core::market_types::{
    BarSeries, FeedCapabilities, FeedEpoch, FeedEvent, FeedMessage, HistoryRequest, SeriesKey,
    SideChange,
};
use intellect_core::scope::UnderlyingId;
use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
use std::collections::{HashMap, HashSet, VecDeque};
use std::mem;
use std::sync::Arc;
use std::time::Duration;

#[cfg(test)]
mod invented;
#[cfg(test)]
mod tests;

/// One day as a feed. It gives every message of the day at its place, whatever is subscribed.
pub struct Replay {
    declared: FeedCapabilities,
    /// The messages that are still to come, each with the moment at which it is given.
    coming: VecDeque<(TsNs, FeedMessage)>,
    /// Every series of which the day has something.
    known: HashSet<SeriesKey>,
    /// How many complete sets and failures of each series are still to come.
    sets_coming: HashMap<BarSeries, usize>,
    clock: Arc<VirtualClock>,
    given: Given,
    epoch: FeedEpoch,
    /// The contracts that were listed last. A gap takes them away.
    chains: HashMap<UnderlyingId, Vec<ContractId>>,
    /// The requests for history that wait, in the order in which they came.
    open: Vec<HistoryRequest>,
    /// What does not stand in the day. It is given before the next message of the day.
    answers: VecDeque<FeedEvent>,
}

impl Replay {
    /// Begins a day with its messages in the order of their places. The clock is set to the first
    /// one. `stale_after` is `market.feed_stale_s` (18).
    pub fn new(
        declared: FeedCapabilities,
        messages: Vec<FeedMessage>,
        clock: Arc<VirtualClock>,
        stale_after: Duration,
    ) -> Self {
        let moments = moments(&messages);
        if let Some(first) = moments.first() {
            clock.set(*first, clock.mono_ns());
        }
        let mut known = HashSet::new();
        let mut sets_coming = HashMap::new();
        for FeedMessage { event, .. } in &messages {
            if let FeedEvent::Bars { series, .. } | FeedEvent::HistoryFailed { series, .. } = event
            {
                known.insert(series.key.clone());
            }
            known.extend(value_of(event));
            if let Some((request, _)) = end_of_request(event) {
                *sets_coming.entry(request.series).or_default() += 1;
            }
        }
        Self {
            declared,
            coming: moments.into_iter().zip(messages).collect(),
            known,
            sets_coming,
            clock,
            given: Given::new(stale_after),
            epoch: FeedEpoch(0),
            chains: HashMap::new(),
            open: Vec::new(),
            answers: VecDeque::new(),
        }
    }

    fn knows(&self, key: &SeriesKey) -> Result<(), FeedError> {
        if self.known.contains(key) {
            Ok(())
        } else {
            Err(FeedError::UnknownSeries(key.clone()))
        }
    }

    /// Keeps what a message changes for the answers to come.
    fn take(&mut self, message: &FeedMessage, now: TsNs) {
        self.given.take(message, now.0);
        // The state after a gap has values of an earlier epoch.
        self.epoch = self.epoch.max(message.epoch);
        match &message.event {
            FeedEvent::Gap => self.chains.clear(),
            FeedEvent::Chain {
                underlying,
                contracts,
            } => {
                self.chains.insert(*underlying, contracts.clone());
            }
            event => {
                if let Some((request, problem)) = end_of_request(event) {
                    self.set_came(&request, problem);
                }
            }
        }
        self.answer();
    }

    /// The recorded engine got an answer. One that asked for the same span has it with this message.
    fn set_came(&mut self, answered: &HistoryRequest, problem: Option<&str>) {
        if let Some(coming) = self.sets_coming.get_mut(&answered.series) {
            *coming = coming.saturating_sub(1);
        }
        self.open.retain(|request| request != answered);
        if let Some(problem) = problem {
            let of_series = |request: &mut HistoryRequest| request.series == answered.series;
            for request in self.open.extract_if(.., of_series) {
                self.answers.push_back(failure(request, problem));
            }
        }
    }

    /// Answers every request that waits and need not wait any longer. An answer has no bars: those of
    /// the day came at their places, and the engine builds the others from the messages.
    fn answer(&mut self) {
        for request in mem::take(&mut self.open) {
            let coming = self.sets_coming.get(&request.series);
            if self.given.covers(&request) {
                let HistoryRequest { series, from, to } = request;
                self.answers.push_back(FeedEvent::Bars {
                    series,
                    from,
                    to,
                    bars: Vec::new(),
                    complete: true,
                });
            } else if coming.is_some_and(|coming| *coming > 0) {
                self.open.push(request);
            } else {
                let problem = "the recording has no bars for all of this time";
                self.answers.push_back(failure(request, problem));
            }
        }
    }
}

impl MarketFeed for Replay {
    fn capabilities(&self) -> &FeedCapabilities {
        &self.declared
    }

    /// Every series of the day comes anyway, so this only says whether the day has it.
    fn subscribe(&mut self, keys: &[SeriesKey]) -> Result<(), FeedError> {
        keys.iter().try_for_each(|key| self.knows(key))
    }

    fn unsubscribe(&mut self, _keys: &[SeriesKey]) {}

    fn request_chain(&mut self, underlying: UnderlyingId) -> Result<(), FeedError> {
        let lists = |(_, message): &(TsNs, FeedMessage)| match &message.event {
            FeedEvent::Chain { underlying: of, .. } => *of == underlying,
            _ => false,
        };
        if let Some(contracts) = self.chains.get(&underlying).cloned() {
            self.answers.push_back(FeedEvent::Chain {
                underlying,
                contracts,
            });
            Ok(())
        } else if self.coming.iter().any(lists) {
            Ok(())
        } else {
            let key = SeriesKey::Instrument(underlying.into());
            Err(FeedError::UnknownSeries(key))
        }
    }

    fn request_history(&mut self, request: HistoryRequest) -> Result<(), FeedError> {
        let BarSeries {
            key,
            basis,
            provider,
            ..
        } = &request.series;
        let has_basis =
            matches!(key, SeriesKey::Instrument(_)) || self.declared.history.contains(basis);
        if *provider != self.declared.provider || !has_basis {
            return Err(FeedError::Unsupported);
        }
        self.knows(key)?;
        self.given.goes_on(self.clock.ts_ns().0);
        self.open.push(request);
        self.answer();
        Ok(())
    }

    fn next(&mut self, longest: Duration) -> Next {
        let (now, mono) = (self.clock.ts_ns(), self.clock.mono_ns());
        if let Some(event) = self.answers.pop_front() {
            return Next::Message(FeedMessage {
                recv_ts: now,
                epoch: self.epoch,
                seq: None,
                event,
            });
        }
        let Some((moment, _)) = self.coming.front() else {
            return Next::Ended;
        };
        // After the wall clock was set back the other one goes on from where it stood.
        let wait = moment.0.saturating_sub(now.0).max(0);
        let longest = i64::try_from(longest.as_nanos()).unwrap_or(i64::MAX);
        if wait > longest {
            let now = TsNs(now.0.saturating_add(longest));
            let mono = MonoNs(mono.0.saturating_add(longest));
            self.clock.set(now, mono);
            return Next::Nothing;
        }
        let Some((moment, message)) = self.coming.pop_front() else {
            return Next::Ended;
        };
        let mono = MonoNs(mono.0.saturating_add(wait));
        self.clock.set(moment, mono);
        self.take(&message, moment);
        Next::Message(message)
    }
}

/// The request that a message ends, with the problem when it failed. `None`: it ends none.
fn end_of_request(event: &FeedEvent) -> Option<(HistoryRequest, Option<&str>)> {
    let (series, from, to, problem) = match event {
        FeedEvent::Bars {
            series,
            from,
            to,
            complete: true,
            ..
        } => (series, from, to, None),
        FeedEvent::HistoryFailed {
            series,
            from,
            to,
            problem,
        } => (series, from, to, Some(problem.as_str())),
        _ => return None,
    };
    let request = HistoryRequest {
        series: series.clone(),
        from: *from,
        to: *to,
    };
    Some((request, problem))
}

fn failure(request: HistoryRequest, problem: &str) -> FeedEvent {
    let HistoryRequest { series, from, to } = request;
    FeedEvent::HistoryFailed {
        series,
        from,
        to,
        problem: problem.to_owned(),
    }
}

/// When the engine had each message: when it was received. A whole state is the exception. It was
/// written at one moment and its values came before it (10 §9), so all of it is given at once, with
/// the first message after it.
fn moments(messages: &[FeedMessage]) -> Vec<TsNs> {
    let mut moments = Vec::with_capacity(messages.len());
    let mut rest = messages;
    while !rest.is_empty() {
        let mut told = HashSet::new();
        let ends = |message: &FeedMessage| {
            let mut parts = parts_of_state(&message.event)
                .into_iter()
                .flatten()
                .peekable();
            parts.peek().is_none() || parts.any(|part| !told.insert(part))
        };
        let state = rest.iter().position(ends).unwrap_or(rest.len());
        let (state, after) = rest.split_at(state);
        let times = state.iter().chain(after.first()).map(|it| it.recv_ts.0);
        let written = TsNs(times.max().unwrap_or_default());
        moments.extend(state.iter().map(|_| written));
        let gap = after.iter().position(|it| it.event == FeedEvent::Gap);
        let (live, next) = after.split_at(gap.map_or(after.len(), |gap| gap + 1));
        moments.extend(live.iter().map(|it| it.recv_ts));
        rest = next;
    }
    moments
}

/// One thing that the engine holds, and that a whole state tells once.
#[derive(PartialEq, Eq, Hash)]
enum Part {
    Connection,
    Chain(UnderlyingId),
    Bid(SeriesKey),
    Ask(SeriesKey),
    Last(SeriesKey),
    Greeks(ContractId),
    OpenInterest(ContractId),
}

/// What a message tells, if it can belong to a whole state. The bars that follow a state do not.
fn parts_of_state(event: &FeedEvent) -> [Option<Part>; 2] {
    let one = |part| [Some(part), None];
    match event {
        FeedEvent::Connected | FeedEvent::Disconnected => one(Part::Connection),
        FeedEvent::Chain { underlying, .. } => one(Part::Chain(*underlying)),
        FeedEvent::Quote { key, bid, ask } => {
            let told = |side: &SideChange| *side != SideChange::Unchanged;
            let bid = told(bid).then(|| Part::Bid(key.clone()));
            let ask = told(ask).then(|| Part::Ask(key.clone()));
            [bid, ask]
        }
        FeedEvent::Last { key, .. } => one(Part::Last(key.clone())),
        FeedEvent::Greeks { contract, .. } => one(Part::Greeks(contract.clone())),
        FeedEvent::OpenInterest { contract, .. } => one(Part::OpenInterest(contract.clone())),
        FeedEvent::Alive
        | FeedEvent::Gap
        | FeedEvent::Bars { .. }
        | FeedEvent::HistoryFailed { .. } => [None, None],
    }
}
