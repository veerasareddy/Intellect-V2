//! The 73 numbered searches of ADR-0041 ("Verification"), each with its start and its set.
//!
//! The sets are those of the record. What the account here cannot be told apart is said where the
//! set is made: a position snapshot can always answer, so a row that names it differs from its
//! neighbour only in the sale. A sale at the broker fills at once, as far as something is held; a
//! sell that the owner rests there fills later or is cancelled.
use super::super::choose::{RARE, Rare};
use super::{Move, Row, Start, search};
use Rare::*;

/// A stop that is breached again is one more stop.
const BASE: &[Rare] = &[
    Rejected,
    Unlisted,
    VenueCancel,
    Expiry,
    CancelRefused,
    ChangeRefused,
    Lost,
    Price,
    Stop,
    Flatten,
    Limit,
    NewPrice,
    OwnerCancel,
    Resolution,
    Policy,
    Window,
    Close,
    Connection,
    NotReady,
    Restart,
    Journal,
    NoRecord,
    Resume,
    Acknowledge,
];
/// The base set without a hang, the owner's acknowledgement, a policy change and an unlisted code.
const S_OUT: &[Rare] = &[Journal, NoRecord, Resume, Acknowledge, Policy, Unlisted];
/// Set S without a resolution, a restart, a lost connection and the close.
const N_OUT: &[Rare] = &[Resolution, Restart, Connection, NotReady, Close];
/// Set N without the window, a price change, rejections, a cancel by the venue, a refused cancel and
/// lost messages.
const B_OUT: &[Rare] = &[Window, Price, Rejected, VenueCancel, CancelRefused, Lost];
/// The base set without the owner's acknowledgement, limit exit and policy change, an unlisted code,
/// the window, the close, a resolution, a restart, a price change, a cancel by the venue, a refused
/// cancel and a lost connection.
const H_OUT: &[Rare] = &[
    Acknowledge,
    Limit,
    NewPrice,
    Policy,
    Unlisted,
    Window,
    Close,
    Resolution,
    Restart,
    Price,
    VenueCancel,
    CancelRefused,
    Connection,
    NotReady,
];
/// Set N without a price change, a cancel by the venue, a refused cancel and lost messages.
const T_OUT: &[Rare] = &[Price, VenueCancel, CancelRefused, Lost];
/// Fills, an end that the venue reports, a stop, a flatten, a limit exit, a new price for it, the
/// owner's cancel and a policy change.
const P: &[Rare] = &[
    VenueCancel,
    Expiry,
    Rejected,
    Stop,
    Flatten,
    Limit,
    NewPrice,
    OwnerCancel,
    Policy,
];
/// Fills, an end that the venue reports, a stop, a journal that hangs or fails, and Resume.
const F: &[Rare] = &[
    VenueCancel,
    Expiry,
    Rejected,
    Stop,
    Journal,
    NoRecord,
    Resume,
];
/// A limit exit and its new price.
const LIMIT: &[Rare] = &[Limit, NewPrice];
const SALE: &[Rare] = &[Sale];
const RESTS: &[Rare] = &[Rests];
const RECHECK: &[Rare] = &[Recheck, Hold];
const AFTER_ITS_END: &[Rare] = &[WrongEnd];

const ONE: Start = Start {
    held: 1,
    further: 0,
    two: false,
    manual: false,
    in_place: false,
    orders: false,
    holds: false,
};
const TWO: Start = Start { held: 2, ..ONE };
const FURTHER: Start = Start { further: 1, ..ONE };
const BEFORE: Start = Start {
    held: 0,
    further: 2,
    ..ONE
};
const TRADES: Start = Start { two: true, ..ONE };

/// A set as the union of `sets`, without each of `out`.
fn of(sets: &[&[Rare]], out: &[&[Rare]]) -> [bool; RARE] {
    and([false; RARE], sets, out)
}

/// `set` with each of `add`, and then without each of `out`.
fn and(mut set: [bool; RARE], add: &[&[Rare]], out: &[&[Rare]]) -> [bool; RARE] {
    for it in add.iter().copied().flatten() {
        set[*it as usize] = true;
    }
    for it in out.iter().copied().flatten() {
        set[*it as usize] = false;
    }
    set
}

const fn cut(start: Start, rare: [bool; RARE], cut: usize) -> Row {
    Row {
        start,
        rare,
        cut: Some(cut),
    }
}

const fn whole(start: Start, rare: [bool; RARE]) -> Row {
    Row {
        start,
        rare,
        cut: None,
    }
}

/// The row of the record with this number.
pub(super) fn row(no: u32) -> Row {
    // What a row adds comes after what its set leaves out.
    let set_s = of(&[BASE], &[S_OUT]);
    let set_n = and(set_s, &[], &[N_OUT]);
    let set_b = and(set_n, &[], &[B_OUT]);
    let set_h = of(&[BASE], &[H_OUT]);
    let set_t = and(set_n, &[], &[T_OUT]);
    let s = |add: &[&[Rare]], out: &[&[Rare]]| and(set_s, add, out);
    let n = |add: &[&[Rare]], out: &[&[Rare]]| and(set_n, add, out);
    let b = |add: &[&[Rare]], out: &[&[Rare]]| and(set_b, add, out);
    let h = |add: &[&[Rare]], out: &[&[Rare]]| and(set_h, add, out);
    let t = |add: &[&[Rare]], out: &[&[Rare]]| and(set_t, add, out);
    let p = |add: &[&[Rare]], out: &[&[Rare]]| of(&[&[P], add].concat(), out);
    let f = |add: &[&[Rare]], out: &[&[Rare]]| of(&[&[F], add].concat(), out);
    let with = |start: Start, rare: [bool; RARE]| Start {
        orders: [Flatten, Limit, OwnerCancel, Policy, Window]
            .iter()
            .any(|it| rare[*it as usize]),
        ..start
    };
    let manual = |start: Start| Start {
        manual: true,
        ..start
    };
    let in_place = |start: Start| Start {
        in_place: true,
        ..start
    };
    let rows = |start: Start, rare| whole(with(start, rare), rare);
    let cuts = |start: Start, rare, at| cut(with(start, rare), rare, at);
    let stop_only = &[Flatten, Limit, NewPrice, Window][..];
    match no {
        1 => rows(ONE, s(&[], &[])),
        2 => rows(ONE, s(&[&[Policy, Acknowledge]], &[])),
        3 => rows(Start { holds: true, ..ONE }, s(&[&[Policy]], &[])),
        4 => rows(
            ONE,
            s(
                &[&[Unlisted]],
                &[&[Resolution, Restart, Connection, NotReady, Close]],
            ),
        ),
        5 => rows(
            ONE,
            s(&[&[Journal, NoRecord, Resume]], &[LIMIT, &[Window, Close]]),
        ),
        6 => rows(
            ONE,
            of(
                &[BASE],
                &[&[
                    Acknowledge,
                    Unlisted,
                    Window,
                    Close,
                    Resolution,
                    Price,
                    VenueCancel,
                    CancelRefused,
                    Connection,
                    NotReady,
                ]],
            ),
        ),
        7 => rows(ONE, h(&[SALE], &[])),
        8 => rows(ONE, h(&[RESTS], &[])),
        9 => rows(TWO, n(&[], &[&[Window]])),
        10 => rows(in_place(TWO), n(&[], &[&[Window], LIMIT])),
        11 => rows(FURTHER, n(&[], &[&[Window]])),
        12 => rows(in_place(FURTHER), n(&[], &[&[Window], LIMIT])),
        13 => rows(ONE, n(&[SALE], &[])),
        14 => rows(ONE, n(&[RESTS], &[])),
        15 => rows(TWO, n(&[RESTS], &[stop_only, &[Price]])),
        16 => rows(
            TWO,
            n(
                &[RESTS, RECHECK, &[Flatten, Limit]],
                &[&[
                    Window,
                    Price,
                    NewPrice,
                    Rejected,
                    VenueCancel,
                    CancelRefused,
                ]],
            ),
        ),
        17 => rows(ONE, s(&[RECHECK], &[&[Resolution, Restart, Close]])),
        18 => rows(ONE, b(&[AFTER_ITS_END], &[])),
        19 => rows(
            ONE,
            b(&[AFTER_ITS_END, &[Restart]], &[&[OwnerCancel, NewPrice]]),
        ),
        20 => rows(TRADES, t(&[], &[&[Flatten, Limit, NewPrice]])),
        21 => rows(TRADES, t(&[], &[stop_only, &[Rejected]])),
        22 => rows(TRADES, t(&[SALE], &[stop_only, &[Rejected]])),
        23 => rows(TRADES, t(&[RESTS], &[stop_only, &[Rejected]])),
        24 => rows(ONE, h(&[&[Window, Close]], &[&[OwnerCancel]])),
        25 => rows(FURTHER, h(&[], &[&[OwnerCancel]])),
        26 => rows(ONE, h(&[AFTER_ITS_END], &[&[OwnerCancel, Rejected, Lost]])),
        27 => rows(ONE, n(&[SALE, RECHECK], &[&[Window, Price]])),
        28 => rows(TWO, n(&[SALE, RESTS], &[stop_only, &[Price]])),
        29 => rows(ONE, b(&[SALE, AFTER_ITS_END], &[&[NewPrice]])),
        30 => cuts(TWO, s(&[], &[]), 1_200_001),
        31 => cuts(
            in_place(TWO),
            s(&[], &[&[Resolution, Window, Close]]),
            1_200_001,
        ),
        32 => cuts(FURTHER, s(&[], &[]), 1_200_002),
        33 => cuts(
            in_place(FURTHER),
            s(&[], &[&[Resolution, Restart, Window, Close]]),
            1_200_005,
        ),
        34 => cuts(ONE, s(&[SALE], &[]), 1_200_002),
        35 => cuts(TWO, n(&[SALE], &[&[Window]]), 1_200_002),
        36 => cuts(ONE, s(&[RESTS], &[]), 1_200_001),
        37 => cuts(TWO, n(&[RESTS], &[&[Window, Price]]), 1_200_001),
        38 => cuts(FURTHER, n(&[RESTS], &[&[Window, Price]]), 1_200_003),
        39 => cuts(ONE, s(&[RECHECK], &[]), 1_200_003),
        40 => cuts(
            ONE,
            b(&[AFTER_ITS_END, &[Restart, Lost, CancelRefused]], &[]),
            1_200_001,
        ),
        41 => cuts(ONE, b(&[AFTER_ITS_END, &[Restart, Policy]], &[]), 1_200_004),
        42 => cuts(TWO, b(&[AFTER_ITS_END], &[]), 1_200_001),
        43 => cuts(TRADES, t(&[], &[&[Window, Rejected]]), 1_000_003),
        44 => cuts(
            TRADES,
            t(&[AFTER_ITS_END], &[stop_only, &[Rejected]]),
            1_000_001,
        ),
        45 => rows(
            FURTHER,
            p(&[&[Restart, Lost, VenueCancel, CancelRefused]], &[]),
        ),
        46 => rows(ONE, p(&[SALE], &[])),
        47 => rows(ONE, p(&[RESTS], &[])),
        48 => rows(TWO, p(&[], &[])),
        49 => rows(ONE, p(&[RECHECK], &[])),
        50 => rows(ONE, p(&[AFTER_ITS_END], &[])),
        51 => rows(FURTHER, p(&[SALE, &[Restart]], &[&[NewPrice]])),
        52 => rows(FURTHER, p(&[AFTER_ITS_END], &[&[Flatten, NewPrice]])),
        53 => rows(
            manual(FURTHER),
            p(&[&[Restart, Lost, VenueCancel, CancelRefused]], &[]),
        ),
        54 => rows(manual(BEFORE), p(&[SALE, &[Restart]], &[&[NewPrice]])),
        55 => rows(manual(FURTHER), p(&[RESTS], &[])),
        56 => rows(manual(FURTHER), p(&[RECHECK], &[])),
        57 => rows(
            manual(FURTHER),
            p(&[AFTER_ITS_END], &[&[Flatten, NewPrice]]),
        ),
        58 => rows(BEFORE, p(&[&[Restart]], &[])),
        59 => rows(manual(BEFORE), p(&[&[Restart]], &[])),
        60 => rows(BEFORE, p(&[AFTER_ITS_END], &[&[Flatten, NewPrice]])),
        61 => rows(BEFORE, f(&[], &[])),
        62 => rows(FURTHER, f(&[SALE, &[Restart, Flatten, OwnerCancel]], &[])),
        63 => rows(FURTHER, f(&[RESTS], &[])),
        64 => rows(FURTHER, f(&[&[Policy, Flatten, Limit, OwnerCancel]], &[])),
        65 => rows(ONE, f(&[SALE, &[Policy, Flatten, Limit, OwnerCancel]], &[])),
        66 => rows(FURTHER, f(&[AFTER_ITS_END], &[])),
        67 => rows(
            FURTHER,
            f(&[&[Restart, Flatten, OwnerCancel, Emergency]], &[]),
        ),
        68 => rows(
            in_place(FURTHER),
            f(&[&[Emergency, CancelRefused, ChangeRefused, Lost]], &[]),
        ),
        69 => rows(FURTHER, f(&[&[Connection, NotReady, Emergency]], &[])),
        70 => rows(FURTHER, f(&[&[CancelRefused, Emergency]], &[])),
        71 => rows(
            FURTHER,
            of(&[SALE, &[Stop, Flatten, Limit, Restart, OwnerCancel]], &[]),
        ),
        72 => rows(FURTHER, of(&[SALE, &[Rejected, Stop, Flatten]], &[])),
        73 => rows(FURTHER, of(&[AFTER_ITS_END, &[Rejected, Stop]], &[])),
        _ => panic!("the record has no search {no}"),
    }
}

impl Row {
    /// The moves of its set. Those that need nothing rare are always there.
    pub(super) fn moves(&self) -> Vec<Move> {
        let has = |rare: Rare| self.rare[rare as usize];
        let mut moves = vec![
            Move::Fills,
            Move::Arrives,
            Move::Hears,
            Move::HearsFill,
            Move::Releases,
            Move::Waits,
        ];
        let by_rare = [
            (Price, Move::Price),
            (Stop, Move::Stop),
            (Sale, Move::Sale),
            (Rests, Move::Rests),
            (Resolution, Move::Resolves),
            (Window, Move::Window),
            (Close, Move::Close),
            (Connection, Move::Connection),
            (Restart, Move::Restart),
            (Journal, Move::Journal),
            (Emergency, Move::Emergency),
            (Resume, Move::Resume),
            (Acknowledge, Move::Acknowledges),
            (Lost, Move::Repeats),
        ];
        moves.extend(
            by_rare
                .iter()
                .filter(|(rare, _)| has(*rare))
                .map(|(_, it)| *it),
        );
        if [Flatten, Limit, NewPrice, OwnerCancel, Policy]
            .into_iter()
            .any(has)
        {
            moves.push(Move::Orders);
        }
        if [VenueCancel, Expiry, Rejected].into_iter().any(has) {
            moves.push(Move::Ends);
        }
        moves
    }
}

/// Runs the search of the record with this number, and judges how far it came.
fn runs(no: u32) {
    let row = row(no);
    let found = search(&row, &mut |_| true);
    println!(
        "search {no}: {} states, {} at rest, complete: {}",
        found.states, found.at_rest, found.is_complete
    );
    match row.cut {
        None => assert!(found.is_complete, "search {no} did not come to its end"),
        Some(cut) => assert!(found.is_complete || found.states >= cut, "search {no}"),
    }
}

macro_rules! searches {
    ($($name:ident: $no:literal,)*) => {$(
        #[test]
        #[ignore = "deep"]
        fn $name() {
            runs($no);
        }
    )*};
}

searches! {
    search_01_one_contract_set_s: 1,
    search_02_with_a_policy_change_and_the_owners_acknowledgement: 2,
    search_03_the_lane_holds_to_settlement: 3,
    search_04_with_an_unlisted_code: 4,
    search_05_a_journal_that_hangs_or_fails: 5,
    search_06_a_journal_that_hangs_with_the_limit_exit_and_a_policy_change: 6,
    search_07_a_hang_and_a_sale_at_the_broker: 7,
    search_08_a_hang_and_a_sell_the_owner_rests_at_the_broker: 8,
    search_09_two_contracts_set_n: 9,
    search_10_two_contracts_change_in_place: 10,
    search_11_an_entry_that_fills_further: 11,
    search_12_an_entry_that_fills_further_change_in_place: 12,
    search_13_a_sale_at_the_broker_seen_by_a_position_snapshot: 13,
    search_14_a_sell_the_owner_rests_at_the_broker: 14,
    search_15_two_contracts_and_a_sell_of_the_owner_the_only_exit_a_stop: 15,
    search_16_the_same_with_a_refused_recheck_and_the_submit_hold: 16,
    search_17_a_refused_recheck_and_the_submit_hold: 17,
    search_18_an_order_that_works_after_its_end: 18,
    search_19_the_same_with_a_restart: 19,
    search_20_two_trades_a_stop_and_the_window: 20,
    search_21_two_trades_a_stop_and_the_owners_cancel: 21,
    search_22_two_trades_and_a_sale_at_the_broker: 22,
    search_23_two_trades_and_a_sell_the_owner_rests_at_the_broker: 23,
    search_24_a_hang_with_the_window_and_the_close: 24,
    search_25_a_hang_and_an_entry_that_fills_further: 25,
    search_26_a_hang_and_an_order_that_works_after_its_end: 26,
    search_27_a_sale_a_refused_recheck_and_the_submit_hold: 27,
    search_28_two_contracts_a_sale_and_a_sell_that_rests: 28,
    search_29_a_sale_and_an_order_that_works_after_its_end: 29,
    search_30_two_contracts_set_s: 30,
    search_31_two_contracts_change_in_place_set_s: 31,
    search_32_an_entry_that_fills_further_set_s: 32,
    search_33_an_entry_that_fills_further_change_in_place_set_s: 33,
    search_34_a_sale_at_the_broker_set_s: 34,
    search_35_two_contracts_sold_one_by_one_at_the_broker: 35,
    search_36_a_sell_the_owner_rests_at_the_broker_set_s: 36,
    search_37_two_contracts_and_a_sell_the_owner_rests: 37,
    search_38_an_entry_that_fills_further_and_a_sell_the_owner_rests: 38,
    search_39_a_refused_recheck_and_the_submit_hold_set_s: 39,
    search_40_an_order_that_works_after_its_end_with_a_restart: 40,
    search_41_an_order_that_works_after_its_end_and_a_policy_change: 41,
    search_42_an_order_that_works_after_its_end_two_contracts: 42,
    search_43_two_trades_with_the_flatten_and_the_limit_exit: 43,
    search_44_two_trades_and_an_order_that_works_after_its_end: 44,
    search_45_an_entry_that_fills_further_set_p: 45,
    search_46_a_sale_at_the_broker_set_p: 46,
    search_47_a_sell_the_owner_rests_at_the_broker_set_p: 47,
    search_48_two_contracts_set_p: 48,
    search_49_a_refused_recheck_and_the_submit_hold_set_p: 49,
    search_50_an_order_that_works_after_its_end_set_p: 50,
    search_51_a_sale_and_an_entry_that_fills_further: 51,
    search_52_an_order_that_works_after_its_end_and_an_entry_that_fills_further: 52,
    search_53_a_manual_trade_else_as_45: 53,
    search_54_a_manual_trade_from_before_its_first_fill_and_a_sale: 54,
    search_55_a_manual_trade_that_fills_further_and_a_sell_that_rests: 55,
    search_56_a_manual_trade_that_fills_further_and_a_refused_recheck: 56,
    search_57_a_manual_trade_else_as_52: 57,
    search_58_an_automated_trade_from_before_its_first_fill: 58,
    search_59_a_manual_trade_from_before_its_first_fill: 59,
    search_60_from_before_the_first_fill_and_an_order_after_its_end: 60,
    search_61_from_before_the_first_fill_set_f: 61,
    search_62_an_entry_that_fills_further_and_a_sale_set_f: 62,
    search_63_an_entry_that_fills_further_and_a_sell_that_rests_set_f: 63,
    search_64_an_entry_that_fills_further_with_a_policy_change_set_f: 64,
    search_65_a_sale_with_a_policy_change_set_f: 65,
    search_66_an_entry_that_fills_further_and_an_order_after_its_end_set_f: 66,
    search_67_emergency_log_can_hang_too: 67,
    search_68_change_in_place_a_refused_cancel_and_lost_messages_set_f: 68,
    search_69_a_lost_connection_set_f: 69,
    search_70_a_refused_cancel_set_f: 70,
    search_71_two_sales_at_the_broker: 71,
    search_72_a_sale_and_rejections: 72,
    search_73_an_order_after_its_end_and_rejections: 73,
}

/// What each row of the record names beyond the set it starts from, or what its set is named for.
#[test]
fn each_row_has_what_the_record_names() {
    let journal = [Journal, NoRecord, Resume];
    let named: &[(u32, &[Rare])] = &[
        (2, &[Policy, Acknowledge]),
        (3, &[Policy]),
        (4, &[Unlisted]),
        (5, &journal),
        (6, &[Journal, NoRecord, Resume, Limit, NewPrice, Policy]),
        (7, &[Journal, NoRecord, Resume, Sale]),
        (8, &[Journal, NoRecord, Resume, Rests]),
        (13, &[Sale]),
        (14, &[Rests]),
        (15, &[Rests, Stop]),
        (16, &[Rests, Recheck, Hold, Flatten, Limit]),
        (17, &[Recheck, Hold]),
        (18, &[WrongEnd]),
        (19, &[WrongEnd, Restart]),
        (20, &[Stop, Window]),
        (21, &[Stop, OwnerCancel]),
        (22, &[Sale, Stop]),
        (23, &[Rests, Stop]),
        (24, &[Journal, NoRecord, Resume, Window, Close]),
        (25, &journal),
        (26, &[Journal, NoRecord, Resume, WrongEnd]),
        (27, &[Sale, Recheck, Hold]),
        (28, &[Sale, Rests, Stop]),
        (29, &[Sale, WrongEnd, Limit]),
        (34, &[Sale]),
        (35, &[Sale]),
        (36, &[Rests]),
        (37, &[Rests]),
        (38, &[Rests]),
        (39, &[Recheck, Hold]),
        (40, &[WrongEnd, Restart, Lost, CancelRefused]),
        (41, &[WrongEnd, Restart, Policy]),
        (42, &[WrongEnd]),
        (43, &[Flatten, Limit, OwnerCancel]),
        (44, &[WrongEnd, Stop]),
        (45, &[Restart, Lost, VenueCancel, CancelRefused]),
        (46, &[Sale]),
        (47, &[Rests]),
        (49, &[Recheck, Hold]),
        (50, &[WrongEnd]),
        (51, &[Sale, Restart]),
        (52, &[WrongEnd]),
        (53, &[Restart, Lost, VenueCancel, CancelRefused]),
        (54, &[Sale, Restart]),
        (55, &[Rests]),
        (56, &[Recheck, Hold]),
        (57, &[WrongEnd]),
        (58, &[Restart]),
        (59, &[Restart]),
        (60, &[WrongEnd]),
        (61, &journal),
        (62, &[Sale, Restart, Flatten, OwnerCancel]),
        (63, &[Rests]),
        (64, &[Policy, Flatten, Limit, OwnerCancel]),
        (65, &[Sale, Policy, Flatten, Limit, OwnerCancel]),
        (66, &[WrongEnd]),
        (67, &[Restart, Flatten, OwnerCancel, Emergency]),
        (68, &[Emergency, CancelRefused, Lost]),
        (69, &[Connection, Emergency]),
        (70, &[CancelRefused, Emergency]),
        (71, &[Sale, Stop, Flatten, Limit, Restart, OwnerCancel]),
        (72, &[Sale, Rejected, Stop, Flatten]),
        (73, &[WrongEnd, Rejected, Stop]),
    ];
    for (no, named) in named {
        let rare = row(*no).rare;
        for it in *named {
            assert!(rare[*it as usize], "search {no} has no {it:?}");
        }
    }
}
