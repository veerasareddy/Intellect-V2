//! Whether the scope of a setting is flat (18 §Activation). This is the one place that judges it.

use intellect_core::config::{Field, Item};
use intellect_core::scope::{InstrumentId, UnderlyingId, VenueId};

/// Where nothing may be open when a value of the class `NEXT_FLAT` takes effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Platform,
    Venue(VenueId),
    /// At every venue, but only what is on this instrument.
    Instrument(InstrumentId),
}

impl Scope {
    pub fn of(field: &Field<'_>) -> Self {
        let group = field.id.split('.').next();
        match (group, field.items.first()) {
            (Some("venue"), Some(Item::Venue(venue))) => Self::Venue(*venue),
            (Some("instrument"), Some(Item::Instrument(instrument))) => {
                Self::Instrument(*instrument)
            }
            _ => Self::Platform,
        }
    }

    /// Whether an entry there is new exposure in this scope.
    pub fn covers(self, venue: VenueId, underlying: UnderlyingId) -> bool {
        match self {
            Self::Platform => true,
            Self::Venue(own) => own == venue,
            Self::Instrument(own) => own == underlying.into(),
        }
    }

    /// Nothing is open in the scope, and the engine sees that of every venue in it.
    pub fn is_flat(self, seen: &[SeenVenue]) -> bool {
        // By name and never by a wildcard, so that no new venue is forgotten here.
        let venues = match self {
            Self::Venue(own) => vec![own],
            Self::Platform | Self::Instrument(_) => {
                vec![VenueId::Ibkr, VenueId::Tastytrade, VenueId::Sim]
            }
        };
        venues.into_iter().all(|venue| {
            let seen = seen.iter().find(|seen| seen.venue == venue);
            seen.is_some_and(|seen| self.is_flat_at(seen))
        })
    }

    fn is_flat_at(self, seen: &SeenVenue) -> bool {
        let is_empty = |open: &Open| open.as_ref().is_some_and(Vec::is_empty);
        if !seen.is_used && seen.accounts.iter().all(is_empty) {
            return true;
        }
        // It can be on any instrument when the mapping does not know the contract.
        let counts = |on: &Option<UnderlyingId>| on.is_none_or(|on| self.covers(seen.venue, on));
        let nothing_counts =
            |open: &Open| open.as_ref().is_some_and(|open| !open.iter().any(counts));
        seen.agrees && seen.accounts.iter().all(nothing_counts)
    }
}

/// What is open in an account: the underlying of each position of any origin, of each order that
/// works, that is UNKNOWN or that can still bring a late fill, and `None` for a contract that the
/// mapping does not know. The whole is `None` while the engine does not know the account: it is not
/// restored, or its orders are not compared with the venue yet.
pub type Open = Option<Vec<Option<UnderlyingId>>>;

/// What the engine sees of a venue. One that is not in the list is not seen, so it is not flat.
#[derive(Clone, Debug)]
pub struct SeenVenue {
    pub venue: VenueId,
    /// It is linked and enabled. The simulator always is.
    pub is_used: bool,
    /// It is connected and reconciled, and no mismatch is open.
    pub agrees: bool,
    /// One for each account of the venue that the journal knows.
    pub accounts: Vec<Open>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_authority::tests::entry;
    use intellect_core::config::{Defined, Shipped, ValueType, fields};
    use intellect_core::scope::{InstrumentId as On, UnderlyingId as Under, VenueId as At};

    const SPX: Option<Under> = Some(Under::Spx);
    const SPY: Option<Under> = Some(Under::Spy);

    fn seen(venue: VenueId, accounts: &[&[Option<Under>]]) -> SeenVenue {
        SeenVenue {
            venue,
            is_used: true,
            agrees: true,
            accounts: accounts.iter().map(|open| Some(open.to_vec())).collect(),
        }
    }

    /// Each venue with one account and nothing open.
    fn all_flat() -> [SeenVenue; 3] {
        [At::Ibkr, At::Tastytrade, At::Sim].map(|venue| seen(venue, &[&[]]))
    }

    fn scopes() -> [Scope; 5] {
        [
            Scope::Platform,
            Scope::Venue(At::Ibkr),
            Scope::Venue(At::Tastytrade),
            Scope::Instrument(On::Spx),
            Scope::Instrument(On::Spy),
        ]
    }

    fn judged(seen: &[SeenVenue]) -> [bool; 5] {
        scopes().map(|scope| scope.is_flat(seen))
    }

    #[test]
    fn the_scope_is_the_venue_the_instrument_or_the_whole_platform() {
        let ids = [
            "venue.{venue}.port",
            "instrument.{instrument}.window",
            "risk.{instrument}.cap",
            "shield.{shield}.stop",
            "one.price",
        ];
        let manifest = ids.map(|id| entry(id, ValueType::Flag(Shipped::One(true))));
        let fields = fields(&manifest, &Defined::default());
        let scope = |id: &str| {
            let field = fields.iter().find(|field| field.id == id).unwrap();
            Scope::of(field)
        };
        assert_eq!(scope("venue.ibkr.port"), Scope::Venue(At::Ibkr));
        assert_eq!(scope("venue.tastytrade.port"), Scope::Venue(At::Tastytrade));
        assert_eq!(scope("instrument.QQQ.window"), Scope::Instrument(On::Qqq));
        assert_eq!(scope("instrument.VIX.window"), Scope::Instrument(On::Vix));
        // 18 names two groups of ids. Every other field has the widest scope.
        for id in ["risk.SPX.cap", "shield.day.stop", "one.price"] {
            assert_eq!(scope(id), Scope::Platform, "{id}");
        }
    }

    #[test]
    fn t_fsm_235_a_scope_is_flat_only_when_nothing_in_it_is_open() {
        assert_eq!(judged(&all_flat()), [true; 5]);

        let mut one = all_flat();
        one[0] = seen(At::Ibkr, &[&[], &[SPX]]);
        assert_eq!(judged(&one), [false, false, true, false, true]);
        // A contract that nobody knows can be on any instrument.
        one[0] = seen(At::Ibkr, &[&[None]]);
        assert_eq!(judged(&one), [false, false, true, false, false]);
        // A simulated position counts, except for a venue.
        let mut simulated = all_flat();
        simulated[2] = seen(At::Sim, &[&[SPY]]);
        assert_eq!(judged(&simulated), [false, true, true, true, false]);
    }

    #[test]
    fn t_fsm_235_what_the_engine_cannot_see_is_not_flat() {
        assert_eq!(judged(&[]), [false; 5]);
        let [ibkr, tastytrade, sim] = all_flat();
        let seen = [ibkr.clone(), sim.clone()];
        assert_eq!(judged(&seen), [false, true, false, false, false]);

        let not_agreeing = SeenVenue {
            agrees: false,
            ..tastytrade.clone()
        };
        let seen = [ibkr.clone(), not_agreeing, sim.clone()];
        assert_eq!(judged(&seen), [false, true, false, false, false]);

        let not_restored = SeenVenue {
            accounts: vec![Some(vec![]), None],
            ..tastytrade
        };
        let seen = [ibkr, not_restored, sim];
        assert_eq!(judged(&seen), [false, true, false, false, false]);
    }

    /// 18: out of scope, unless the journal holds something that is open there.
    #[test]
    fn t_fsm_235_a_venue_that_is_not_used_counts_only_with_something_open_there() {
        let [ibkr, tastytrade, sim] = all_flat();
        let unused = |accounts| SeenVenue {
            is_used: false,
            agrees: false,
            accounts,
            ..tastytrade.clone()
        };
        let judged = |accounts| judged(&[ibkr.clone(), unused(accounts), sim.clone()]);
        assert_eq!(judged(vec![]), [true; 5]);
        assert_eq!(judged(vec![Some(vec![])]), [true; 5]);
        assert_eq!(judged(vec![None]), [false, true, false, false, false]);
        // With a position on SPX it is in scope, and nothing says that it holds no SPY.
        let one = vec![Some(vec![SPX])];
        assert_eq!(judged(one), [false, true, false, false, false]);
    }

    #[test]
    fn an_entry_is_new_exposure_in_every_scope_that_covers_its_venue_or_its_underlying() {
        let covering = |venue, underlying| scopes().map(|scope| scope.covers(venue, underlying));
        let there = covering(At::Ibkr, Under::Spy);
        assert_eq!(there, [true, true, false, false, true]);
        let there = covering(At::Sim, Under::Spx);
        assert_eq!(there, [true, false, false, true, false]);
        // No order can name the VIX.
        assert!(!Scope::Instrument(On::Vix).covers(At::Ibkr, Under::Qqq));
    }
}
