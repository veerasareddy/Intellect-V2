//! Whether a quote, or its bid alone, is good enough to act on (08, Quote qualification; 11 §3a).
use super::{Connection, Values, above_zero, age, distance};
use intellect_core::market_types::{FeedEpoch, Quote, QuoteSide, Timed, Unqualified};
use intellect_core::time::TsNs;
use std::time::Duration;
/// Whether a quote is good enough to act on (08, Quote qualification). There is no other test: an
/// entry, a bar and a simulated fill all ask this one.
///
/// Each side needs evidence of its own. Its age counts from the time of the provider, or from the
/// receipt when that was earlier or there is no other. A side that is fresh never makes up for one
/// that is not. Only when neither has come for longer than `max_age` is the quote quiet, and then
/// it stays as good as it was when it came, as long as the feed shows that it lives and nothing has
/// contradicted it.
pub fn qualified(
    values: &Values,
    connection: &Connection,
    now: TsNs,
    max_age: Duration,
) -> Result<(), Unqualified> {
    let quote = values.quote.as_ref().ok_or(Unqualified::Warming)?;
    let sides = both_sides(quote, connection.epoch)?;
    let sized = |side: &Timed<QuoteSide>| side.value.size.is_some_and(|size| size.get() > 0);
    if !sides.iter().all(sized) {
        return Err(Unqualified::ZeroSize);
    }
    if connection.stands != Some(true) {
        return Err(Unqualified::Unconfirmed);
    }
    let [bid, ask] = &sides;
    let [bid_contradicted, ask_contradicted] = values.contradicted;
    let sides = [
        (bid, bid_contradicted, Unqualified::BidStale),
        (ask, ask_contradicted, Unqualified::AskStale),
    ];
    are_current(&sides, connection, now, max_age)
}
/// Whether the bid alone is good enough to price a rung of the stop ladder (REQ-MD-015, 13 §5): what
/// [`qualified`] asks of each side, of the bid side only. A sell is priced from the bid, so the ask
/// is not needed.
pub fn qualified_bid(
    values: &Values,
    connection: &Connection,
    now: TsNs,
    max_age: Duration,
) -> Result<(), Unqualified> {
    let quote = values.quote.as_ref().ok_or(Unqualified::Warming)?;
    let bid = quote.bid.filter(|side| above_zero(side.value.price));
    let bid = bid.ok_or(Unqualified::SideMissing)?;
    if Some(bid.epoch) != connection.epoch {
        return Err(Unqualified::EpochChanged);
    }
    if !bid.value.size.is_some_and(|size| size.get() > 0) {
        return Err(Unqualified::ZeroSize);
    }
    if connection.stands != Some(true) {
        return Err(Unqualified::Unconfirmed);
    }
    let [contradicted, _] = values.contradicted;
    are_current(
        &[(&bid, contradicted, Unqualified::BidStale)],
        connection,
        now,
        max_age,
    )
}
/// Each side is young enough, or all are quiet and the feed shows that it lives.
fn are_current(
    sides: &[(&Timed<QuoteSide>, bool, Unqualified)],
    connection: &Connection,
    now: TsNs,
    max_age: Duration,
) -> Result<(), Unqualified> {
    let recent = |time: TsNs| distance(time, now) <= max_age;
    let quiet = sides.iter().all(|(side, ..)| !recent(side.recv_ts));
    for (side, contradicted, stale) in sides {
        let old = if quiet {
            // As it was at its receipt. A time of the provider long before that shows a feed that
            // lags, and one long after it a clock that is wrong.
            let source = side.source_ts.unwrap_or(side.recv_ts);
            distance(source, side.recv_ts)
        } else {
            age(*side, now)
        };
        if old > max_age || quiet && *contradicted {
            return Err(*stale);
        }
    }
    if quiet && !connection.confirmed.is_some_and(recent) {
        return Err(Unqualified::Unconfirmed);
    }
    Ok(())
}

/// Bid and ask, when both stand in this epoch and do not cross. A price that is not above zero is
/// an offer of nobody.
pub(super) fn both_sides(
    quote: &Quote,
    epoch: Option<FeedEpoch>,
) -> Result<[Timed<QuoteSide>; 2], Unqualified> {
    let offered = |side: Option<Timed<QuoteSide>>| {
        side.filter(|side| above_zero(side.value.price))
            .ok_or(Unqualified::SideMissing)
    };
    let sides @ [bid, ask] = [offered(quote.bid)?, offered(quote.ask)?];
    if sides.iter().any(|side| Some(side.epoch) != epoch) {
        return Err(Unqualified::EpochChanged);
    }
    if bid.value.price > ask.value.price {
        return Err(Unqualified::Crossed);
    }
    Ok(sides)
}
