//! What the core lends to a step of an account.

use super::{Venue, WAITS, World};
use intellect_core::id::IdSource;
use trading::account::Wiring;
use trading::risk::Now;

/// What becomes of the records that a step makes, as the wiring says it to the account.
#[derive(Clone, Copy)]
pub(super) struct Records {
    pub(super) can_record: bool,
    pub(super) only_less_risk: bool,
    pub(super) is_replaying: bool,
}

pub(super) fn wired<T>(
    world: &World,
    ids: &mut dyn IdSource,
    venue: &mut dyn Venue,
    records: Records,
    act: impl FnOnce(&mut Wiring) -> T,
) -> T {
    act(&mut Wiring {
        ids,
        identify: &mut |order_id| venue.identify(order_id),
        series: &|id, version| world.series(id, version),
        fees: &|underlying| world.fees(world.venue, underlying),
        // The market data have no official close yet.
        official_close: &|_, _| None,
        session: &|underlying, now| world.session(underlying, now),
        capabilities: &world.capabilities,
        cancels_remainder: &|version| world.values.cancels_remainder(version),
        ladder: &|version| world.values.ladder(version),
        qualified_bid: &|contract, ts_ns, mono_ns| {
            world.qualified_bid(contract, Now { ts_ns, mono_ns })
        },
        shield: &|version, shield| world.values.shield(version, shield),
        market_time: &|underlying, from, to| world.market_time(underlying, from, to),
        liquidation_offset: &|version| world.values.liquidation_offset(version),
        holds_to_settlement: &|strategy| world.values.holds(strategy),
        can_record: records.can_record,
        only_less_risk: records.only_less_risk,
        is_replaying: records.is_replaying,
        hang_limit: world.in_force.now().settings().journal_hang_limit_ms,
        waits: WAITS,
    })
}
