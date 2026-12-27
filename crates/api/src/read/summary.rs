//! The statistics of the single-leg trades that have ended, and the curve of their results (28 §5,
//! 19 §4). Every one of them on any page is worked out here, from the trades of one query.
//!
//! All sums are exact, and each figure is rounded once, when it is shown.

#[cfg(test)]
mod tests;

use crate::read::trades::{
    Around, Rows, TradesError, counted, exit_mark, percent, result_of, rounded, shown, side_of,
};
use crate::types::identity::Id;
use crate::types::studio::EvaluatedDefinition;
use crate::types::text::{Masked, Text, Word};
use crate::types::trading::{
    BlockedReason, BlockedSignals, BrokerExecution, DefinitionStats, EntryTimes, ExecutionQuality,
    GroupFigures, Growth, GrowthCurve, GrowthPoint, HalfHour, Slippage, Statistics, StatsSummary,
    TradeShare, VixBucketStats, VixStats, WinsAndLosses,
};
use intellect_core::calendar::{ClockTime, ZoneName};
use intellect_core::config::VixBucket;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, OrderRole};
use intellect_core::event::ReceiptIssued;
use intellect_core::num::{Carried, CurrencyCode, Money, Pct, Reading, fraction};
use intellect_core::time::TsNs;
use intellect_core::trading_types::ReceiptStatus;
use std::collections::BTreeMap;
use storage::read::trading::{Moment, ReasonRow, TradeRow};

type Result<T> = std::result::Result<T, TradesError>;

/// How many of the last trades have an expectancy of their own.
const LAST: usize = 20;

const HALF_HOUR: u16 = 30;

/// The trades with a receipt, and what belongs to them.
#[derive(Debug, Default)]
pub struct Ended {
    rows: Rows,
    /// From this time on. `None`: all of them.
    since: Option<TsNs>,
    blocked: Vec<(ReasonRow, u32)>,
    zones: BTreeMap<(String, u32), ZoneName>,
}

/// A trade that is counted.
#[derive(Clone, Copy)]
struct Counted<'a> {
    row: &'a TradeRow,
    receipt: &'a ReceiptIssued,
    closed: TsNs,
}

impl Counted<'_> {
    fn net(&self) -> i128 {
        self.receipt.figures.net.micros()
    }
}

impl Ended {
    /// For the statistics of one book.
    pub fn of_book(moment: &Moment<'_>, book: Book, since: Option<TsNs>) -> Result<Self> {
        Ok(Self {
            rows: Rows::of_ended(moment, moment.ended(Some(book), since)?)?,
            since,
            blocked: moment.blocked(book, since)?,
            zones: moment.time_zones()?,
        })
    }

    /// For the curves.
    pub fn of_all(moment: &Moment<'_>) -> Result<Self> {
        Ok(Self {
            rows: Rows::of_ended(moment, moment.ended(None, None)?)?,
            ..Self::default()
        })
    }

    /// Those whose receipt is final, in whatever revision, in the order in which they ended.
    fn counted(&self) -> impl Iterator<Item = Counted<'_>> {
        self.rows.trades().iter().filter_map(|row| {
            let receipt = counted(row)?;
            let is_final = receipt.status != ReceiptStatus::Provisional;
            is_final.then_some(Counted {
                row,
                receipt,
                closed: row.closed?,
            })
        })
    }

    fn provisional(&self) -> usize {
        let trades = self.rows.trades().iter();
        let waits = trades.filter_map(|row| row.receipt.as_ref());
        let waits = waits.filter(|it| it.status == ReceiptStatus::Provisional);
        let is_in = |it: &&ReceiptIssued| {
            let ended = it.figures.last_exit_ts.0;
            self.since.is_none_or(|since| ended >= since.0)
        };
        waits.filter(is_in).count()
    }

    /// The answer to `portfolio.growth`. An account without such a trade has no curve.
    pub fn growth(&self, around: &dyn Around) -> Growth {
        let real = self.counted().filter(|it| it.row.book != Book::Dry);
        let key = |it: &Counted<'_>| (it.row.account.clone(), it.receipt.figures.net.currency());
        let mut curves = grouped(real, key);
        curves.sort_by_key(|((account, currency), _)| (account.full_text(), currency.to_string()));
        let curves = curves
            .into_iter()
            .map(|((account, currency), trades)| GrowthCurve {
                account: Masked(account),
                currency: Text(currency),
                points: curve(&trades, currency, around),
            });
        Growth {
            curves: curves.collect(),
        }
    }

    /// The answer to `stats.single`.
    pub fn statistics(&self, around: &dyn Around) -> Statistics {
        let all: Vec<_> = self.counted().collect();
        let currency = all.first().map(|it| it.receipt.figures.net.currency());
        let currency = currency.unwrap_or(CurrencyCode::Usd);
        let is_alike = |it: &Counted<'_>| it.receipt.figures.net.currency() == currency;
        let (trades, others): (Vec<_>, Vec<_>) = all.into_iter().partition(is_alike);
        let of = Of {
            ended: self,
            currency,
            around,
        };
        Statistics {
            provisional: count(self.provisional()),
            other_currency: count(others.len()),
            summary: of.summary(&trades),
            curve: curve(&trades, currency, around),
            strategies: of.definitions(&trades, |row| {
                let strategy = row.strategy.as_ref();
                strategy.map(|it| (it.id.to_string(), it.version))
            }),
            scanners: of.definitions(&trades, |row| {
                let scanner = row.scanner.as_ref();
                scanner.map(|it| (it.id.to_string(), it.version))
            }),
            results: of.shares(&trades, |it| result_of(it.row)),
            exits: of.shares(&trades, |it| {
                let id = it.row.trade_id;
                let (executions, orders) = (self.rows.executions_of(id), self.rows.orders_of(id));
                Some(exit_mark(executions, orders).map(Word))
            }),
            // Shares that were delivered are neither a call nor a put.
            sides: of.shares(&trades, |it| side_of(it.row)),
            entry_times: of.entry_times(&trades),
            vix: of.vix(&trades),
            blocked: self.blocked(),
            execution: ExecutionQuality {
                brokers: of.brokers(&trades),
                // No record says when the venue had taken the sell.
                fill_to_protection: None,
            },
        }
    }

    fn blocked(&self) -> BlockedSignals {
        let total: u32 = self.blocked.iter().map(|(_, signals)| signals).sum();
        let reasons = self.blocked.iter().filter_map(|(reason, signals)| {
            Some(BlockedReason {
                reason: shown(reason),
                signals: *signals,
                share_pct: Text(percent((*signals).into(), total.into())?),
            })
        });
        BlockedSignals {
            total,
            reasons: reasons.collect(),
        }
    }
}

/// What a group of trades of one currency came to.
struct Of<'a> {
    ended: &'a Ended,
    currency: CurrencyCode,
    around: &'a dyn Around,
}

impl Of<'_> {
    fn money(&self, micros: i128) -> Money {
        Money::from_micros(micros, self.currency)
    }

    /// `None` of no trades.
    fn mean(&self, nets: &[i128]) -> Option<Money> {
        let sum = nets.iter().sum();
        rounded(sum, i128::from(count(nets.len()))).map(|mean| self.money(mean))
    }

    /// `None` of no trades.
    fn figures(&self, trades: &[Counted<'_>]) -> Option<GroupFigures> {
        let nets = nets(trades);
        let wins = nets.iter().filter(|net| **net > 0).count();
        Some(GroupFigures {
            trades: count(nets.len()),
            win_pct: Text(share(wins, nets.len())?),
            expectancy: self.mean(&nets)?.into(),
        })
    }

    fn averages(&self, trades: &[Counted<'_>]) -> WinsAndLosses {
        let (won, lost): (Vec<_>, Vec<_>) = nets(trades)
            .into_iter()
            .filter(|net| *net != 0)
            .partition(|net| *net > 0);
        let sum = |nets: &[i128]| nets.iter().sum::<i128>().abs();
        let number = |nets: &[i128]| i128::from(count(nets.len()));
        // The quotient of the two averages, without a rounding of either.
        let average = (sum(&won) * number(&lost), sum(&lost) * number(&won));
        WinsAndLosses {
            avg_win: self.mean(&won).map(Into::into),
            avg_loss: self.mean(&lost).map(Into::into),
            profit_factor: ratio(sum(&won), sum(&lost)).map(Text),
            risk_reward: ratio(average.0, average.1).map(Text),
        }
    }

    fn summary(&self, trades: &[Counted<'_>]) -> Option<StatsSummary> {
        let figures = self.figures(trades)?;
        let nets = nets(trades);
        let of = |sign: i128| nets.iter().filter(|net| net.signum() == sign).count();
        let holds = trades.iter();
        let holds = holds.map(|it| i128::from(it.receipt.figures.cycle_hold_s));
        let hold = rounded(holds.sum(), i128::from(count(nets.len())))?;
        let (mut total, mut peak, mut deepest) = (0, 0, 0);
        for net in &nets {
            total += net;
            peak = peak.max(total);
            deepest = deepest.max(peak - total);
        }
        Some(StatsSummary {
            figures,
            wins: count(of(1)),
            losses: count(of(-1)),
            flat: count(of(0)),
            net: self.money(total).into(),
            averages: self.averages(trades),
            best: self.money(*nets.iter().max()?).into(),
            worst: self.money(*nets.iter().min()?).into(),
            avg_hold_s: u64::try_from(hold).ok()?,
            win_streak: streak(&nets, 1),
            loss_streak: streak(&nets, -1),
            max_drawdown: self.money(deepest).into(),
            from_peak: self.money(peak - total).into(),
        })
    }

    /// By their names, and the trades without one last.
    fn definitions(
        &self,
        trades: &[Counted<'_>],
        of: impl Fn(&TradeRow) -> Option<(String, DefinitionVersion)>,
    ) -> Vec<DefinitionStats> {
        let groups = grouped(trades.iter().copied(), |it| of(it.row).map(|(id, _)| id));
        let rows = groups.into_iter().filter_map(|(id, trades)| {
            let versions = trades.iter().filter_map(|it| of(it.row));
            let newest = versions
                .map(|(_, version)| version)
                .max_by_key(|it| it.get());
            let names = self.ended.rows.names();
            let nets = nets(&trades);
            let last = nets.get(nets.len().saturating_sub(LAST)..)?;
            Some(DefinitionStats {
                definition: id
                    .zip(newest)
                    .map(|(id, version)| EvaluatedDefinition::named(id, version, names)),
                figures: self.figures(&trades)?,
                averages: self.averages(&trades),
                net: self.money(nets.iter().sum()).into(),
                last_20_expectancy: self.mean(last)?.into(),
            })
        });
        let mut rows: Vec<_> = rows.collect();
        rows.sort_by_key(|row| {
            let named = row.definition.as_ref();
            let named = named.map(|it| (it.name.clone(), it.id.clone()));
            (named.is_none(), named)
        });
        rows
    }

    /// The most frequent one first.
    fn shares<T: Clone + PartialEq>(
        &self,
        trades: &[Counted<'_>],
        of: impl Fn(&Counted<'_>) -> Option<T>,
    ) -> Vec<TradeShare<T>> {
        let known = trades.iter().filter(|it| of(it).is_some());
        let mut groups = grouped(known.copied(), &of);
        groups.sort_by_key(|(_, own)| std::cmp::Reverse(own.len()));
        let shares = groups.into_iter().filter_map(|(of, own)| {
            Some(TradeShare {
                of: of?,
                trades: count(own.len()),
                share_pct: Text(share(own.len(), trades.len())?),
                avg_net: self.mean(&nets(&own))?.into(),
            })
        });
        shares.collect()
    }

    /// A trade that no strategy opened is in the zone of the pages (REQ-UI-047).
    fn entry_times(&self, trades: &[Counted<'_>]) -> Vec<EntryTimes> {
        let mut zones: BTreeMap<String, BTreeMap<u16, Vec<Counted<'_>>>> = BTreeMap::new();
        for it in trades {
            let strategy = it.row.strategy.as_ref();
            let version = strategy.map(|it| (it.id.to_string(), it.version.get()));
            let zone = version.and_then(|version| self.ended.zones.get(&version));
            let zone = match zone {
                Some(zone) => zone.clone(),
                None => self.around.zone(),
            };
            let entered = it.row.opened.and_then(|at| self.around.clock(&zone, at));
            if let Some(entered) = entered {
                let from = entered.minutes() / HALF_HOUR * HALF_HOUR;
                let of_zone = zones.entry(zone.to_string()).or_default();
                of_zone.entry(from).or_default().push(*it);
            }
        }
        let zones = zones.into_iter().map(|(time_zone, half_hours)| EntryTimes {
            time_zone,
            half_hours: half_hours
                .into_iter()
                .filter_map(|(from, trades)| {
                    Some(HalfHour {
                        from: ClockTime::from_minutes(from).to_string(),
                        figures: self.figures(&trades)?,
                    })
                })
                .collect(),
        });
        zones.collect()
    }

    fn vix(&self, trades: &[Counted<'_>]) -> VixStats {
        use VixBucket::{From15To20, From20To25, From25, Under15};
        let of = |it: &Counted<'_>| it.row.vix_at_entry.map(VixBucket::of);
        let buckets = [Under15, From15To20, From20To25, From25].map(|bucket| {
            let own = trades.iter().filter(|it| of(it) == Some(bucket));
            VixBucketStats {
                bucket: Word(bucket),
                figures: self.figures(&own.copied().collect::<Vec<_>>()),
            }
        });
        VixStats {
            buckets: buckets.into(),
            without_reading: count(trades.iter().filter(|it| of(it).is_none()).count()),
        }
    }

    fn brokers(&self, trades: &[Counted<'_>]) -> Vec<BrokerExecution> {
        let mut groups = grouped(trades.iter().copied(), |it| it.row.account.venue());
        groups.sort_by_key(|(venue, _)| venue.to_string());
        let brokers = groups.into_iter().map(|(venue, trades)| BrokerExecution {
            venue: Word(venue),
            trades: count(trades.len()),
            slippage: self.slippage(&trades),
        });
        brokers.collect()
    }

    /// The mean over the entries, each in the steps of its own contract at its limit.
    fn slippage(&self, trades: &[Counted<'_>]) -> Option<Slippage> {
        let orders = trades.iter();
        let orders = orders.flat_map(|it| self.ended.rows.orders_of(it.row.trade_id));
        let mut entries = 0;
        // What was paid over the limits, by the step.
        let mut over: BTreeMap<i64, i128> = BTreeMap::new();
        for order in orders.filter(|it| it.role == OrderRole::Entry) {
            let Some((limit, paid)) = order.limit_px.zip(order.avg_px) else {
                continue;
            };
            let tick = self.around.tick(&order.contract, limit)?.micros();
            *over.entry(tick).or_default() +=
                i128::from(paid.micros()) - i128::from(limit.micros());
            entries += 1;
        }
        // One divisor for all steps, so that nothing is rounded before the end.
        let all: i128 = over.keys().map(|tick| i128::from(*tick)).product();
        let parts = over.iter().map(|(tick, over)| {
            let share = all.checked_div(i128::from(*tick))?;
            over.checked_mul(share)
        });
        let over = parts.sum::<Option<i128>>()?;
        Some(Slippage {
            entries,
            avg_ticks: Text(ratio(over, all.checked_mul(entries.into())?)?),
        })
    }
}

/// The running sum of the net results.
fn curve(trades: &[Counted<'_>], currency: CurrencyCode, around: &dyn Around) -> Vec<GrowthPoint> {
    let mut total = 0;
    let points = trades.iter().map(|it| {
        total += it.net();
        GrowthPoint {
            trade_id: Id(it.row.trade_id),
            closed_ts_ns: it.closed,
            closed: around.time(it.closed),
            total: Money::from_micros(total, currency).amount_text(),
        }
    });
    points.collect()
}

/// The groups in the order of their first trades, and each in that of its trades.
fn grouped<'a, K: PartialEq>(
    trades: impl Iterator<Item = Counted<'a>>,
    key: impl Fn(&Counted<'a>) -> K,
) -> Vec<(K, Vec<Counted<'a>>)> {
    let mut groups: Vec<(K, Vec<_>)> = Vec::new();
    for it in trades {
        let key = key(&it);
        match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, own)) => own.push(it),
            None => groups.push((key, vec![it])),
        }
    }
    groups
}

fn nets(trades: &[Counted<'_>]) -> Vec<i128> {
    trades.iter().map(Counted::net).collect()
}

/// The most results of this sign one after the other.
fn streak(nets: &[i128], sign: i128) -> u32 {
    let runs = nets.chunk_by(|a, b| a.signum() == b.signum());
    let own = runs.filter(|run| run.first().is_some_and(|net| net.signum() == sign));
    count(own.map(<[_]>::len).max().unwrap_or(0))
}

fn share(part: usize, whole: usize) -> Option<Pct> {
    percent(count(part).into(), count(whole).into())
}

/// `None` when there is nothing to divide by.
fn ratio(part: i128, whole: i128) -> Option<Reading> {
    let part = part.checked_mul(Carried::SCALE)?;
    fraction(part, whole).ok()?.read().ok()
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}
