//! What a start does between the open journal and the first step of the trading core (04 §6): it
//! looks how the run before has ended, releases what an order that was never sent still holds, and
//! reads the account back with everything that its open trades exit by. The connection, the
//! comparison and the sweep are the core's, and `ModeController::start_has_finished` says when they
//! are over. A start that fails is in `failed`.

pub(crate) mod failed;

use crate::config_authority::InForce;
use crate::config_authority::stored::settings_of;
use crate::definitions::Definitions;
use crate::mode_controller::ModeController;
use crate::trading_core::{self, Returning, Venue};
use api::types::studio::StrategyBody;
use intellect_core::contract::{ContractId, OptionSeries};
use intellect_core::event::{
    Event, LinkedId, ModeChanged, Record, RiskReservationReleased, Stream,
};
use intellect_core::id::{EventId, IdError, IdSource, IdempotencyKey, OrderId, RandomIds};
use intellect_core::reason::Reason;
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::signal_types::StrategyRef;
use intellect_core::time::{Clock, TsNs};
use intellect_core::trading_types::{NativeId, TradeSource};
use market::registry::Registry;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use std::vec;
use storage::boot::log::SetAside;
use storage::journal::{JournalError, JournalWriter};
use storage::read::{ReadError, Reader};
use trading::account::{Account, Lent, RestoreError, Restored};
use trading::alert_policy::UNPLANNED_STOP;

/// How many records of a stream are in memory at a time.
const PART: u32 = 1_000;

/// A venue with the one account that trades there. No build of M1 links one by itself: that comes
/// with the first adapter of a broker (M2).
pub struct Linked {
    pub venue: Box<dyn Venue>,
    pub venue_id: VenueId,
    /// Whose fees the simulator charges.
    pub stands_for: VenueId,
    pub account: AccountRef,
    /// The simulator that Dry Run uses in the place of the account (30 §3).
    pub capital: Option<AccountRef>,
}

/// Why an account could not be read back.
#[derive(Debug)]
pub enum BootError {
    NotRead(ReadError),
    /// The records of this account do not follow from each other.
    NotRestored(AccountRef, RestoreError),
    /// A reservation could not be released.
    NotRecorded(JournalError),
    Id(IdError),
}

impl fmt::Display for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRead(error) => error.fmt(f),
            Self::NotRestored(account, error) => {
                write!(f, "the records of {account} cannot be followed: {error}")
            }
            Self::NotRecorded(error) => error.fmt(f),
            Self::Id(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BootError {}

/// How the run before this one has ended.
pub(crate) struct Before {
    /// The `seq` of its last record, 0 for a new journal.
    pub(crate) found: u64,
    pub(crate) last: Option<EventId>,
    /// The time of that record, when it is not the mark of a planned stop (10 §2) and no start has
    /// recorded the finding yet.
    pub(crate) cut_off: Option<TsNs>,
}

/// `durable` is the newest record. Behind those of the run there can be starts that failed, each
/// with its latch behind what it had written. Such a start is no run: it has decided nothing.
pub(crate) fn before(reader: &Reader, durable: u64) -> Result<Before, ReadError> {
    let mut found = durable;
    // What was the last record when a start began that failed.
    let mut began_behind: Option<LinkedId> = None;
    let mut is_recorded = false;
    while found > 0 {
        let Some(last) = reader.newest_records(found, 1)?.pop() else {
            break;
        };
        let is_of_the_run = began_behind.is_none_or(|it| it == last.event_id.into());
        if !is_of_the_run {
            is_recorded |= matches!(
                last.event,
                Event::ModeChanged(ModeChanged::UnplannedStopFound { .. })
            );
        } else if failed::is_latch_of_a_start(&last) {
            began_behind = last.causation_id;
        } else {
            let is_mark = matches!(
                last.event,
                Event::ModeChanged(ModeChanged::PlannedStop { .. })
            );
            return Ok(Before {
                found,
                last: Some(last.event_id),
                cut_off: (!is_mark && !is_recorded).then_some(last.ts_ns),
            });
        }
        found -= 1;
    }
    Ok(Before {
        found,
        last: None,
        cut_off: None,
    })
}

/// The first records of its own that a start journals (04 §6, step 1.5): that the run before was
/// cut off at the time of its last record, then `ModeChanged(LOG_SET_ASIDE)` once for each log that
/// was put aside and that no record names yet, and once when the log of this start could not be
/// put aside (10 §4, ADR-0056). `durable` is the newest record before this start.
pub(crate) fn findings(
    reader: &Reader,
    durable: u64,
    cut_off: Option<TsNs>,
    aside: SetAside,
) -> Result<Vec<(IdempotencyKey, Event)>, ReadError> {
    let mut found = Vec::new();
    if let Some(last_record) = cut_off {
        tracing::warn!("the run before this one was cut off");
        let key = IdempotencyKey::of(format!("UNPLANNED STOP {durable}").as_bytes());
        found.push((key, ModeChanged::UnplannedStopFound { last_record }));
    }
    let mut files: BTreeSet<_> = aside.files.into_iter().collect();
    for record in reader.mode_changes()? {
        if let Event::ModeChanged(ModeChanged::LogSetAside { file: Some(file) }) = record.event {
            files.remove(&file);
        }
    }
    for file in files {
        tracing::error!("the log of the database was put aside as {file}");
        let key = IdempotencyKey::of(format!("LOG SET ASIDE {file}").as_bytes());
        found.push((key, ModeChanged::LogSetAside { file: Some(file) }));
    }
    if let Some(error) = aside.not_kept {
        tracing::error!("the log of the database could not be put aside: {error}");
        let key = IdempotencyKey::of(format!("LOG NOT SET ASIDE {durable}").as_bytes());
        found.push((key, ModeChanged::LogSetAside { file: None }));
    }
    let found = found
        .into_iter()
        .map(|(key, it)| (key, Event::ModeChanged(it)));
    Ok(found.collect())
}
/// An unplanned stop that the owner was not told of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Untold {
    /// The record of the finding.
    pub(crate) found: EventId,
    pub(crate) at: TsNs,
    pub(crate) last_record: TsNs,
}

/// The earliest one: a run that was cut off before it could tell leaves it to the next (10 §2).
pub(crate) fn untold(reader: &Reader) -> Result<Option<Untold>, ReadError> {
    let told = reader.last_raised(UNPLANNED_STOP)?;
    let changes = reader.mode_changes()?.into_iter();
    let mut found = changes.filter_map(|record| match record.event {
        Event::ModeChanged(ModeChanged::UnplannedStopFound { last_record }) => Some(Untold {
            found: record.event_id,
            at: record.ts_ns,
            last_record,
        }),
        _ => None,
    });
    Ok(found.find(|it| told.is_none_or(|told| it.at.0 > told.0)))
}

/// The records of one account in their order, read in parts. The first error ends them.
struct InParts<'a> {
    reader: &'a Reader,
    stream: Stream,
    /// The `seq` of the last one that was read.
    last: u64,
    part: vec::IntoIter<(u64, Record)>,
    error: Option<ReadError>,
}

impl<'a> InParts<'a> {
    fn of(reader: &'a Reader, account: &AccountRef) -> Self {
        Self {
            reader,
            stream: Stream::Account(account.clone()),
            last: 0,
            part: Vec::new().into_iter(),
            error: None,
        }
    }

    fn ended(self) -> Result<(), BootError> {
        self.error
            .map_or(Ok(()), |error| Err(BootError::NotRead(error)))
    }
}

impl Iterator for InParts<'_> {
    type Item = Record;

    fn next(&mut self) -> Option<Record> {
        if self.part.len() == 0 && self.error.is_none() {
            match self.reader.stream_after(&self.stream, self.last, PART) {
                Ok(part) => self.part = part.into_iter(),
                Err(error) => self.error = Some(error),
            }
        }
        let (seq, record) = self.part.next()?;
        self.last = seq;
        Some(record)
    }
}

/// What the trading core needs of the records beside the account itself.
#[derive(Default)]
struct Seen {
    /// The versions of the settings under which a trade was entered. A late fill can open one again
    /// that has ended, so all of them count.
    versions: BTreeSet<u64>,
    strategies: Vec<StrategyRef>,
    /// The highest number of an order.
    last_number: Option<(u64, NativeId)>,
    /// The orders that were refused before they left and still hold their reservation.
    held: BTreeMap<OrderId, Option<LinkedId>>,
}

impl Seen {
    fn sees(&mut self, record: &Record) {
        match &record.event {
            Event::TradePlanned(planned) => {
                self.versions.insert(planned.config_version);
                if let TradeSource::Strategy { strategy, .. } = &planned.source
                    && !self.strategies.contains(strategy)
                {
                    self.strategies.push(strategy.clone());
                }
            }
            Event::OrderCreated(created) => {
                let native = created.identity.native_order_id.as_ref();
                let number = native.and_then(|id| Some((id.to_string().parse().ok()?, id)));
                if let Some((number, id)) = number
                    && self
                        .last_number
                        .as_ref()
                        .is_none_or(|(last, _)| *last < number)
                {
                    self.last_number = Some((number, id.clone()));
                }
            }
            Event::OrderNotSent(refused) => {
                self.held.insert(refused.order_id, record.correlation_id);
            }
            Event::RiskReservationReleased(released) => {
                self.held.remove(&released.order_id);
            }
            _ => {}
        }
    }
}

/// What a start reads and writes with.
pub(crate) struct Around<'a> {
    pub(crate) reader: &'a Reader,
    pub(crate) journal: &'a Arc<JournalWriter>,
    pub(crate) clock: &'a Arc<dyn Clock>,
}

impl Around<'_> {
    /// Reads every account once, and releases what no order holds any more (10 §2): the emergency
    /// log has the refusal of an order and not the release of its reservation, which would block
    /// entries for no reason that anybody sees. Returns once that is durable.
    fn look(&self, ids: &mut dyn IdSource) -> Result<BTreeMap<String, Seen>, BootError> {
        let mut all = BTreeMap::new();
        for account in self.reader.accounts().map_err(BootError::NotRead)? {
            let mut seen = Seen::default();
            let mut records = InParts::of(self.reader, &account);
            records.by_ref().for_each(|record| seen.sees(&record));
            records.ended()?;
            self.release(&account, &seen, ids)?;
            all.insert(account.full_text(), seen);
        }
        Ok(all)
    }

    fn release(
        &self,
        account: &AccountRef,
        seen: &Seen,
        ids: &mut dyn IdSource,
    ) -> Result<(), BootError> {
        let ts_ns = self.clock.ts_ns();
        let mut records = Vec::new();
        for (order_id, trade) in &seen.held {
            let order_id = *order_id;
            tracing::warn!("{order_id:?} was never sent, and what it still held is released");
            let event_id = EventId::draw(ids, ts_ns).map_err(BootError::Id)?;
            records.push(Record {
                event_id,
                stream: Stream::Account(account.clone()),
                ts_ns,
                mono_ns: self.clock.mono_ns(),
                causation_id: None,
                correlation_id: *trade,
                idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
                event: Event::RiskReservationReleased(RiskReservationReleased { order_id }),
            });
        }
        let handed = self.journal.hand_over(records);
        let durable = handed.and_then(|seqs| self.journal.wait_durable(seqs.end.saturating_sub(1)));
        durable.map_err(BootError::NotRecorded)
    }

    /// Steps 2 and 3 of 04 §6 for the linked account: what the trading core begins with. Without a
    /// link it only releases, and nothing is loaded.
    pub(crate) fn restores(
        &self,
        linked: Option<Linked>,
        own: &Definitions,
        modes: &ModeController,
        in_force: InForce,
        registry: Registry,
    ) -> Result<Option<trading_core::Parts>, BootError> {
        // Its own source: nobody else ever waits for it.
        let mut ids = RandomIds;
        let mut seen = self.look(&mut ids)?;
        let Some(linked) = linked else {
            return Ok(None);
        };
        let account = linked.account;
        let seen = seen.remove(&account.full_text()).unwrap_or_default();
        let versions = self.reader.journaled_versions();
        let versions = versions.map_err(BootError::NotRead)?;
        let settings = seen.versions.iter();
        // One that is missing is said by the core, which goes on with the shipped values.
        let settings = settings.filter_map(|it| Some((*it, settings_of(*it, &versions)?)));
        let settings = settings.collect();
        let body = |strategy: &StrategyRef| body_of(own, strategy);
        let holds = |it: &StrategyRef| body(it)?.hold_to_cash_settlement;
        let holding = seen.strategies.iter().filter(|it| holds(it) == Some(true));
        let holding = holding.cloned().collect();
        let restored = self.account(&account, &registry, &|strategy| {
            let seconds = body(strategy)?.order_timeout_s?;
            Some(Duration::from_secs(seconds.try_into().ok()?))
        })?;
        // The account buys nothing more in that contract, and Health tells the owner (10 §4). It is
        // no halt: the journal keeps the difference, so every later start would halt for it again.
        for difference in restored.differences() {
            tracing::error!("this build works out something else than a record: {difference:?}");
        }
        let capital = linked.capital;
        Ok(Some(trading_core::Parts {
            clock: Arc::clone(self.clock),
            ids: Box::new(ids),
            journal: Arc::clone(self.journal),
            modes: modes.clone(),
            in_force,
            registry,
            venue: linked.venue,
            venue_id: linked.venue_id,
            stands_for: linked.stands_for,
            // An account without a record comes back with nothing.
            seats: Vec::new(),
            returning: vec![Returning { restored, capital }],
            settings,
            holding,
            last_recorded: seen.last_number.map(|(_, id)| id),
            agrees: HashSet::new(),
            plan: Arc::clone(own.plan()),
        }))
    }

    fn account(
        &self,
        account: &AccountRef,
        registry: &Registry,
        entry_timeout: &dyn Fn(&StrategyRef) -> Option<Duration>,
    ) -> Result<Restored, BootError> {
        let lent = Lent {
            series: &|id, version| series(registry, id, version),
            entry_timeout,
        };
        let mut records = InParts::of(self.reader, account);
        let restored = Account::restored(account.clone(), records.by_ref(), &lent);
        // What could not be read is the reason when the rest does not fit.
        records.ended()?;
        restored.map_err(|error| BootError::NotRestored(account.clone(), error))
    }
}

fn series(
    registry: &Registry,
    id: &ContractId,
    version: NonZeroU32,
) -> Result<OptionSeries, Reason> {
    let series = registry.series_version(id.underlying(), id.class(), id.expiry(), version);
    series.map_err(|refusal| refusal.reason())
}

/// The body of this version, whichever is in force now.
fn body_of(own: &Definitions, strategy: &StrategyRef) -> Option<StrategyBody> {
    let one = own.registry().get(&strategy.id.to_string())?;
    let saved = one.version(Some(strategy.version))?;
    serde_json::from_str(&saved.body).ok()
}
