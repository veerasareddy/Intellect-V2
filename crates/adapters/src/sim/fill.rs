//! The one fill model (33 §2, REQ-RSH-001): whether an order fills on what the market shows, at what
//! price, and how much of it. It reads quotes and never bars. When an order reaches the market is
//! for the simulated broker to say.

use intellect_core::contract::TickGrid;
use intellect_core::enums::Side;
use intellect_core::fees::Fill;
use intellect_core::market_types::{OptionState, QuoteSide, Timed};
use intellect_core::num::{Px, Qty};
use intellect_core::signal_types::OrderPrice;

/// An order that works, as far as the model asks for it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Open {
    pub side: Side,
    pub price: OrderPrice,
    /// What has not filled yet.
    pub left: Qty,
    /// It did not reach the market just now. A limit order that rests pays its own limit; one that
    /// comes to a price that is there already pays that price and the slippage.
    pub rests: bool,
}

/// What the market shows of one contract, and what is left of it.
#[derive(Debug, Default)]
pub(super) struct Shown {
    qualified: bool,
    bid: Level,
    ask: Level,
}

/// One side of the quote. What an order took from it is gone until the feed sends the side again.
#[derive(Debug, Default)]
struct Level {
    /// The last one that was shown. It is remembered when the side goes, because the same one can
    /// come back: a replay gives it again after a gap (10 §9).
    side: Option<Timed<QuoteSide>>,
    is_there: bool,
    taken: i64,
}

impl Shown {
    /// Takes over a snapshot. Only `market` judges a quote, so its verdict counts until the next.
    pub fn update(&mut self, state: &OptionState) {
        self.qualified = state.qualified.is_ok();
        self.bid.update(state.quote.bid);
        self.ask.update(state.quote.ask);
    }

    /// What fills of an order now, if anything.
    pub fn fill(&self, order: &Open, grid: &TickGrid, slippage_ticks: u32) -> Option<Fill> {
        let level = match order.side {
            Side::Buy => &self.ask,
            Side::Sell => &self.bid,
        };
        let is_good = self.qualified && level.is_there;
        let side = level.side.filter(|_| is_good)?.value;
        // A size that the feed did not send was not shown.
        let left = side.size?.get().checked_sub(level.taken)?;
        let qty = Qty::new(left).min(order.left);
        let px = price(order, side.price, grid, slippage_ticks)?;
        (qty.get() > 0).then_some(Fill { qty, px })
    }

    /// An order took so many contracts from the side that it trades with.
    pub fn take(&mut self, side: Side, qty: Qty) {
        let level = match side {
            Side::Buy => &mut self.ask,
            Side::Sell => &mut self.bid,
        };
        level.taken = level.taken.saturating_add(qty.get());
    }
}

impl Level {
    /// A side that comes again as it was is the same update, and shows nothing new.
    fn update(&mut self, side: Option<Timed<QuoteSide>>) {
        self.is_there = side.is_some();
        if self.is_there && self.side != side {
            (self.side, self.taken) = (side, 0);
        }
    }
}

/// The price at which an order trades with a side that shows this price.
fn price(order: &Open, shown: Px, grid: &TickGrid, slippage_ticks: u32) -> Option<Px> {
    // Nobody bids less than one step, so a price below it is none.
    if shown < grid.tiers().first()?.tick {
        return None;
    }
    match (order.price, order.side) {
        (OrderPrice::Limit(limit), Side::Buy) if shown > limit => None,
        (OrderPrice::Limit(limit), Side::Sell) if shown < limit => None,
        (OrderPrice::Limit(limit), _) if order.rests => Some(limit),
        (OrderPrice::Limit(limit), Side::Buy) => {
            Some(slipped_up(shown, grid, slippage_ticks)?.min(limit))
        }
        (OrderPrice::Limit(limit), Side::Sell) => {
            Some(slipped_down(shown, grid, slippage_ticks)?.max(limit))
        }
        (OrderPrice::Market, Side::Buy) => slipped_up(shown, grid, slippage_ticks),
        (OrderPrice::Market, Side::Sell) => slipped_down(shown, grid, slippage_ticks),
    }
}

/// So many steps above a price. One that lies between two steps counts as the upper of them.
fn slipped_up(shown: Px, grid: &TickGrid, steps: u32) -> Option<Px> {
    let mut px = grid.up(shown)?;
    for _ in 0..steps {
        px = grid.up(Px::from_micros(px.micros().checked_add(1)?))?;
    }
    Some(px)
}

/// So many steps below a price, and never below zero.
fn slipped_down(shown: Px, grid: &TickGrid, steps: u32) -> Option<Px> {
    let mut px = grid.down(shown)?;
    for _ in 0..steps {
        if px.micros() <= 0 {
            break;
        }
        px = grid.down(Px::from_micros(px.micros() - 1))?;
    }
    Some(px)
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::contract::TickTier;
    use intellect_core::enums::Side::{Buy, Sell};
    use intellect_core::market_types::{FeedEpoch, HistoryState, Quote, Unqualified};
    use intellect_core::signal_types::OrderPrice::{Limit, Market};
    use intellect_core::time::TsNs;

    fn px(text: &str) -> Px {
        text.parse().unwrap()
    }

    /// Steps of 0.05 below 3.00 and of 0.10 from there on, as SPXW has them.
    fn grid() -> TickGrid {
        let tier = |below: Option<&str>, tick| TickTier {
            below: below.map(px),
            tick: px(tick),
        };
        TickGrid::new(vec![tier(Some("3.00"), "0.05"), tier(None, "0.10")]).unwrap()
    }

    fn side(price: &str, size: Option<i64>, at: i64) -> Option<Timed<QuoteSide>> {
        Some(Timed {
            value: QuoteSide {
                price: px(price),
                size: size.map(Qty::new),
            },
            source_ts: None,
            recv_ts: TsNs(at),
            epoch: FeedEpoch(1),
            seq: None,
        })
    }

    fn state(bid: Option<Timed<QuoteSide>>, ask: Option<Timed<QuoteSide>>) -> OptionState {
        OptionState {
            contract: "SPXW:SPX:20261224:5900:C".parse().unwrap(),
            quote: Quote { bid, ask },
            qualified: Ok(()),
            bid_qualified: Ok(()),
            last: None,
            greeks: None,
            open_interest: None,
            history: HistoryState::Complete,
            charts: Vec::new(),
        }
    }

    /// 100 contracts on each side.
    fn shown(bid: &str, ask: &str) -> Shown {
        let mut shown = Shown::default();
        shown.update(&state(side(bid, Some(100), 1), side(ask, Some(100), 1)));
        shown
    }

    fn arrives(side: Side, price: OrderPrice) -> Open {
        Open {
            side,
            price,
            left: Qty::new(10),
            rests: false,
        }
    }

    fn rests(side: Side, price: OrderPrice) -> Open {
        Open {
            rests: true,
            ..arrives(side, price)
        }
    }

    fn price(shown: &Shown, order: &Open, slippage_ticks: u32) -> Option<String> {
        let fill = shown.fill(order, &grid(), slippage_ticks);
        fill.map(|fill| fill.px.to_string())
    }

    fn at(text: &str) -> Option<String> {
        Some(px(text).to_string())
    }

    #[test]
    fn t_rsh_001_nothing_fills_on_a_quote_that_is_not_qualified() {
        for order in [
            arrives(Buy, Market),
            arrives(Buy, Limit(px("4.10"))),
            rests(Buy, Limit(px("4.10"))),
            arrives(Sell, Market),
            arrives(Sell, Limit(px("4.00"))),
            rests(Sell, Limit(px("4.00"))),
        ] {
            let mut shown = Shown::default();
            assert_eq!(price(&shown, &order, 0), None, "{order:?}");
            let mut state = state(side("4.00", Some(100), 1), side("4.10", Some(100), 1));
            for reason in [
                Unqualified::Warming,
                Unqualified::SideMissing,
                Unqualified::Crossed,
                Unqualified::ZeroSize,
                Unqualified::BidStale,
                Unqualified::AskStale,
                Unqualified::EpochChanged,
                Unqualified::Unconfirmed,
            ] {
                state.qualified = Err(reason);
                shown.update(&state);
                assert_eq!(price(&shown, &order, 0), None, "{order:?} {reason}");
            }
            // The same quote, and nothing but the verdict is another one.
            state.qualified = Ok(());
            shown.update(&state);
            assert!(price(&shown, &order, 0).is_some(), "{order:?}");
            state.qualified = Err(Unqualified::AskStale);
            shown.update(&state);
            assert_eq!(price(&shown, &order, 0), None, "{order:?}");
        }
    }

    #[test]
    fn t_rsh_001_a_marketable_buy_pays_the_ask_and_the_slippage() {
        for (ask, ticks, paid) in [
            ("4.10", 0, "4.10"),
            ("4.10", 1, "4.20"),
            ("4.10", 3, "4.40"),
            ("2.90", 1, "2.95"),
            // Over the bound, where the steps grow.
            ("2.95", 1, "3.00"),
            ("2.95", 2, "3.10"),
            ("3.00", 1, "3.10"),
            // A price between two steps counts as the worse of them.
            ("4.13", 0, "4.20"),
            ("4.13", 1, "4.30"),
        ] {
            let shown = shown("0.05", ask);
            let far = Limit(px("9.00"));
            assert_eq!(price(&shown, &arrives(Buy, Market), ticks), at(paid));
            assert_eq!(price(&shown, &arrives(Buy, far), ticks), at(paid));
            // A market order has no limit at which it could rest.
            assert_eq!(price(&shown, &rests(Buy, Market), ticks), at(paid));
        }
    }

    #[test]
    fn t_rsh_001_a_marketable_sale_gets_the_bid_less_the_slippage() {
        for (bid, ticks, paid) in [
            ("4.00", 0, "4.00"),
            ("4.00", 1, "3.90"),
            ("4.00", 3, "3.70"),
            ("3.10", 1, "3.00"),
            ("3.10", 2, "2.95"),
            ("3.00", 1, "2.95"),
            ("4.07", 0, "4.00"),
            ("4.07", 1, "3.90"),
            // Down to nothing, and nobody pays for being rid of it.
            ("0.10", 1, "0.05"),
            ("0.10", 2, "0.00"),
            ("0.05", 1, "0.00"),
            ("0.05", 9, "0.00"),
        ] {
            let shown = shown(bid, "9.00");
            assert_eq!(price(&shown, &arrives(Sell, Market), ticks), at(paid));
            assert_eq!(price(&shown, &rests(Sell, Market), ticks), at(paid));
            // The least limit that an order can have still holds.
            let (near, least) = (Limit(px("0.05")), px(paid).max(px("0.05")));
            let paid = Some(least.to_string());
            assert_eq!(price(&shown, &arrives(Sell, near), ticks), paid);
        }
    }

    #[test]
    fn t_rsh_001_the_slippage_never_goes_beyond_the_limit() {
        let shown = shown("4.00", "4.10");
        let buy = |limit| arrives(Buy, Limit(px(limit)));
        assert_eq!(price(&shown, &buy("4.10"), 2), at("4.10"));
        assert_eq!(price(&shown, &buy("4.20"), 2), at("4.20"));
        assert_eq!(price(&shown, &buy("4.30"), 2), at("4.30"));
        assert_eq!(price(&shown, &buy("4.40"), 2), at("4.30"));
        let sell = |limit| arrives(Sell, Limit(px(limit)));
        assert_eq!(price(&shown, &sell("4.00"), 2), at("4.00"));
        assert_eq!(price(&shown, &sell("3.90"), 2), at("3.90"));
        assert_eq!(price(&shown, &sell("3.80"), 2), at("3.80"));
        assert_eq!(price(&shown, &sell("3.70"), 2), at("3.80"));
    }

    #[test]
    fn t_rsh_001_an_order_that_rests_fills_at_its_limit_when_the_quote_reaches_it() {
        let shown = shown("4.00", "4.10");
        for ticks in [0, 2] {
            let buy = |limit| rests(Buy, Limit(px(limit)));
            assert_eq!(price(&shown, &buy("4.10"), ticks), at("4.10"));
            // The better price of the market is not taken.
            assert_eq!(price(&shown, &buy("4.50"), ticks), at("4.50"));
            let sell = |limit| rests(Sell, Limit(px(limit)));
            assert_eq!(price(&shown, &sell("4.00"), ticks), at("4.00"));
            assert_eq!(price(&shown, &sell("3.50"), ticks), at("3.50"));
        }
    }

    #[test]
    fn t_rsh_001_nothing_fills_between_the_bid_and_the_ask() {
        let shown = shown("4.00", "5.00");
        for limit in ["4.10", "4.50", "4.90"] {
            let limit = Limit(px(limit));
            for order in [
                arrives(Buy, limit),
                rests(Buy, limit),
                arrives(Sell, limit),
                rests(Sell, limit),
            ] {
                assert_eq!(price(&shown, &order, 0), None, "{order:?}");
            }
        }
        // Outside of them neither, on the side where nobody stands.
        assert_eq!(price(&shown, &arrives(Buy, Limit(px("4.00"))), 0), None);
        assert_eq!(price(&shown, &arrives(Sell, Limit(px("5.00"))), 0), None);
    }

    #[test]
    fn t_rsh_001_no_price_is_better_than_the_side_that_is_shown() {
        // Every pair of steps up to 4.00, every limit, both ways to stand.
        let steps: Vec<Px> = (0..=80)
            .filter_map(|step| {
                let price = Px::from_micros(step * 50_000);
                (grid().down(price) == Some(price)).then_some(price)
            })
            .collect();
        let mut fills = 0;
        for bid in &steps {
            for ask in steps.iter().filter(|ask| *ask >= bid) {
                let shown = shown(&bid.to_string(), &ask.to_string());
                // A limit of zero is no limit that the simulated broker accepts.
                for limit in &steps[1..] {
                    for rests in [false, true] {
                        let order = |side| Open {
                            rests,
                            ..arrives(side, Limit(*limit))
                        };
                        if let Some(fill) = shown.fill(&order(Buy), &grid(), 1) {
                            assert!(fill.px >= *ask && fill.px <= *limit);
                            fills += 1;
                        }
                        if let Some(fill) = shown.fill(&order(Sell), &grid(), 1) {
                            assert!(fill.px <= *bid && fill.px >= *limit);
                            fills += 1;
                        }
                    }
                }
            }
        }
        assert!(fills > 1_000);
    }

    #[test]
    fn t_rsh_001_no_more_fills_than_is_shown() {
        let mut shown = Shown::default();
        let mut quote = state(side("4.00", Some(3), 1), side("4.10", Some(7), 1));
        shown.update(&quote);
        let qty = |shown: &Shown, side| {
            let fill = shown.fill(&arrives(side, Market), &grid(), 0);
            fill.map_or(0, |fill| fill.qty.get())
        };
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (3, 7));
        // What one order took is gone for the next one, also when the same side comes again.
        shown.take(Buy, Qty::new(5));
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (3, 2));
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (3, 2));
        shown.take(Buy, Qty::new(2));
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (3, 0));
        // The other side changed. This one did not.
        quote.quote.bid = side("4.00", Some(20), 2);
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (10, 0));
        // It came again with the same values at another time, so it is an update.
        quote.quote.ask = side("4.10", Some(7), 2);
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (10, 7));
        shown.take(Sell, Qty::new(20));
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (0, 7));
        // Nothing comes back when the quote was not good enough for a while.
        shown.take(Buy, Qty::new(7));
        quote.qualified = Err(Unqualified::BidStale);
        shown.update(&quote);
        quote.qualified = Ok(());
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (0, 0));
        // Nor when the side was gone, as a replay has it after a gap (10 §9).
        let whole = quote.quote;
        quote.quote = Quote {
            bid: None,
            ask: None,
        };
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (0, 0));
        quote.quote = whole;
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (0, 0));
        // What comes then is new.
        quote.quote.ask = side("4.10", Some(7), 3);
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (0, 7));
        // So is a side that was gone and comes back as it was, but at another time.
        shown.take(Buy, Qty::new(7));
        quote.quote.ask = None;
        shown.update(&quote);
        quote.quote.ask = side("4.10", Some(7), 4);
        shown.update(&quote);
        assert_eq!((qty(&shown, Sell), qty(&shown, Buy)), (0, 7));
    }

    #[test]
    fn t_rsh_001_two_updates_of_one_moment_are_two() {
        let first = side("4.10", Some(7), 1).unwrap();
        for next in [
            Timed {
                seq: Some(2),
                ..first
            },
            Timed {
                source_ts: Some(TsNs(0)),
                ..first
            },
            Timed {
                epoch: FeedEpoch(2),
                ..first
            },
            Timed {
                value: side("4.20", Some(7), 1).unwrap().value,
                ..first
            },
        ] {
            let mut shown = Shown::default();
            shown.update(&state(None, Some(first)));
            shown.take(Buy, Qty::new(7));
            assert_eq!(price(&shown, &arrives(Buy, Market), 0), None);
            shown.update(&state(None, Some(next)));
            let fill = shown.fill(&arrives(Buy, Market), &grid(), 0);
            assert_eq!(fill.map(|fill| fill.qty), Some(Qty::new(7)), "{next:?}");
        }
    }

    #[test]
    fn t_rsh_001_nothing_fills_on_a_side_without_a_price_or_a_size() {
        for none in [None, side("4.00", None, 1), side("4.00", Some(0), 1)] {
            let mut shown = Shown::default();
            shown.update(&state(none, none));
            assert_eq!(price(&shown, &arrives(Buy, Market), 0), None);
            assert_eq!(price(&shown, &arrives(Sell, Market), 0), None);
        }
        // Of a side that has gone nothing is there any more, whatever it showed.
        let mut gone = shown("4.00", "4.10");
        assert_eq!(price(&gone, &arrives(Buy, Market), 0), at("4.10"));
        gone.update(&state(None, None));
        assert_eq!(price(&gone, &arrives(Buy, Market), 0), None);
        assert_eq!(price(&gone, &arrives(Sell, Market), 0), None);
        // An option that nobody wants has a bid of zero, and one below a step is no price.
        for bid in ["0.00", "0.04"] {
            let shown = shown(bid, bid);
            assert_eq!(price(&shown, &arrives(Sell, Market), 0), None);
            assert_eq!(price(&shown, &arrives(Buy, Market), 0), None);
        }
    }
}
