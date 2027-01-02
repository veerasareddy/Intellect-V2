//! What each of the 73 searches of ADR-0041 ("Verification") holds, in the record's words: where it
//! starts, the set or the row it goes on from, what it adds and takes out, and where it was cut.
//! Each row of `rows.rs` has exactly that: every event the record names, and none that it does not.
//!
//! The record's words are read so:
//! - "an end that the venue reports" (sets P and F) is an expiry. A cancel by the venue is not one:
//!   No. 45 adds it to set P, and an order that works after its end is never searched with it. A
//!   rejection is not one either: a manual trade is never searched with one ("Never searched
//!   together").
//! - A new price is one for the limit exit: it goes where the limit exit goes, and comes back only
//!   where a row names it (Nos. 16, 64, 65 and 71 name the limit exit alone).
//! - "The only exit is a stop" and "the exits are …" take out the other exits: the flatten, the
//!   limit exit and the window. The owner's cancel of a sell is not an exit (No. 71 names it beside
//!   the exits).
//! - A hang is a journal that hangs or fails, with the owner's Resume after it. A lost connection is
//!   also a venue that is not ready when a command would leave. A refused re-check comes with the
//!   submit hold. A change in place can be refused.
//! - Nos. 40 to 42 name no set and go on from No. 18. Nos. 71 to 73 name no set and have only what
//!   they name.
//! - Whether the shields and the owner's orders are set up follows from the set; the record does not
//!   name it, so it is not compared.
use super::super::choose::{RARE, Rare};
use super::Start;
use super::rows::row;
use Rare::*;

type Words = &'static [&'static [Rare]];

const REJECTIONS: &[Rare] = &[Rejected];
const UNLISTED: &[Rare] = &[Unlisted];
const VENUE_CANCEL: &[Rare] = &[VenueCancel];
const EXPIRY: &[Rare] = &[Expiry];
const REFUSED_CANCEL: &[Rare] = &[CancelRefused];
const REFUSED_CHANGE: &[Rare] = &[ChangeRefused];
const LOST_MESSAGES: &[Rare] = &[Lost];
const PRICE: &[Rare] = &[Price];
const STOP: &[Rare] = &[Stop];
const FLATTEN: &[Rare] = &[Flatten];
const LIMIT: &[Rare] = &[Limit];
const NEW_PRICE: &[Rare] = &[NewPrice];
const OWNERS_CANCEL: &[Rare] = &[OwnerCancel];
const RESOLUTION: &[Rare] = &[Resolution];
const POLICY: &[Rare] = &[Policy];
const WINDOW: &[Rare] = &[Window];
const CLOSE: &[Rare] = &[Close];
const LOST_CONNECTION: &[Rare] = &[Connection, NotReady];
const RESTART: &[Rare] = &[Restart];
const HANG: &[Rare] = &[Journal, NoRecord, Resume];
const ACKNOWLEDGEMENT: &[Rare] = &[Acknowledge];
const SALE: &[Rare] = &[Sale];
const RESTS: &[Rare] = &[Rests];
const RECHECK: &[Rare] = &[Recheck, Hold];
const AFTER_ITS_END: &[Rare] = &[WrongEnd];
const EMERGENCY: &[Rare] = &[Emergency];
/// What "the only exit is a stop" takes out.
const OTHER_EXITS: &[Rare] = &[Flatten, Limit, Window];

/// The sets of the record, and the rows that others go on from.
#[derive(Clone, Copy)]
enum Of {
    Base,
    S,
    N,
    B,
    H,
    T,
    P,
    F,
    Nothing,
    As(u32),
}
use Of::*;

const fn start(held: u32, further: u32) -> Start {
    Start {
        held,
        further,
        two: false,
        manual: false,
        in_place: false,
        orders: false,
        holds: false,
    }
}
const ONE: Start = start(1, 0);
const TWO: Start = start(2, 0);
const FURTHER: Start = start(1, 1);
const BEFORE: Start = start(0, 2);
const TRADES: Start = Start { two: true, ..ONE };
const fn manual(start: Start) -> Start {
    Start {
        manual: true,
        ..start
    }
}
const fn in_place(start: Start) -> Start {
    Start {
        in_place: true,
        ..start
    }
}

const NONE: Words = &[];
/// A row: its number, its start, what it goes on from, adds and takes out, and its cut.
type Named = (u32, Start, Of, Words, Words, Option<usize>);
#[rustfmt::skip]
const RECORD: &[Named] = &[
    (1, ONE, S, NONE, NONE, None),
    (2, ONE, As(1), &[POLICY, ACKNOWLEDGEMENT], NONE, None),
    (3, Start { holds: true, ..ONE }, As(1), &[POLICY], NONE, None),
    (4, ONE, As(1), &[UNLISTED], &[RESOLUTION, RESTART, LOST_CONNECTION, CLOSE], None),
    (5, ONE, S, &[HANG], &[LIMIT, WINDOW, CLOSE], None),
    (6, ONE, Base, &[HANG, LIMIT, POLICY], &[ACKNOWLEDGEMENT, UNLISTED, WINDOW, CLOSE, RESOLUTION,
        PRICE, VENUE_CANCEL, REFUSED_CANCEL, LOST_CONNECTION], None),
    (7, ONE, H, &[HANG, SALE], NONE, None),
    (8, ONE, H, &[HANG, RESTS], NONE, None),
    (9, TWO, N, NONE, &[WINDOW], None),
    (10, in_place(TWO), N, NONE, &[WINDOW, LIMIT], None),
    (11, FURTHER, N, NONE, &[WINDOW], None),
    (12, in_place(FURTHER), As(11), NONE, &[LIMIT], None),
    (13, ONE, N, &[SALE], NONE, None),
    (14, ONE, N, &[RESTS], NONE, None),
    (15, TWO, N, &[RESTS], &[OTHER_EXITS, WINDOW, PRICE], None),
    (16, TWO, As(15), &[RECHECK, FLATTEN, LIMIT], &[REJECTIONS, VENUE_CANCEL, REFUSED_CANCEL], None),
    (17, ONE, S, &[RECHECK], &[RESOLUTION, RESTART, CLOSE], None),
    (18, ONE, B, &[AFTER_ITS_END], NONE, None),
    (19, ONE, As(18), &[RESTART], &[OWNERS_CANCEL, NEW_PRICE], None),
    (20, TRADES, T, &[STOP, WINDOW], &[FLATTEN, LIMIT], None),
    (21, TRADES, T, &[STOP, OWNERS_CANCEL], &[OTHER_EXITS, REJECTIONS], None),
    (22, TRADES, T, &[SALE], &[OTHER_EXITS, REJECTIONS], None),
    (23, TRADES, As(22), &[RESTS], &[SALE], None),
    (24, ONE, H, &[HANG, WINDOW, CLOSE], &[OWNERS_CANCEL], None),
    (25, FURTHER, H, &[HANG], &[OWNERS_CANCEL], None),
    (26, ONE, H, &[HANG, AFTER_ITS_END], &[OWNERS_CANCEL, REJECTIONS, LOST_MESSAGES], None),
    (27, ONE, N, &[SALE, RECHECK], &[WINDOW, PRICE], None),
    (28, TWO, N, &[SALE, RESTS], &[OTHER_EXITS, WINDOW, PRICE], None),
    (29, ONE, B, &[SALE, AFTER_ITS_END], &[NEW_PRICE], None),
    (30, TWO, S, NONE, NONE, Some(1_200_001)),
    (31, in_place(TWO), S, NONE, &[RESOLUTION, WINDOW, CLOSE], Some(1_200_001)),
    (32, FURTHER, S, NONE, NONE, Some(1_200_002)),
    (33, in_place(FURTHER), S, NONE, &[RESOLUTION, RESTART, WINDOW, CLOSE], Some(1_200_005)),
    (34, ONE, S, &[SALE], NONE, Some(1_200_002)),
    (35, TWO, N, &[SALE], &[WINDOW], Some(1_200_002)),
    (36, ONE, S, &[RESTS], NONE, Some(1_200_001)),
    (37, TWO, N, &[RESTS], &[WINDOW, PRICE], Some(1_200_001)),
    (38, FURTHER, As(37), NONE, NONE, Some(1_200_003)),
    (39, ONE, S, &[RECHECK], NONE, Some(1_200_003)),
    (40, ONE, As(18), &[RESTART, LOST_MESSAGES, REFUSED_CANCEL], NONE, Some(1_200_001)),
    (41, ONE, As(18), &[RESTART, POLICY], NONE, Some(1_200_004)),
    (42, TWO, As(18), NONE, NONE, Some(1_200_001)),
    (43, TRADES, T, &[FLATTEN, LIMIT, OWNERS_CANCEL], &[WINDOW, REJECTIONS], Some(1_000_003)),
    (44, TRADES, T, &[AFTER_ITS_END], &[OTHER_EXITS, REJECTIONS], Some(1_000_001)),
    (45, FURTHER, P, &[RESTART, LOST_MESSAGES, VENUE_CANCEL, REFUSED_CANCEL], NONE, None),
    (46, ONE, P, &[SALE], NONE, None),
    (47, ONE, P, &[RESTS], NONE, None),
    (48, TWO, P, NONE, NONE, None),
    (49, ONE, P, &[RECHECK], NONE, None),
    (50, ONE, P, &[AFTER_ITS_END], NONE, None),
    (51, FURTHER, P, &[SALE, RESTART], &[NEW_PRICE], None),
    (52, FURTHER, P, &[AFTER_ITS_END], &[FLATTEN, NEW_PRICE], None),
    (53, manual(FURTHER), As(45), NONE, NONE, None),
    (54, manual(BEFORE), P, &[SALE, RESTART], &[NEW_PRICE], None),
    (55, manual(FURTHER), P, &[RESTS], NONE, None),
    (56, manual(FURTHER), P, &[RECHECK], NONE, None),
    (57, manual(FURTHER), As(52), NONE, NONE, None),
    (58, BEFORE, P, &[RESTART], NONE, None),
    (59, manual(BEFORE), As(58), NONE, NONE, None),
    (60, BEFORE, As(58), &[AFTER_ITS_END], &[RESTART, FLATTEN, NEW_PRICE], None),
    (61, BEFORE, F, NONE, NONE, None),
    (62, FURTHER, F, &[SALE, RESTART, FLATTEN, OWNERS_CANCEL], NONE, None),
    (63, FURTHER, F, &[RESTS], NONE, None),
    (64, FURTHER, F, &[POLICY, FLATTEN, LIMIT, OWNERS_CANCEL], NONE, None),
    (65, ONE, As(64), &[SALE], NONE, None),
    (66, FURTHER, F, &[AFTER_ITS_END], NONE, None),
    (67, FURTHER, F, &[RESTART, FLATTEN, OWNERS_CANCEL, EMERGENCY], NONE, None),
    (68, in_place(FURTHER), As(67), &[REFUSED_CHANGE, REFUSED_CANCEL, LOST_MESSAGES],
        &[RESTART, FLATTEN, OWNERS_CANCEL], None),
    (69, FURTHER, F, &[LOST_CONNECTION, EMERGENCY], NONE, None),
    (70, FURTHER, As(69), &[REFUSED_CANCEL], &[LOST_CONNECTION], None),
    (71, FURTHER, Nothing, &[SALE, STOP, FLATTEN, LIMIT, RESTART, OWNERS_CANCEL], NONE, None),
    (72, FURTHER, Nothing, &[SALE, REJECTIONS, STOP, FLATTEN], NONE, None),
    (73, FURTHER, Nothing, &[AFTER_ITS_END, REJECTIONS, STOP], NONE, None),
];

/// Every event of the model, in the order of its number.
const EVERY: [Rare; RARE] = [
    Lost,
    Rejected,
    Unlisted,
    VenueCancel,
    Expiry,
    CancelRefused,
    ChangeRefused,
    WrongEnd,
    NoRecord,
    NotReady,
    Hold,
    Recheck,
    Price,
    Stop,
    Flatten,
    Limit,
    NewPrice,
    OwnerCancel,
    Policy,
    Sale,
    Rests,
    Resolution,
    Window,
    Close,
    Connection,
    Restart,
    Journal,
    Emergency,
    Resume,
    Acknowledge,
];

/// `set` with each of `add` and then without each of `out`; a new price goes with the limit exit.
fn and(mut set: [bool; RARE], add: Words, out: Words) -> [bool; RARE] {
    for it in add.iter().copied().flatten() {
        set[*it as usize] = true;
    }
    for it in out.iter().copied().flatten() {
        set[*it as usize] = false;
    }
    if !set[Limit as usize] {
        set[NewPrice as usize] = false;
    }
    set
}

/// The set of the record, as its bullets under the table of the cut searches say.
fn set(of: Of) -> [bool; RARE] {
    let nothing = [false; RARE];
    match of {
        Base => and(
            nothing,
            &[
                REJECTIONS,
                UNLISTED,
                VENUE_CANCEL,
                REFUSED_CANCEL,
                REFUSED_CHANGE,
                EXPIRY,
                LOST_MESSAGES,
                PRICE,
                STOP,
                FLATTEN,
                LIMIT,
                NEW_PRICE,
                OWNERS_CANCEL,
                RESOLUTION,
                POLICY,
                WINDOW,
                CLOSE,
                LOST_CONNECTION,
                RESTART,
                HANG,
                ACKNOWLEDGEMENT,
            ],
            NONE,
        ),
        S => and(set(Base), NONE, &[HANG, ACKNOWLEDGEMENT, POLICY, UNLISTED]),
        N => and(set(S), NONE, &[RESOLUTION, RESTART, LOST_CONNECTION, CLOSE]),
        B => and(
            set(N),
            NONE,
            &[
                WINDOW,
                PRICE,
                REJECTIONS,
                VENUE_CANCEL,
                REFUSED_CANCEL,
                LOST_MESSAGES,
            ],
        ),
        H => and(
            set(Base),
            NONE,
            &[
                ACKNOWLEDGEMENT,
                LIMIT,
                POLICY,
                UNLISTED,
                WINDOW,
                CLOSE,
                RESOLUTION,
                RESTART,
                PRICE,
                VENUE_CANCEL,
                REFUSED_CANCEL,
                LOST_CONNECTION,
            ],
        ),
        T => and(
            set(N),
            NONE,
            &[PRICE, VENUE_CANCEL, REFUSED_CANCEL, LOST_MESSAGES],
        ),
        P => and(
            nothing,
            &[
                EXPIRY,
                STOP,
                FLATTEN,
                LIMIT,
                NEW_PRICE,
                OWNERS_CANCEL,
                POLICY,
            ],
            NONE,
        ),
        F => and(nothing, &[EXPIRY, STOP, HANG], NONE),
        Nothing => nothing,
        As(no) => named(no),
    }
}

/// What the record names for the search with this number.
fn named(no: u32) -> [bool; RARE] {
    let Some((_, _, of, add, out, _)) = RECORD.iter().find(|it| it.0 == no) else {
        panic!("the record has no search {no}");
    };
    and(set(*of), add, out)
}

/// The names of the events of `set`.
fn names(set: [bool; RARE]) -> Vec<Rare> {
    EVERY.into_iter().filter(|it| set[*it as usize]).collect()
}

#[test]
fn the_rows_have_exactly_what_the_record_names() {
    assert!(EVERY.iter().enumerate().all(|(at, it)| *it as usize == at));
    let numbers: Vec<u32> = RECORD.iter().map(|it| it.0).collect();
    assert_eq!(numbers, (1..=73).collect::<Vec<_>>());
    let of = |it: &Start| {
        (
            it.held,
            it.further,
            it.two,
            it.manual,
            it.in_place,
            it.holds,
        )
    };
    let mut differ = Vec::new();
    for (no, start, _, _, _, cut) in RECORD {
        let row = row(*no);
        let (record, code) = (named(*no), row.rare);
        let more: Vec<_> = names(code)
            .into_iter()
            .filter(|it| !record[*it as usize])
            .collect();
        let fewer: Vec<_> = names(record)
            .into_iter()
            .filter(|it| !code[*it as usize])
            .collect();
        if !more.is_empty() || !fewer.is_empty() {
            differ.push(format!(
                "search {no} has {more:?} beyond the record and lacks {fewer:?}"
            ));
        }
        if of(&row.start) != of(start) {
            differ.push(format!("search {no} starts elsewhere"));
        }
        if row.cut != *cut {
            differ.push(format!("search {no} has the cut {:?}", row.cut));
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}
