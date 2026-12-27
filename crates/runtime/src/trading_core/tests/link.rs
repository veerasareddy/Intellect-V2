//! Where the connection to the venue stands (08 §Venue connection), as the journal has it.

use super::bench::*;
use super::*;

/// The states of the venue in the journal, in their order.
fn states(bench: &Bench) -> Vec<String> {
    let records = bench.records().into_iter();
    let states = records.filter_map(|record| match record.event {
        Event::VenueStateChanged(it) => {
            assert_eq!((record.stream, it.venue), (Stream::System, VenueId::Sim));
            Some(it.state.to_string())
        }
        _ => None,
    });
    states.collect()
}

/// Those that came since the first `known`.
fn since(bench: &Bench, known: usize) -> Vec<String> {
    states(bench).split_off(known)
}

fn hears(bench: &mut Bench, change: ConnectionChange) {
    let venue = VenueId::Sim;
    let event = bench.event(VenueReport::Connection { venue, change });
    bench.core.heard(event).unwrap();
}

const TO_READY: [&str; 4] = ["AUTHENTICATED", "SYNCING", "PROTECTION_SWEEP", "READY"];

#[test]
fn t_fsm_076_to_081_a_start_goes_through_every_state_to_ready() {
    let mut bench = Setup::new().build();
    assert_eq!(states(&bench), ["CONNECTING"]);
    bench.lap();
    assert_eq!(since(&bench, 1), TO_READY);
    assert!(bench.sim().agrees);
}

#[test]
fn t_fsm_078_a_refused_sign_in_is_no_connection() {
    let mut bench = Setup::new().build();
    hears(&mut bench, ConnectionChange::SignInFailed(None));
    assert_eq!(since(&bench, 1), ["DISCONNECTED"]);
    assert!(!bench.core.world.link.is_connected());
}

#[test]
fn t_fsm_080_it_is_not_ready_before_the_executions_are_here() {
    let mut bench = Bench::new();
    let known = states(&bench).len();
    hears(&mut bench, ConnectionChange::Lost);
    hears(&mut bench, ConnectionChange::SignedIn);
    // The questions have left, and no answer was heard yet.
    assert_eq!(since(&bench, known), ["DOWN", "AUTHENTICATED", "SYNCING"]);
    assert!(!bench.sim().agrees);
    bench.lap();
    assert_eq!(since(&bench, known + 3), ["PROTECTION_SWEEP", "READY"]);
}

/// The sell that protects the trade was taken back when the venue went away.
#[test]
fn t_fsm_081_it_is_not_ready_before_what_is_held_is_protected() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    bench.loses_the_venue();
    bench.durable();
    let known = states(&bench).len();
    bench.finds_the_venue();
    let swept = ["AUTHENTICATED", "SYNCING", "PROTECTION_SWEEP"];
    assert_eq!(since(&bench, known), swept);
    bench.goes_on(3);
    assert_eq!(since(&bench, known + 3), ["READY"]);
    assert_eq!(bench.sent(), ["place", "place"]);
}

/// The venue loses its own link during the sweep. The sell is there then, and the answers are not.
#[test]
fn t_fsm_081_a_link_that_is_lost_during_the_sweep_has_to_be_asked_anew() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    bench.loses_the_venue();
    bench.durable();
    bench.finds_the_venue();
    let known = states(&bench).len();
    hears(&mut bench, ConnectionChange::LinkLost);
    bench.goes_on(3);
    assert_eq!(since(&bench, known), [""; 0]);
    hears(&mut bench, ConnectionChange::LinkRestored);
    bench.goes_on(3);
    assert_eq!(since(&bench, known), ["READY"]);
}

#[test]
fn t_fsm_082_and_084_a_late_heartbeat_blocks_entries_and_asks_for_nothing() {
    let mut bench = Bench::new();
    let known = states(&bench).len();
    hears(&mut bench, ConnectionChange::HeartbeatLate);
    assert_eq!(since(&bench, known), ["DEGRADED"]);
    assert_eq!(code(&bench.propose(CALL)), ReasonCode::VenueNotReady);
    let asked = bench.venue.lock().asked;
    hears(&mut bench, ConnectionChange::HeartbeatRestored);
    assert_eq!(since(&bench, known + 1), ["READY"]);
    // Only the money.
    assert_eq!(bench.venue.lock().asked, asked + 1);
    bench.lap();
    assert_eq!(bench.propose(CALL).outcome, Outcome::Approved);
}

#[test]
fn t_fsm_083_a_lost_connection_is_down_from_every_state() {
    let mut bench = Bench::new();
    let known = states(&bench).len();
    hears(&mut bench, ConnectionChange::HeartbeatLate);
    hears(&mut bench, ConnectionChange::Lost);
    hears(&mut bench, ConnectionChange::SignedIn);
    hears(&mut bench, ConnectionChange::Lost);
    let through = ["DEGRADED", "DOWN", "AUTHENTICATED", "SYNCING", "DOWN"];
    assert_eq!(since(&bench, known), through);
    // It says nothing new.
    hears(&mut bench, ConnectionChange::Lost);
    assert_eq!(states(&bench).len(), known + through.len());
}

/// A heartbeat that comes back says nothing about what was missed.
#[test]
fn t_fsm_368_after_a_loss_of_its_own_link_it_stays_degraded_until_the_answers() {
    let mut bench = Bench::new();
    let known = states(&bench).len();
    hears(&mut bench, ConnectionChange::LinkLost);
    hears(&mut bench, ConnectionChange::HeartbeatRestored);
    let asked = bench.venue.lock().asked;
    hears(&mut bench, ConnectionChange::LinkRestored);
    assert_eq!(since(&bench, known), ["DEGRADED"]);
    assert_eq!(bench.venue.lock().asked, asked + 3);
    // The list and the positions come first.
    let mut executions = Vec::new();
    while let Some(event) = bench.venue.next_event() {
        if matches!(event.report, VenueReport::Executions { .. }) {
            executions.push(event);
        } else {
            bench.core.heard(event).unwrap();
        }
    }
    assert_eq!(since(&bench, known + 1), [""; 0]);
    for event in executions {
        bench.core.heard(event).unwrap();
    }
    assert_eq!(since(&bench, known + 1), ["READY"]);
}

/// The connection is that of every account, while an answer is that of one. The simulator knows only
/// the first of these two.
#[test]
fn t_fsm_080_it_is_not_ready_while_one_account_of_two_has_no_answer() {
    let mut setup = Setup::new();
    let second = Account::new(simulated("RUN2"));
    setup
        .parts
        .seats
        .push(Seat::new(second, setup.clock.ts_ns()));
    let mut bench = setup.build();
    bench.lap();
    // The list, the positions and the executions, of each.
    assert_eq!(bench.venue.lock().asked, 6);
    assert_eq!(states(&bench), ["CONNECTING", "AUTHENTICATED", "SYNCING"]);
}

/// The correction is a report of one account, and only a report of the money that is newer counts.
#[test]
fn the_money_is_asked_for_after_a_correction() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    let key = bench.venue.lock().executions.pop().unwrap();
    let fill = Fill {
        qty: Qty::new(1),
        px: px("3.60"),
    };
    bench.at_the_venue(Act::ExecutionCorrected { key, fill });
    let asked = bench.venue.lock().money_asked;
    bench.lap();
    assert_eq!(bench.venue.lock().money_asked, asked + 1);
}

/// A report of it counts with the executions that are booked by then.
#[test]
fn the_money_is_asked_for_after_the_executions() {
    let bench = Setup::new().build();
    // Nothing yet: the venue has not signed in.
    assert_eq!(bench.venue.lock().asked, 0);
}
