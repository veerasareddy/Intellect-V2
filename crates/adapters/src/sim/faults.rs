//! What goes wrong at the simulated broker, as a test orders it. Whatever a real venue can do to the
//! engine can be ordered here. The doors for it are there with the feature `faults-for-tests` only,
//! so in the product nothing ever goes wrong by this file.

use super::Refusal;
use intellect_core::id::OrderId;
use intellect_core::trading_types::{OrderReport, QuestionNo, VenueReport};

/// What is on its way to the venue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Place,
    Cancel,
    Replace,
    Question,
}

/// What becomes of one call.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fate {
    pub arrives: bool,
    /// The venue does what it was told, and says so.
    pub answered: bool,
    /// The connection on which it was sent still stands. On another one nobody asked for anything,
    /// so what comes of it there is a report of the stream.
    pub is_answer: bool,
    /// How much longer than usual it takes.
    pub late_ns: i64,
    pub refusal: Option<Refusal>,
}

impl Default for Fate {
    fn default() -> Self {
        Self {
            arrives: true,
            answered: true,
            is_answer: true,
            late_ns: 0,
            refusal: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Faults {
    fates: Vec<(Call, Fate)>,
    pub sign_in_refused: bool,
    /// The reports that wait for the heartbeat to come back. `None` while it is there.
    pub waiting: Option<Vec<VenueReport>>,
    /// The fees that come later than their executions. `None` while they come with them.
    pub late_fees: Option<Vec<VenueReport>>,
    /// The reports of orders that come later. `None` while they come at once.
    pub late_orders: Option<Vec<VenueReport>>,
    /// Every report of an order that was made, so that one can come again.
    #[cfg(any(test, feature = "faults-for-tests"))]
    order_reports: Vec<(OrderId, OrderReport)>,
    /// Every answer with the number of its question, for the same.
    #[cfg(any(test, feature = "faults-for-tests"))]
    answers: Vec<(QuestionNo, VenueReport)>,
    pub executions_withheld: bool,
    pub quantities_withheld: bool,
    pub ids_withheld: bool,
}

impl Faults {
    pub fn next(&mut self, call: Call) -> Fate {
        let next = self.fates.iter().position(|(which, _)| *which == call);
        next.map_or_else(Fate::default, |next| self.fates.remove(next).1)
    }

    /// Those that a report has to wait with, if it is held back.
    pub fn held_back(&mut self, report: &VenueReport) -> Option<&mut Vec<VenueReport>> {
        let late = match report {
            VenueReport::Order(report) if report.answer_to.is_none() => self.late_orders.as_mut(),
            VenueReport::Fees(_) => self.late_fees.as_mut(),
            _ => None,
        };
        late.or(self.waiting.as_mut())
    }

    /// What was held back for a connection is lost with it. What the venue withholds, it goes on to
    /// withhold.
    pub fn disconnect(&mut self) {
        self.waiting = None;
        let late = [&mut self.late_orders, &mut self.late_fees];
        for late in late.into_iter().flatten() {
            late.clear();
        }
    }

    #[cfg(any(test, feature = "faults-for-tests"))]
    pub fn remember(&mut self, order: OrderId, report: &OrderReport) {
        self.order_reports.push((order, report.clone()));
    }

    #[cfg(not(any(test, feature = "faults-for-tests")))]
    pub const fn remember(&self, _: OrderId, _: &OrderReport) {}

    #[cfg(any(test, feature = "faults-for-tests"))]
    pub fn remember_answer(&mut self, no: QuestionNo, report: &VenueReport) {
        self.answers.push((no, report.clone()));
    }

    #[cfg(not(any(test, feature = "faults-for-tests")))]
    pub const fn remember_answer(&self, _: QuestionNo, _: &VenueReport) {}
}

#[cfg(any(test, feature = "faults-for-tests"))]
pub use ordered::{Act, ActError, Fault, Withheld};

#[cfg(any(test, feature = "faults-for-tests"))]
mod ordered {
    use super::{Call, Fate};
    use crate::sim::orders::{Listed, Order, Refusal, with_code};
    use crate::sim::{Moment, SimBroker, last_trade};
    use intellect_core::contract::{ContractId, Holding, VenueContractRef};
    use intellect_core::fees::Fill;
    use intellect_core::id::OrderId;
    use intellect_core::num::Qty;
    use intellect_core::scope::ExecKey;
    use intellect_core::trading_types::{
        ConnectionChange, ExecutionReport, NativeOrderIdentity, OrderContract, OrderEnd,
        OrderReport, OrderTerms, QuestionNo, RejectClass, ReportedStatus, VenueOrder, VenueReport,
    };
    use std::error::Error;
    use std::fmt;
    use std::num::NonZeroU32;
    use std::sync::Arc;
    use std::time::Duration;

    /// What becomes of the next call of a kind.
    #[derive(Clone, Copy, Debug)]
    pub enum Fault {
        /// It is lost on the way there.
        NeverArrives,
        /// It takes effect, and its answer is lost.
        Unanswered,
        /// It takes effect so much later than usual.
        Delayed(Duration),
        /// A command is refused with this code. A question gets an answer that names nothing.
        Refused {
            class: RejectClass,
            code: &'static str,
        },
    }

    /// What a venue tells late or not at all, from now on or no longer. What waits is lost with its
    /// connection.
    #[derive(Clone, Copy, Debug)]
    pub enum Withheld {
        /// They count at the venue, and only a question brings them.
        Executions,
        /// They come together when they are no longer withheld.
        Fees,
        /// What an order says of itself: the answers to its commands, its fills and its end. They
        /// come together when they are no longer withheld. A question is answered.
        OrderReports,
        /// An order is reported without the quantity that has filled.
        FilledQuantities,
        /// An execution does not say whose it is.
        OrderIdsOfExecutions,
    }

    /// What happens at the venue now, without a command.
    #[derive(Clone, Debug)]
    pub enum Act {
        /// What works there works on. What happens until the next `connect` is told to nobody.
        ConnectionLost,
        /// Nothing comes until the heartbeat is restored, and then everything at once.
        HeartbeatLate,
        HeartbeatRestored,
        /// The next `connect` is refused.
        SignInRefused,
        /// The venue ends an order that works, by itself.
        OrderEnded {
            order: OrderId,
            end: OrderEnd,
        },
        /// An order that has ended works again.
        OrderBack(OrderId),
        /// An order fills, also after its end, and whatever the market shows.
        OrderFilled {
            order: OrderId,
            fill: Fill,
        },
        /// The venue sends a code that is on none of its lists.
        UnlistedCode {
            order: OrderId,
            code: &'static str,
        },
        /// A report of an order comes again with its own time: its last one with 0, the one before
        /// that with 1. So an older one can come after a newer one, and one that was told to nobody
        /// can come at last. It is one more report of the stream: it answers no command, and it is
        /// withheld as the others are.
        OrderReportRepeated {
            order: OrderId,
            before: usize,
        },
        /// The answer to this question comes again, as it was then, also on a later connection.
        AnswerRepeated(QuestionNo),
        /// The same report comes again, with its ids. It can be one that was corrected since.
        ExecutionRepeated(ExecKey),
        /// The execution was this, and not what any report of it said. A quantity of zero takes it
        /// back.
        ExecutionCorrected {
            key: ExecKey,
            fill: Fill,
        },
        /// The owner places an order at the broker, past the engine. It trades as any other, and
        /// the other acts take it by this id, but no report names the id.
        OwnerPlaced {
            order: OrderId,
            contract: ContractId,
            terms: OrderTerms,
        },
        Withhold(Withheld),
        Release(Withheld),
    }

    /// Why an act cannot happen.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ActError {
        /// The broker has no such order, or it is not in a state for this.
        NoSuchOrder,
        NoSuchExecution,
        /// It has answered no question of this number.
        NoSuchAnswer,
        /// The contract does not trade, the fill is none, or no amount can hold it.
        NotTradeable,
    }

    impl fmt::Display for ActError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                Self::NoSuchOrder => "the simulated broker has no such order in such a state",
                Self::NoSuchExecution => "the simulated broker has no such execution",
                Self::NoSuchAnswer => "the simulated broker has given no such answer",
                Self::NotTradeable => "the simulated broker cannot book this trade",
            })
        }
    }

    impl Error for ActError {}

    impl SimBroker {
        /// How much of this order can still fill by its own books, whatever it has told by now.
        pub fn rest_of(&self, order: OrderId) -> i64 {
            let mut orders = self.orders.iter();
            let known = orders.find(|known| known.order_id == order && known.works());
            known.map_or(0, |known| known.qty() - known.filled())
        }

        /// Orders what becomes of the next call of this kind that has nothing ordered yet.
        pub fn fault(&mut self, call: Call, fault: Fault) {
            let mut fate = Fate::default();
            match fault {
                Fault::NeverArrives => fate.arrives = false,
                Fault::Unanswered => fate.answered = false,
                Fault::Delayed(by) => {
                    fate.late_ns = i64::try_from(by.as_nanos()).unwrap_or(i64::MAX);
                }
                Fault::Refused { class, code } => {
                    let refusal = by_itself(code);
                    fate.refusal = Some(Refusal { class, ..refusal });
                }
            }
            self.faults.fates.push((call, fate));
        }

        /// Lets something happen at the venue now.
        pub fn act(&mut self, act: Act) -> Result<(), ActError> {
            let at = self.advance();
            match act {
                Act::ConnectionLost => {
                    self.disconnect();
                    self.tell_connection(at, ConnectionChange::Lost);
                }
                Act::HeartbeatLate => {
                    if self.faults.waiting.is_none() {
                        self.faults.waiting = Some(Vec::new());
                        self.tell_connection(at, ConnectionChange::HeartbeatLate);
                    }
                }
                Act::HeartbeatRestored => {
                    if let Some(waiting) = self.faults.waiting.take() {
                        self.tell_connection(at, ConnectionChange::HeartbeatRestored);
                        for report in waiting {
                            self.tell(at, report);
                        }
                    }
                }
                Act::SignInRefused => self.faults.sign_in_refused = true,
                Act::OrderEnded { order, end } => self.end(at, order, end)?,
                Act::OrderBack(order) => self.bring_back(at, order)?,
                Act::OrderFilled { order, fill } => {
                    let index = self.numbered(order)?;
                    self.execute(index, fill, at)
                        .ok_or(ActError::NotTradeable)?;
                }
                Act::UnlistedCode { order, code } => {
                    let index = self.numbered(order)?;
                    let known = self.orders.get(index).ok_or(ActError::NoSuchOrder)?;
                    let report = OrderReport {
                        status: ReportedStatus::Unlisted,
                        ..with_code(self.streamed(known, at, false), by_itself(code))
                    };
                    self.tell_report(at, order, report);
                }
                Act::OrderReportRepeated { order, before } => {
                    let by_reference = self.sends_references();
                    let reports = self.faults.order_reports.iter().rev();
                    let mut reports = reports.filter(|(whose, _)| *whose == order);
                    let (_, report) = reports.nth(before).ok_or(ActError::NoSuchOrder)?;
                    let report = OrderReport {
                        order_id: report.order_id.filter(|_| by_reference),
                        ..report.clone()
                    };
                    self.tell(at, VenueReport::Order(report));
                }
                Act::AnswerRepeated(no) => {
                    let mut answers = self.faults.answers.iter();
                    let answer = answers.find(|(known, _)| *known == no);
                    let (_, report) = answer.ok_or(ActError::NoSuchAnswer)?;
                    self.tell(at, report.clone());
                }
                Act::ExecutionRepeated(key) => {
                    let mut executions = self.executions.iter();
                    let report = executions.find(|report| report.key == key).cloned();
                    let report = report.ok_or(ActError::NoSuchExecution)?;
                    self.tell(at, VenueReport::Execution(report));
                }
                Act::ExecutionCorrected { key, fill } => self.correct(at, &key, fill)?,
                Act::OwnerPlaced {
                    order,
                    contract,
                    terms,
                } => self.place_for_the_owner(at, order, contract, terms)?,
                Act::Withhold(what) => self.withhold(at, what, true),
                Act::Release(what) => self.withhold(at, what, false),
            }
            Ok(())
        }

        fn numbered(&self, order: OrderId) -> Result<usize, ActError> {
            let mut orders = self.orders.iter();
            let index = orders.position(|known| known.order_id == order);
            index.ok_or(ActError::NoSuchOrder)
        }

        fn end(&mut self, at: Moment, order: OrderId, end: OrderEnd) -> Result<(), ActError> {
            let index = self.numbered(order)?;
            let venue = self.settings.account.venue();
            let order = self.orders.get_mut(index).filter(|order| order.works());
            let order = order.ok_or(ActError::NoSuchOrder)?;
            match end {
                // Only its executions make it that.
                OrderEnd::Filled => return Err(ActError::NoSuchOrder),
                OrderEnd::Cancelled => order.status = ReportedStatus::Cancelled,
                OrderEnd::Expired => order.status = ReportedStatus::Expired,
                OrderEnd::Rejected(class) => {
                    let code = by_itself("ENDED_BY_VENUE");
                    order.reject(venue, Refusal { class, ..code });
                }
            }
            self.tell_order(at, index, false);
            Ok(())
        }

        fn bring_back(&mut self, at: Moment, order: OrderId) -> Result<(), ActError> {
            let index = self.numbered(order)?;
            let ended = |order: &&mut Order| !order.works() && order.filled() < order.qty();
            let order = self.orders.get_mut(index).filter(ended);
            let order = order.ok_or(ActError::NoSuchOrder)?;
            if last_trade(order).is_none_or(|last| last <= at.ts) {
                return Err(ActError::NotTradeable);
            }
            order.status = ReportedStatus::Working;
            order.refusal = None;
            order.between = false;
            self.tell_order(at, index, false);
            Ok(())
        }

        /// Books the old fill back and the new one in its place. Where the contract was traded in
        /// between, other lots can close than at the time; quantity and cash are right at once, and
        /// the equity as soon as nothing of it is held.
        fn correct(&mut self, at: Moment, key: &ExecKey, fill: Fill) -> Result<(), ActError> {
            let id = key.native_exec_id();
            let mut executions = self.executions.iter().rev();
            let latest = executions.find(|report| report.key.native_exec_id() == id);
            let latest = latest.ok_or(ActError::NoSuchExecution)?;
            let (stem, part) = id.rsplit_once('.').ok_or(ActError::NoSuchExecution)?;
            let mut orders = self.orders.iter_mut();
            let order = orders.find(|order| order.stem == stem);
            let order = order.ok_or(ActError::NoSuchExecution)?;
            let (qty, px) = (latest.qty, latest.px);
            let seq = latest.key.correction_seq().checked_add(1);
            let part = part
                .parse()
                .ok()
                .and_then(|part: usize| part.checked_sub(1));
            let booked = part.and_then(|part| order.fills.get_mut(part));
            let listed = order.listed.as_ref();
            let (Some(seq), Some((booked, _)), Some(listed)) = (seq, booked, listed) else {
                return Err(ActError::NoSuchExecution);
            };
            if fill.qty.get() < 0 || fill.px.micros() < 0 {
                return Err(ActError::NotTradeable);
            }
            let holding = Holding::Contract(order.contract_id.clone());
            let multiplier = listed.series.multiplier;
            let back = Fill {
                qty: Qty::new(-qty.get()),
                px,
            };
            let mut account = self.account.clone();
            for fill in [back, fill] {
                let traded = account.trade(&holding, multiplier, order.terms.side, fill);
                traded.map_err(|_| ActError::NotTradeable)?;
            }
            let key = ExecKey::new(self.settings.account.clone(), id, seq);
            let report = ExecutionReport {
                key: key.map_err(|_| ActError::NoSuchExecution)?,
                qty: fill.qty,
                px: fill.px,
                ..latest.clone()
            };
            *booked = fill;
            self.account = account;
            self.executions.push(report.clone());
            self.tell_execution(at, report);
            self.tell_account(at, &[holding]);
            Ok(())
        }

        fn place_for_the_owner(
            &mut self,
            at: Moment,
            order_id: OrderId,
            contract_id: ContractId,
            terms: OrderTerms,
        ) -> Result<(), ActError> {
            let trades = |listed: &&Arc<Listed>| {
                listed.holds(&contract_id)
                    && listed.takes(terms.price)
                    && at.ts < listed.series.times.last_trade().0
            };
            let listed = self.listed.iter().rev().find(trades);
            let version = listed.map(|listed| listed.series.series_version);
            let account = self.settings.account.clone();
            let name = contract_id.to_string();
            let reference = VenueContractRef::new(account.venue(), &name, NonZeroU32::MIN);
            let (Some(series_version), Ok(reference), Ok(connection)) =
                (version, reference, "OWNER".parse())
            else {
                return Err(ActError::NotTradeable);
            };
            let order = VenueOrder {
                order_id,
                account,
                identity: NativeOrderIdentity {
                    connection,
                    native_order_id: None,
                    client_ref: None,
                },
                host_ids: Vec::new(),
            };
            let contract = OrderContract {
                contract_id,
                series_version,
                reference,
            };
            self.place(at, (&order, &contract, terms), Fate::default());
            Ok(())
        }

        fn withhold(&mut self, at: Moment, what: Withheld, withheld: bool) {
            match what {
                Withheld::Executions => self.faults.executions_withheld = withheld,
                Withheld::FilledQuantities => self.faults.quantities_withheld = withheld,
                Withheld::OrderIdsOfExecutions => self.faults.ids_withheld = withheld,
                Withheld::OrderReports if withheld => {
                    self.faults.late_orders.get_or_insert_default();
                }
                Withheld::OrderReports => {
                    for report in self.faults.late_orders.take().unwrap_or_default() {
                        self.tell(at, report);
                    }
                }
                Withheld::Fees if withheld => {
                    self.faults.late_fees.get_or_insert_default();
                }
                Withheld::Fees => {
                    for report in self.faults.late_fees.take().unwrap_or_default() {
                        self.tell(at, report);
                    }
                }
            }
        }
    }

    /// What a venue does without a command.
    const fn by_itself(code: &'static str) -> Refusal {
        Refusal {
            class: RejectClass::Unclassified,
            code,
            text: "ordered by the test",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::SimSettings;
    use crate::sim::tests::{
        Bench, CALL, LAST_TRADE, MADE_AT_START, PUT, account, all_orders, executions, fees, line,
        look_up, positions, px, series, settings, terms,
    };
    use crate::venue::ExecutionVenue;
    use intellect_core::contract::{Deliverable, Holding};
    use intellect_core::enums::Side::{Buy, Sell};
    use intellect_core::fees::{FeeSchedule, Fill};
    use intellect_core::id::{OrderId, SeededIds};
    use intellect_core::num::{Money, Qty};
    use intellect_core::scope::{AccountRef, ExecKey, UnderlyingId};
    use intellect_core::time::TsNs;
    use intellect_core::trading_types::{
        OrderEnd, OrderLookup, QuestionNo, RejectClass, ReplaceMode, ReportedIds, ReportedStatus,
        VenueEvent, VenueOrder, VenueQuery,
    };
    use std::num::NonZeroU32;
    use std::time::Duration;

    const NOTHING: [&str; 0] = [];

    fn fill(qty: i64, price: &str) -> Fill {
        Fill {
            qty: Qty::new(qty),
            px: px(price),
        }
    }

    fn key(id: &str, seq: u32) -> ExecKey {
        let id = format!("{MADE_AT_START}{id}");
        ExecKey::new(account("RUN1"), &id, NonZeroU32::new(seq).unwrap()).unwrap()
    }

    /// What the reports of orders among these say: whose each one is, and its status.
    fn order_reports(events: &[VenueEvent]) -> Vec<(Option<OrderId>, ReportedStatus)> {
        let orders = events.iter().filter_map(|event| match &event.report {
            VenueReport::Order(report) => Some((report.order_id, report.status.clone())),
            _ => None,
        });
        orders.collect()
    }

    fn with_lookup(lookup: OrderLookup) -> SimSettings {
        let mut settings = settings();
        settings.capabilities.lookup = lookup;
        settings
    }

    fn lines(events: &[VenueEvent]) -> Vec<String> {
        events.iter().map(line).collect()
    }

    /// A bench with one order to buy 10 at 4.10, which works since 250 and of which so many have
    /// filled at 260.
    fn working(filled: i64) -> (Bench, VenueOrder) {
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.10");
        if filled > 0 {
            bench.at(260).quote(("4.00", 50), ("4.10", filled));
        }
        bench.at(300).told();
        (bench, order)
    }

    #[test]
    fn a_command_can_be_lost_on_its_way() {
        let mut bench = Bench::new();
        bench.broker.fault(Call::Place, Fault::NeverArrives);
        let lost = bench.place(Buy, 10, "4.10");
        // Only the next one of its kind.
        bench.place(Buy, 10, "4.10");
        assert_eq!(
            bench.at(250).told(),
            ["250 order 2 Working 0/10 BUY @ 4.10"]
        );
        let status = bench.look_up(&lost).status;
        assert_eq!(status, ReportedStatus::NotAccepted);
        // Faults of one kind come in the order in which they were ordered.
        bench.broker.fault(Call::Place, Fault::NeverArrives);
        bench.broker.fault(Call::Place, Fault::Unanswered);
        let orders = [(); 2].map(|()| bench.place(Buy, 10, "4.10"));
        assert_eq!(bench.at(750).told(), NOTHING);
        assert_eq!(
            orders.map(|order| bench.look_up(&order).status),
            [ReportedStatus::NotAccepted, ReportedStatus::Working]
        );

        let (mut bench, order) = working(0);
        bench.broker.fault(Call::Cancel, Fault::NeverArrives);
        bench.broker.fault(Call::Replace, Fault::NeverArrives);
        bench.cancel(&order);
        bench.replace(&order, Buy, 5, "4.20");
        assert_eq!(bench.at(1_000).told(), NOTHING);
        let report = bench.look_up(&order);
        assert_eq!(report.status, ReportedStatus::Working);
        assert_eq!(report.terms.unwrap().qty, Qty::new(10));
    }

    #[test]
    fn an_answer_can_be_lost_and_the_command_counts() {
        let mut bench = Bench::new();
        bench.broker.fault(Call::Place, Fault::Unanswered);
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(300).told(), NOTHING);
        bench.quote(("4.00", 50), ("4.10", 3));
        assert_eq!(bench.trades().len(), 2);
        bench.broker.fault(Call::Replace, Fault::Unanswered);
        bench.replace(&order, Buy, 8, "4.00");
        assert_eq!(bench.at(600).told(), NOTHING);
        assert_eq!(bench.look_up(&order).terms.unwrap().qty, Qty::new(8));
        bench.broker.fault(Call::Cancel, Fault::Unanswered);
        bench.cancel(&order);
        assert_eq!(bench.at(1_200).told(), NOTHING);
        let report = bench.look_up(&order);
        assert_eq!(report.status, ReportedStatus::Cancelled);
        assert_eq!(report.filled, Some(Qty::new(3)));
        // The answer that says no can be lost as well.
        bench.broker.fault(Call::Cancel, Fault::Unanswered);
        bench.cancel(&order);
        assert_eq!(bench.at(2_000).told(), NOTHING);
    }

    #[test]
    fn a_command_can_be_late_and_be_overtaken() {
        let mut bench = Bench::new();
        let late = Fault::Delayed(Duration::from_millis(1_000));
        bench.broker.fault(Call::Place, late);
        let order = bench.place(Buy, 10, "4.10");
        // The venue says in good faith that it never came. Then it comes.
        assert_eq!(bench.look_up(&order).status, ReportedStatus::NotAccepted);
        assert_eq!(bench.at(1_249).told(), NOTHING);
        assert_eq!(
            bench.at(1_250).told(),
            ["1250 order 1 Working 0/10 BUY @ 4.10"]
        );
        bench.broker.fault(Call::Cancel, late);
        bench.cancel(&order);
        bench.replace(&order, Buy, 8, "4.10");
        assert_eq!(
            bench.at(3_000).told(),
            [
                "1500 order 1 Working 0/8 BUY @ 4.10",
                "2500 order 1 Cancelled 0/8 BUY @ 4.10",
            ]
        );
    }

    #[test]
    fn a_late_change_has_its_gap_later_and_not_longer() {
        let mut settings = settings();
        settings.capabilities.replace_mode = ReplaceMode::BrokerCancelReplace;
        let mut bench = Bench::with(settings);
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).told().len(), 1);
        let late = Fault::Delayed(Duration::from_millis(1_000));
        bench.broker.fault(Call::Replace, late);
        bench.replace(&order, Buy, 8, "4.40");
        assert_eq!(
            bench.at(9_000).told(),
            ["1750 order 1 Working 0/8 BUY @ 4.40"]
        );
    }

    #[test]
    fn a_command_can_be_refused_with_any_code_and_class() {
        let refused = |class, code| Fault::Refused { class, code };
        for class in [
            RejectClass::Temporary,
            RejectClass::Permanent,
            RejectClass::Unclassified,
        ] {
            let mut bench = Bench::new();
            bench.quote(("4.00", 50), ("4.10", 50));
            bench.broker.fault(Call::Place, refused(class, "201"));
            bench.place(Buy, 10, "4.10");
            let rejected = format!("250 order 1 Rejected {class:?} 0/10 BUY @ 4.10 201");
            assert_eq!(bench.at(300).told(), [rejected]);
        }
        let (mut bench, order) = working(3);
        let no = refused(RejectClass::Unclassified, "NO");
        bench.broker.fault(Call::Cancel, no);
        bench.broker.fault(Call::Replace, no);
        bench.cancel(&order);
        bench.replace(&order, Buy, 8, "4.10");
        assert_eq!(
            bench.at(550).told(),
            [
                "550 order 1 CancelRefused 3/10 BUY @ 4.10 NO",
                "550 order 1 ChangeRefused 3/10 BUY @ 4.10 NO",
            ]
        );
        assert_eq!(bench.look_up(&order).status, ReportedStatus::Working);
    }

    #[test]
    fn a_question_can_go_without_an_answer_or_get_one_that_names_nothing() {
        let (mut bench, order) = working(3);
        let ask = || look_up(QuestionNo(1), &order);
        for fault in [Fault::NeverArrives, Fault::Unanswered] {
            bench.broker.fault(Call::Question, fault);
            assert_eq!(bench.answer(ask()), []);
        }
        let late = Fault::Delayed(Duration::from_millis(50));
        bench.broker.fault(Call::Question, late);
        assert_eq!(bench.answer(ask()), []);
        assert_eq!(bench.at(1_100).told().len(), 1);
        let nothing = Fault::Refused {
            class: RejectClass::Unclassified,
            code: "",
        };
        bench.broker.fault(Call::Question, nothing);
        assert_eq!(bench.look_up(&order).status, ReportedStatus::NotFound);
        for (query, answer) in [
            (all_orders("RUN1"), Some("all orders")),
            (positions(QuestionNo(1), "RUN1"), Some("positions QUERY")),
            (executions("RUN1", 0), Some("all executions")),
            (VenueQuery::AccountSummary(account("RUN1")), None),
        ] {
            bench.broker.fault(Call::Question, nothing);
            let told = lines(&bench.answer(query.clone()));
            let told: Vec<_> = told
                .iter()
                .map(|line| line.split_once(' ').unwrap().1)
                .collect();
            assert_eq!(told, answer.into_iter().collect::<Vec<_>>());
            // The next one names what there is.
            assert_ne!(lines(&bench.answer(query)), NOTHING);
        }
    }

    #[test]
    fn what_happens_without_a_connection_is_told_to_nobody_and_can_be_asked_for() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 3));
        let order = bench.place(Buy, 10, "4.10");
        let other = bench.place(Sell, 5, "9.00");
        bench.at(400).told();
        // In the middle of a cancel and of a change.
        bench.cancel(&other);
        bench.replace(&order, Buy, 7, "4.10");
        bench.at(500).broker.act(Act::ConnectionLost).unwrap();
        assert_eq!(bench.told(), ["500 Lost"]);
        assert_eq!(bench.broker.identify(order.order_id), None);
        // What is sent now never comes there.
        bench.cancel(&order);
        bench.broker.ask(executions("RUN1", 0));
        bench.at(700).quote(("4.00", 50), ("4.10", 2));
        assert_eq!(bench.at(5_000).told(), NOTHING);
        bench.broker.connect(None);
        assert_eq!(bench.told(), ["5000 signed in"]);
        assert_eq!(
            lines(&bench.answer(all_orders("RUN1"))),
            ["5250 all orders [order 1 Working 5/7 BUY @ 4.10] \
                 [order 2 Cancelled 0/5 SELL @ 9.00]"]
        );
        assert_eq!(
            lines(&bench.answer(executions("RUN1", 0))),
            [
                "5500 all executions 1.1 1.2",
                "5500 fees 1.1 1.95 + 0.90",
                "5500 fees 1.2 1.30 + 0.60",
            ]
        );
        // No id is given again.
        let next = bench.new_order().identity.native_order_id.unwrap();
        assert_eq!(next.to_string(), "3");
    }

    #[test]
    fn the_answer_to_a_question_ends_with_its_connection() {
        let (mut bench, order) = working(0);
        bench.broker.ask(look_up(QuestionNo(1), &order));
        bench.broker.ask(positions(QuestionNo(2), "RUN1"));
        bench.cancel(&order);
        bench.at(400).broker.act(Act::ConnectionLost).unwrap();
        bench.at(500).broker.connect(None);
        // The command was under way, and its report finds the new connection.
        assert_eq!(
            bench.at(1_000).told(),
            [
                "400 Lost",
                "500 signed in",
                "550 order 1 Cancelled 0/10 BUY @ 4.10",
            ]
        );
        let answer = bench.answer(positions(QuestionNo(3), "RUN1"));
        assert_eq!(lines(&answer), ["1250 positions QUERY"]);
    }

    /// The question that a report answers. `None` for one of the stream.
    fn answer_to(report: &VenueReport) -> Option<QuestionNo> {
        match report {
            VenueReport::Order(report) => report.answer_to,
            VenueReport::Positions { answer_to, .. } => *answer_to,
            VenueReport::Orders { answer_to, .. } | VenueReport::Executions { answer_to, .. } => {
                Some(*answer_to)
            }
            _ => None,
        }
    }

    #[test]
    fn an_answer_names_its_question_when_another_one_is_late_lost_or_doubled() {
        let account = || account("RUN1");
        let kinds: [fn(QuestionNo, &VenueOrder, AccountRef) -> VenueQuery; 4] = [
            |no, order, _| look_up(no, order),
            |no, _, account| VenueQuery::Orders { no, account },
            |no, _, account| VenueQuery::Positions { no, account },
            |no, _, account| VenueQuery::Executions {
                no,
                account,
                since: TsNs(0),
            },
        ];
        for query in kinds {
            let (mut bench, order) = working(0);
            let late = Fault::Delayed(Duration::from_millis(100));
            for (no, fault) in [(4, Some(late)), (5, Some(Fault::Unanswered)), (9, None)] {
                if let Some(fault) = fault {
                    bench.broker.fault(Call::Question, fault);
                }
                let query = query(QuestionNo(no), &order, account());
                bench.broker.ask(query);
            }
            let events = bench.at(700).events();
            let numbers: Vec<_> = events.iter().map(|it| answer_to(&it.report)).collect();
            assert_eq!(numbers, [Some(QuestionNo(9)), Some(QuestionNo(4))]);
            // It says again what it said, whatever has happened since, and on any connection.
            let (order, fill) = (order.order_id, fill(1, "4.10"));
            bench.broker.act(Act::OrderFilled { order, fill }).unwrap();
            bench.broker.act(Act::ConnectionLost).unwrap();
            bench.broker.connect(None);
            bench.events();
            bench
                .broker
                .act(Act::AnswerRepeated(QuestionNo(4)))
                .unwrap();
            let again: Vec<_> = bench.events().into_iter().map(|it| it.report).collect();
            assert_eq!(again, [events[1].report.clone()]);
            let lost = bench.broker.act(Act::AnswerRepeated(QuestionNo(5)));
            assert_eq!(lost, Err(ActError::NoSuchAnswer));
        }
    }

    #[test]
    fn reports_wait_while_the_heartbeat_is_late() {
        let (mut bench, order) = working(0);
        bench.broker.act(Act::HeartbeatLate).unwrap();
        bench.cancel(&order);
        assert_eq!(bench.at(900).told(), ["300 HeartbeatLate"]);
        // Late once more is nothing new, and loses nothing.
        bench.broker.act(Act::HeartbeatLate).unwrap();
        bench.at(1_000).broker.act(Act::HeartbeatRestored).unwrap();
        assert_eq!(
            bench.told(),
            [
                "1000 HeartbeatRestored",
                "1000 order 1 Cancelled 0/10 BUY @ 4.10",
            ]
        );
        // With the connection the waiting reports are gone.
        bench.broker.act(Act::HeartbeatLate).unwrap();
        bench.place(Buy, 1, "4.10");
        bench.at(1_300).broker.act(Act::ConnectionLost).unwrap();
        bench.broker.connect(None);
        assert_eq!(
            bench.told(),
            ["1000 HeartbeatLate", "1300 Lost", "1300 signed in"]
        );
        bench.place(Buy, 1, "4.10");
        assert_eq!(bench.at(1_600).told().len(), 1);
        // Those that waited come in the order in which they happened.
        bench.broker.act(Act::HeartbeatLate).unwrap();
        let orders = [(); 3].map(|()| bench.place(Buy, 1, "4.10"));
        for order in &orders {
            bench.cancel(order);
        }
        bench.at(2_000).broker.act(Act::HeartbeatRestored).unwrap();
        let told = bench.told();
        let of_order = |line: &String| line.split(' ').nth(2).unwrap().parse::<u32>();
        let numbers: Vec<_> = told[2..]
            .iter()
            .map(|line| of_order(line).unwrap())
            .collect();
        assert_eq!(numbers, [4, 5, 6, 4, 5, 6], "{told:?}");
    }

    #[test]
    fn a_new_connection_brings_nothing_of_the_one_before() {
        let (mut bench, order) = working(0);
        // The engine can connect again without knowing that the old connection was lost.
        bench.broker.act(Act::HeartbeatLate).unwrap();
        bench.cancel(&order);
        bench.at(600).broker.ask(look_up(QuestionNo(1), &order));
        bench.broker.connect(None);
        assert_eq!(bench.told(), ["300 HeartbeatLate", "600 signed in"]);
        bench.at(1_000).broker.act(Act::HeartbeatRestored).unwrap();
        assert_eq!(bench.told(), NOTHING);
        bench.place(Buy, 1, "4.10");
        assert_eq!(bench.at(1_250).told().len(), 1);
    }

    #[test]
    fn an_answer_is_one_on_the_connection_of_its_command_only() {
        use OrderLookup::{ByClientRef, ByHostId, ByNativeId, ByNothing, HistoryOnly};
        use ReportedStatus::{Cancelled, Rejected, Working};
        fn reconnect(bench: &mut Bench, ms: i64) {
            bench.at(ms).broker.act(Act::ConnectionLost).unwrap();
            bench.broker.connect(None);
            assert_eq!(order_reports(&bench.events()), []);
        }
        for lookup in [ByNativeId, ByHostId, ByClientRef, HistoryOnly, ByNothing] {
            let mut bench = Bench::with(with_lookup(lookup));
            let mut order = bench.place(Buy, 10, "4.10");
            reconnect(&mut bench, 100);
            let events = bench.at(250).events();
            let id = Some(order.order_id);
            let named = id.filter(|_| lookup == ByClientRef);
            // It works, and that is news of the venue as any other.
            assert_eq!(order_reports(&events), [(named, Working)], "{lookup}");
            let VenueReport::Order(report) = &events[0].report else {
                panic!("{events:?}");
            };
            order.host_ids.clone_from(&report.ids.host_ids);
            bench.replace(&order, Buy, 9, "4.10");
            bench.at(251);
            bench.cancel(&order);
            reconnect(&mut bench, 300);
            assert_eq!(
                order_reports(&bench.at(600).events()),
                [(named, Working), (named, Cancelled)],
                "{lookup}"
            );
            // A refusal changes no order. It is an answer and nothing else, so it is gone.
            bench.cancel(&order);
            reconnect(&mut bench, 700);
            assert_eq!(bench.at(1_000).told(), NOTHING, "{lookup}");
            // It was never made, so it cannot come again: the last report is the one before it.
            let order = order.order_id;
            let again = Act::OrderReportRepeated { order, before: 0 };
            bench.broker.act(again).unwrap();
            let told = order_reports(&bench.events());
            assert_eq!(told, [(named, Cancelled)], "{lookup}");
            // What is sent on the new connection is answered there.
            let id = Some(bench.place(Buy, 1, "4.10").order_id);
            let told = order_reports(&bench.at(1_250).events());
            assert_eq!(told, [(id, Working)], "{lookup}");
            // A new order that is rejected is an order of the venue all the same.
            let id = Some(bench.place(Buy, 1, "4.11").order_id);
            reconnect(&mut bench, 1_300);
            let named = id.filter(|_| lookup == ByClientRef);
            let told = order_reports(&bench.at(1_500).events());
            let [(name, Rejected { .. })] = &told[..] else {
                panic!("{lookup}: {told:?}");
            };
            assert_eq!(*name, named, "{lookup}");
        }
        // Before the first step of a change that has two, and between them.
        for lost_ms in [300, 600] {
            let mut settings = settings();
            settings.capabilities.replace_mode = ReplaceMode::BrokerCancelReplace;
            let mut bench = Bench::with(settings);
            let order = bench.place(Buy, 10, "4.10");
            bench.at(250).told();
            bench.replace(&order, Buy, 9, "4.10");
            reconnect(&mut bench, lost_ms);
            let told = order_reports(&bench.at(750).events());
            assert_eq!(told, [(None, Working)], "{lost_ms}");
        }
    }

    #[test]
    fn what_is_released_waits_for_the_heartbeat_as_all_else() {
        let (mut bench, _) = working(0);
        bench.broker.act(Act::HeartbeatLate).unwrap();
        for what in [Withheld::OrderReports, Withheld::Fees] {
            bench.broker.act(Act::Withhold(what)).unwrap();
        }
        bench.quote(("4.00", 50), ("4.10", 3));
        assert_eq!(bench.told(), ["300 HeartbeatLate"]);
        for what in [Withheld::OrderReports, Withheld::Fees] {
            bench.broker.act(Act::Release(what)).unwrap();
            assert_eq!(bench.told(), NOTHING);
        }
        bench.broker.act(Act::HeartbeatRestored).unwrap();
        // They were withheld, so they come behind what was not.
        assert_eq!(
            bench.told(),
            [
                "300 HeartbeatRestored",
                "300 exec 1.1 BUY 3 @ 4.10",
                &format!("300 positions STREAM {CALL} 3 @ 4.10"),
                "300 account 9997.15 cash 8767.15",
                "300 order 1 Working 3/10 BUY @ 4.10",
                "300 fees 1.1 1.95 + 0.90",
            ]
        );
    }

    #[test]
    fn what_is_withheld_is_lost_with_its_connection() {
        let (mut bench, order) = working(0);
        for what in [Withheld::OrderReports, Withheld::Fees] {
            bench.broker.act(Act::Withhold(what)).unwrap();
        }
        // It fills before the connection is lost, without one, and on the next one.
        bench.quote(("4.00", 50), ("4.10", 1));
        bench.at(400).broker.act(Act::ConnectionLost).unwrap();
        bench.quote(("4.00", 50), ("4.10", 2));
        bench.at(500).broker.connect(None);
        bench.quote(("4.00", 50), ("4.10", 3));
        assert_eq!(
            bench.trades(),
            ["300 exec 1.1 BUY 1 @ 4.10", "500 exec 1.3 BUY 3 @ 4.10"]
        );
        for what in [Withheld::OrderReports, Withheld::Fees] {
            bench.broker.act(Act::Release(what)).unwrap();
        }
        assert_eq!(
            bench.told(),
            [
                "500 order 1 Working 6/10 BUY @ 4.10",
                "500 fees 1.3 1.95 + 0.90",
            ]
        );
        // A test can order that the venue tells it now.
        let order = order.order_id;
        let again = Act::OrderReportRepeated { order, before: 1 };
        bench.broker.act(again).unwrap();
        assert_eq!(bench.told(), ["500 order 1 Working 3/10 BUY @ 4.10"]);
    }

    #[test]
    fn a_sign_in_can_be_refused_once() {
        let mut bench = Bench::new();
        bench.broker.act(Act::SignInRefused).unwrap();
        bench.broker.connect(None);
        assert_eq!(bench.told(), ["0 sign-in failed"]);
        // Without a session there is no id for an order.
        let order_id = OrderId::draw(&mut SeededIds::new(9), TsNs(0)).unwrap();
        assert_eq!(bench.broker.identify(order_id), None);
        bench.broker.connect(None);
        assert_eq!(bench.told(), ["0 signed in"]);
    }

    #[test]
    fn a_venue_can_end_an_order_by_itself_and_names_what_filled() {
        for (end, name) in [
            (OrderEnd::Cancelled, "Cancelled"),
            (OrderEnd::Expired, "Expired"),
            (
                OrderEnd::Rejected(RejectClass::Temporary),
                "Rejected Temporary",
            ),
        ] {
            for filled in [0, 3] {
                let (mut bench, order) = working(filled);
                let ended = Act::OrderEnded {
                    order: order.order_id,
                    end,
                };
                bench.broker.act(ended.clone()).unwrap();
                let told = bench.told();
                let line = format!("300 order 1 {name} {filled}/10 BUY @ 4.10");
                assert_eq!(told.len(), 1);
                assert!(told[0].starts_with(&line), "{told:?}");
                bench.at(400).quote(("4.00", 50), ("4.10", 50));
                assert_eq!(bench.told(), NOTHING);
                assert_eq!(bench.look_up(&order).filled, Some(Qty::new(filled)));
                // It ends once.
                assert_eq!(bench.broker.act(ended), Err(ActError::NoSuchOrder));
            }
        }
        // Only its executions make an order filled.
        let (mut bench, order) = working(3);
        let filled = Act::OrderEnded {
            order: order.order_id,
            end: OrderEnd::Filled,
        };
        assert_eq!(bench.broker.act(filled), Err(ActError::NoSuchOrder));
        assert_eq!(bench.told(), NOTHING);
    }

    #[test]
    fn a_venue_can_leave_out_what_has_filled() {
        let (mut bench, order) = working(3);
        let quantities = Withheld::FilledQuantities;
        bench.broker.act(Act::Withhold(quantities)).unwrap();
        bench.cancel(&order);
        assert_eq!(
            bench.at(550).told(),
            ["550 order 1 Cancelled ?/10 BUY @ 4.10"]
        );
        assert_eq!(bench.look_up(&order).filled, None);
        bench.broker.act(Act::Release(quantities)).unwrap();
        assert_eq!(bench.look_up(&order).filled, Some(Qty::new(3)));
    }

    #[test]
    fn an_order_can_fill_after_its_end() {
        let (mut bench, order) = working(3);
        bench.cancel(&order);
        assert_eq!(bench.at(600).told().len(), 1);
        let late = |qty| Act::OrderFilled {
            order: order.order_id,
            fill: fill(qty, "4.05"),
        };
        // A price that is no step can come from a venue too. The order stays cancelled.
        bench.broker.act(late(2)).unwrap();
        assert_eq!(
            bench.told(),
            [
                "600 exec 1.2 BUY 2 @ 4.05",
                "600 fees 1.2 1.30 + 0.60",
                &format!("600 positions STREAM {CALL} 5 @ 4.08"),
                "600 account 9995.25 cash 7955.25",
            ]
        );
        let report = bench.look_up(&order);
        assert_eq!(report.status, ReportedStatus::Cancelled);
        assert_eq!(report.filled, Some(Qty::new(5)));
        // The last part completes it.
        bench.broker.act(late(5)).unwrap();
        assert_eq!(bench.told()[2], "850 order 1 Filled 10/10 BUY @ 4.10");
        // More than it asked for is an error of the venue, and it can happen.
        bench.broker.act(late(1)).unwrap();
        assert_eq!(bench.told()[2], "850 order 1 Filled 11/10 BUY @ 4.10");
        for fill in [fill(0, "4.05"), fill(-1, "4.05"), fill(1, "-4.05")] {
            let order = order.order_id;
            let refused = bench.broker.act(Act::OrderFilled { order, fill });
            assert_eq!(refused, Err(ActError::NotTradeable));
        }
        assert_eq!(bench.told(), NOTHING);
    }

    #[test]
    fn an_order_can_come_back_after_its_end() {
        let (mut bench, order) = working(3);
        let back = Act::OrderBack(order.order_id);
        // It works, so it cannot come back.
        assert_eq!(bench.broker.act(back.clone()), Err(ActError::NoSuchOrder));
        bench.cancel(&order);
        assert_eq!(bench.at(550).told().len(), 1);
        bench.quote(("4.00", 50), ("4.10", 50));
        bench.broker.act(back.clone()).unwrap();
        assert_eq!(bench.told(), ["550 order 1 Working 3/10 BUY @ 4.10"]);
        // It rests, and waits for the next quote of its own contract.
        bench.show(PUT, ("1.00", 50), ("1.10", 50), Ok(()));
        assert_eq!(bench.told(), NOTHING);
        bench.at(600).quote(("4.00", 50), ("4.10", 50));
        assert_eq!(bench.trades().len(), 2);
        // It is complete now, and nothing of it is left to work.
        assert_eq!(bench.broker.act(back), Err(ActError::NoSuchOrder));

        // A rejected one says no more why it was rejected.
        let mut bench = Bench::new();
        let fault = Fault::Refused {
            class: RejectClass::Permanent,
            code: "201",
        };
        bench.broker.fault(Call::Place, fault);
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).told().len(), 1);
        let back = Act::OrderBack(order.order_id);
        bench.broker.act(back).unwrap();
        assert_eq!(bench.told(), ["250 order 1 Working 0/10 BUY @ 4.10"]);

        // One that ended while its venue replaced it works again as it was.
        let mut settings = settings();
        settings.capabilities.replace_mode = ReplaceMode::BrokerCancelReplace;
        let mut bench = Bench::with(settings);
        let order = bench.place(Buy, 10, "4.10");
        bench.at(250).replace(&order, Buy, 5, "4.10");
        let (order, end) = (order.order_id, OrderEnd::Cancelled);
        let ended = Act::OrderEnded { order, end };
        bench.at(500).broker.act(ended).unwrap();
        bench.broker.act(Act::OrderBack(order)).unwrap();
        assert_eq!(bench.told().len(), 3);
        bench.quote(("4.00", 50), ("4.10", 1));
        assert_eq!(bench.trades()[1], "500 order 1 Working 1/10 BUY @ 4.10");

        // None comes back after its session, and none that could never trade.
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.10");
        let back = Act::OrderBack(order.order_id);
        bench.at(LAST_TRADE).told();
        assert_eq!(bench.broker.act(back), Err(ActError::NotTradeable));
        let order = bench.place_on("QQQ:QQQ:20261224:500:C", Buy, 1, "4.10");
        bench.at(LAST_TRADE + 250).told();
        let back = Act::OrderBack(order.order_id);
        assert_eq!(bench.broker.act(back), Err(ActError::NotTradeable));
    }

    #[test]
    fn a_code_of_no_list_changes_nothing() {
        let (mut bench, order) = working(3);
        let code = Act::UnlistedCode {
            order: order.order_id,
            code: "399",
        };
        bench.broker.act(code).unwrap();
        assert_eq!(bench.told(), ["300 order 1 Unlisted 3/10 BUY @ 4.10 399"]);
        assert_eq!(bench.look_up(&order).status, ReportedStatus::Working);
    }

    #[test]
    fn an_execution_can_come_before_the_ids_of_its_order_and_again_with_them() {
        let (mut bench, order) = working(0);
        let ids = Withheld::OrderIdsOfExecutions;
        bench.broker.act(Act::Withhold(ids)).unwrap();
        bench.quote(("4.00", 50), ("4.10", 3));
        bench.broker.act(Act::Release(ids)).unwrap();
        let first = bench.events();
        let VenueEvent {
            report: VenueReport::Execution(first),
            ..
        } = &first[0]
        else {
            panic!("{first:?}");
        };
        assert_eq!(first.ids, ReportedIds::default());
        assert_eq!(first.key, key("1.1", 1));
        let again = Act::ExecutionRepeated(first.key.clone());
        bench.broker.act(again).unwrap();
        let events = bench.events();
        let [
            VenueEvent {
                report: VenueReport::Execution(second),
                ..
            },
        ] = &events[..]
        else {
            panic!("{events:?}");
        };
        // The same execution by its key, and now it says whose it is.
        assert_eq!(second.ids.native_order_id, order.identity.native_order_id);
        let without_ids = intellect_core::trading_types::ExecutionReport {
            ids: ReportedIds::default(),
            ..second.clone()
        };
        assert_eq!(without_ids, *first);
        // It counted once.
        assert_eq!(bench.look_up(&order).filled, Some(Qty::new(3)));
        let unknown = Act::ExecutionRepeated(key("1.2", 1));
        let refused = bench.broker.act(unknown);
        assert_eq!(refused, Err(ActError::NoSuchExecution));
    }

    #[test]
    fn an_execution_can_be_corrected() {
        let (mut bench, order) = working(4);
        let correct = |id, qty, price| Act::ExecutionCorrected {
            key: key(id, 1),
            fill: fill(qty, price),
        };
        bench.broker.act(correct("1.1", 3, "4.20")).unwrap();
        assert_eq!(
            bench.told(),
            [
                "300 exec 1.1#2 BUY 3 @ 4.20",
                &format!("300 positions STREAM {CALL} 3 @ 4.20"),
                "300 account 9996.20 cash 8736.20",
            ]
        );
        assert_eq!(bench.look_up(&order).filled, Some(Qty::new(3)));
        bench.broker.act(correct("1.1", 0, "4.20")).unwrap();
        assert_eq!(bench.told()[0], "550 exec 1.1#3 BUY 0 @ 4.20");
        // A question brings every report of it, and the fee that was charged once.
        assert_eq!(
            lines(&bench.answer(executions("RUN1", 0))),
            [
                "800 all executions 1.1 1.1#2 1.1#3",
                "800 fees 1.1 2.60 + 1.20",
            ]
        );
        // The first one can come again after its corrections.
        let first = Act::ExecutionRepeated(key("1.1", 1));
        bench.broker.act(first).unwrap();
        assert_eq!(bench.told(), ["800 exec 1.1 BUY 4 @ 4.10"]);
        // The order works on, and what fills now has a number of its own.
        bench.quote(("4.00", 50), ("4.10", 2));
        assert_eq!(
            bench.trades(),
            [
                "800 exec 1.2 BUY 2 @ 4.10",
                "800 order 1 Working 2/10 BUY @ 4.10",
            ]
        );
        for (id, qty, price, error) in [
            ("1.3", 1, "4.20", ActError::NoSuchExecution),
            ("2.1", 1, "4.20", ActError::NoSuchExecution),
            ("1.1", -1, "4.20", ActError::NotTradeable),
            ("1.1", 1, "-4.20", ActError::NotTradeable),
        ] {
            let refused = bench.broker.act(correct(id, qty, price));
            assert_eq!(refused, Err(error));
        }
        assert_eq!(bench.told(), NOTHING);
    }

    #[test]
    fn a_corrected_fill_closed_what_it_closed() {
        let mut bench = Bench::new();
        let free = FeeSchedule {
            closing_is_free: true,
            most_per_order: Some(Money::parse("8.00", "USD").unwrap()),
            ..fees()
        };
        let spxw = series("SPXW", UnderlyingId::Spx, Deliverable::Cash);
        bench.broker.list(spxw, free);
        let call = Holding::Contract(CALL.parse().unwrap());
        bench.broker.hold(call, Qty::new(-10), px("4.00")).unwrap();
        bench.place(Buy, 20, "4.10");
        bench.at(300).quote(("4.00", 50), ("4.10", 10));
        let corrected = Act::ExecutionCorrected {
            key: key("1.1", 1),
            fill: fill(10, "4.05"),
        };
        bench.broker.act(corrected).unwrap();
        bench.told();
        bench.at(400).quote(("4.00", 50), ("4.10", 10));
        // It was free and still is, so the ten that open pay as the first ones of their order.
        assert_eq!(bench.told()[1], "400 fees 1.2 6.50 + 3.00");
    }

    #[test]
    fn an_order_can_count_more_than_its_executions_were_told() {
        let (mut bench, order) = working(0);
        let withheld = Withheld::Executions;
        bench.broker.act(Act::Withhold(withheld)).unwrap();
        bench.quote(("4.00", 50), ("4.10", 3));
        // The fees are those of the execution, so nobody hears of them either.
        assert_eq!(
            bench.told(),
            [
                "300 order 1 Working 3/10 BUY @ 4.10",
                &format!("300 positions STREAM {CALL} 3 @ 4.10"),
                "300 account 9997.15 cash 8767.15",
            ]
        );
        bench.cancel(&order);
        assert_eq!(
            bench.at(550).told(),
            ["550 order 1 Cancelled 3/10 BUY @ 4.10"]
        );
        assert_eq!(
            lines(&bench.answer(executions("RUN1", 0))),
            ["800 all executions 1.1", "800 fees 1.1 1.95 + 0.90"]
        );
        bench.broker.act(Act::Release(withheld)).unwrap();
        bench.place(Buy, 1, "4.10");
        bench.quote(("4.00", 50), ("4.10", 3));
        assert_eq!(bench.at(1_050).trades().len(), 3);
    }

    #[test]
    fn fees_can_come_later_than_their_executions() {
        let (mut bench, _) = working(0);
        bench.broker.act(Act::Withhold(Withheld::Fees)).unwrap();
        bench.quote(("4.00", 50), ("4.10", 3));
        bench.broker.act(Act::Withhold(Withheld::Fees)).unwrap();
        bench.at(400).quote(("4.00", 50), ("4.10", 7));
        let told = bench.told();
        assert!(!told.iter().any(|line| line.contains("fees")), "{told:?}");
        // A question does not bring them earlier.
        assert_eq!(
            lines(&bench.answer(executions("RUN1", 0))),
            ["650 all executions 1.1 1.2"]
        );
        bench.broker.act(Act::Release(Withheld::Fees)).unwrap();
        assert_eq!(
            bench.told(),
            ["650 fees 1.1 1.95 + 0.90", "650 fees 1.2 4.55 + 2.10"]
        );
        bench.broker.act(Act::Release(Withheld::Fees)).unwrap();
        assert_eq!(bench.told(), NOTHING);
        assert_eq!(lines(&bench.answer(executions("RUN1", 0))).len(), 3);
        // Also those of an execution that nobody was told of.
        for what in [Withheld::Fees, Withheld::Executions] {
            bench.broker.act(Act::Withhold(what)).unwrap();
        }
        bench.place(Buy, 1, "MKT");
        bench.at(1_200).quote(("4.00", 50), ("4.10", 7));
        assert_eq!(bench.trades().len(), 2);
        bench.broker.act(Act::Release(Withheld::Fees)).unwrap();
        assert_eq!(bench.told(), ["1200 fees 2.1 0.65 + 0.30"]);
    }

    #[test]
    fn the_reports_of_an_order_can_come_late() {
        let mut bench = Bench::new();
        let withheld = Withheld::OrderReports;
        bench.broker.act(Act::Withhold(withheld)).unwrap();
        bench.quote(("4.00", 50), ("4.10", 10));
        let order = bench.place(Buy, 10, "MKT");
        // Withheld once more is nothing new, and loses nothing.
        bench.at(300).broker.act(Act::Withhold(withheld)).unwrap();
        bench.cancel(&order);
        // The executions come, and nothing says what became of the order or of the command.
        assert_eq!(bench.at(600).trades(), ["250 exec 1.1 BUY 10 @ 4.20"]);
        // A question is answered.
        assert_eq!(bench.look_up(&order).status, ReportedStatus::Filled);
        bench.broker.act(Act::Release(withheld)).unwrap();
        assert_eq!(
            bench.told(),
            [
                "850 order 1 Working 0/10 BUY @ MKT",
                "850 order 1 Filled 10/10 BUY @ MKT",
                "850 order 1 CancelRefused 10/10 BUY @ MKT ORDER_ENDED",
            ]
        );
        bench.broker.act(Act::Release(withheld)).unwrap();
        assert_eq!(bench.told(), NOTHING);
        bench.place(Buy, 1, "4.10");
        assert_eq!(bench.at(1_100).told().len(), 1);
    }

    #[test]
    fn a_report_of_an_order_can_come_again_and_after_a_newer_one() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 10));
        let order = bench.place(Buy, 10, "MKT").order_id;
        let events = bench.at(250).events();
        let first = events.into_iter().next().unwrap().report;
        let VenueReport::Order(first) = first else {
            panic!("{first:?}");
        };
        // It answered the command. The repetition does not.
        assert_eq!(first.order_id, Some(order));
        let first = VenueReport::Order(OrderReport {
            order_id: None,
            ..first
        });
        // Another order has its own.
        bench.place(Buy, 1, "4.00");
        assert_eq!(bench.at(500).told().len(), 1);
        let mut again = |before| {
            let act = Act::OrderReportRepeated { order, before };
            bench.broker.act(act).map(|()| bench.events())
        };
        // The last one, the one before it, and that again: a repetition is no new report.
        assert_eq!(
            lines(&again(0).unwrap()),
            ["500 order 1 Filled 10/10 BUY @ MKT"]
        );
        for _ in 0..2 {
            let [late] = <[_; 1]>::try_from(again(1).unwrap()).unwrap();
            assert_eq!(line(&late), "500 order 1 Working 0/10 BUY @ MKT");
            // As it was, with its own time.
            assert_eq!(late.report, first);
        }
        assert_eq!(again(2), Err(ActError::NoSuchOrder));
        // It changed nothing.
        let all = lines(&bench.answer(all_orders("RUN1")));
        assert_eq!(
            all,
            ["750 all orders [order 1 Filled 10/10 BUY @ MKT] \
                 [order 2 Working 0/1 BUY @ 4.00]"]
        );
    }

    #[test]
    fn a_report_that_comes_again_is_one_more_of_the_stream() {
        use ReportedStatus::{CancelRefused, Cancelled, Working};
        for lookup in [OrderLookup::ByNativeId, OrderLookup::ByClientRef] {
            let mut bench = Bench::with(with_lookup(lookup));
            let order = bench.place(Buy, 10, "4.10");
            assert_eq!(bench.at(250).told().len(), 1);
            let withheld = Withheld::OrderReports;
            bench.broker.act(Act::Withhold(withheld)).unwrap();
            bench.cancel(&order);
            bench.at(251);
            bench.cancel(&order);
            bench.at(600);
            let id = order.order_id;
            // The refusal, the end that is withheld, and what was told before.
            for before in 0..3 {
                let again = Act::OrderReportRepeated { order: id, before };
                bench.broker.act(again).unwrap();
            }
            assert_eq!(bench.told(), NOTHING, "{lookup}");
            bench.broker.act(Act::Release(withheld)).unwrap();
            let (id, named) = (Some(id), (lookup == OrderLookup::ByClientRef).then_some(id));
            assert_eq!(
                order_reports(&bench.events()),
                [
                    (id, Cancelled),
                    (id, CancelRefused),
                    (named, CancelRefused),
                    (named, Cancelled),
                    (named, Working),
                ],
                "{lookup}"
            );
        }
    }

    #[test]
    fn what_a_venue_does_by_itself_names_an_order_by_its_reference_only() {
        for lookup in [OrderLookup::ByNativeId, OrderLookup::ByClientRef] {
            let mut bench = Bench::with(with_lookup(lookup));
            let ours = bench.place(Buy, 10, "4.10").order_id;
            assert_eq!(bench.at(250).told().len(), 1);
            let owners = OrderId::draw(&mut SeededIds::new(9), TsNs(0)).unwrap();
            let end = OrderEnd::Cancelled;
            for act in [
                Act::OrderEnded { order: ours, end },
                Act::OrderBack(ours),
                Act::UnlistedCode {
                    order: ours,
                    code: "399",
                },
                Act::OwnerPlaced {
                    order: owners,
                    contract: CALL.parse().unwrap(),
                    terms: terms(Sell, 2, "9.00"),
                },
                Act::OrderEnded { order: owners, end },
            ] {
                bench.broker.act(act).unwrap();
            }
            let events = bench.events();
            let names = events.iter().map(|event| match &event.report {
                VenueReport::Order(report) => report.order_id,
                other => panic!("{other:?}"),
            });
            let named = (lookup == OrderLookup::ByClientRef).then_some(ours);
            let names: Vec<_> = names.collect();
            assert_eq!(names, [named, named, named, None, None], "{lookup}");
        }
    }

    #[test]
    fn the_owner_can_trade_at_the_broker() {
        let (mut bench, ours) = working(3);
        let order = OrderId::draw(&mut SeededIds::new(9), TsNs(0)).unwrap();
        let sells = |contract: &str, price| Act::OwnerPlaced {
            order,
            contract: contract.parse().unwrap(),
            terms: terms(Sell, 2, price),
        };
        bench.broker.act(sells(CALL, "4.20")).unwrap();
        let events = bench.events();
        assert_eq!(lines(&events), ["300 order - Working 0/2 SELL @ 4.20"]);
        // Nothing in it says that the engine knows the order.
        let VenueReport::Order(report) = &events[0].report else {
            panic!("{events:?}");
        };
        assert_eq!(report.order_id, None);
        assert_eq!(report.ids.native_order_id, None);
        assert_eq!(report.ids.client_ref, None);
        assert_ne!(report.ids.connection, Some(ours.identity.connection));

        // It fills by the market and by the other acts.
        bench.quote(("4.20", 1), ("4.30", 50));
        assert_eq!(
            bench.trades(),
            [
                "300 exec 2.1 SELL 1 @ 4.20",
                "300 order - Working 1/2 SELL @ 4.20",
            ]
        );
        let fill = fill(1, "4.20");
        bench.broker.act(Act::OrderFilled { order, fill }).unwrap();
        assert_eq!(bench.trades().len(), 2);
        let all = lines(&bench.answer(all_orders("RUN1")));
        assert_eq!(
            all,
            ["550 all orders [order 1 Working 3/10 BUY @ 4.10] \
                 [order - Filled 2/2 SELL @ 4.20]"]
        );
        for refused in [sells("QQQ:QQQ:20261224:500:C", "4.20"), sells(CALL, "4.25")] {
            assert_eq!(bench.broker.act(refused), Err(ActError::NotTradeable));
        }
        bench.at(LAST_TRADE).told();
        let refused = bench.broker.act(sells(CALL, "4.20"));
        assert_eq!(refused, Err(ActError::NotTradeable));
        assert_eq!(bench.told(), NOTHING);
    }

    #[test]
    fn nothing_happens_to_an_order_that_is_not_there() {
        let mut bench = Bench::new();
        let order = bench.new_order().order_id;
        let end = OrderEnd::Cancelled;
        let fill = fill(1, "4.00");
        for act in [
            Act::OrderEnded { order, end },
            Act::OrderBack(order),
            Act::OrderFilled { order, fill },
            Act::UnlistedCode { order, code: "1" },
            Act::OrderReportRepeated { order, before: 0 },
        ] {
            assert_eq!(bench.broker.act(act), Err(ActError::NoSuchOrder));
        }
        assert_eq!(bench.told(), NOTHING);
    }
}
