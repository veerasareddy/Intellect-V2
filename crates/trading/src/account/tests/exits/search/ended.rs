//! The way on which searches 2 and 3 found the window starting an exit once more after its one new
//! start (13 §5d; 08 T-FSM-288 and "Events that change no step").
//!
//! The way, as the search found it: the window nears, the longest hold decides an exit, and its
//! market order ends REJECTED for good before the window opens. The window opens and starts it once
//! more, as it may. The owner sets "You manage" (DONE), orders a flatten, and the venue rejects that
//! one for good inside the window: ENDED. Then the owner gives the trade back to the engine. A ladder
//! that ends inside the window is not started again by it, so the exit stays ENDED.
use super::rows::row;
use super::*;

#[test]
fn the_window_does_not_start_again_a_ladder_that_ended_inside_it() {
    use Move::*;
    let steps: [(Move, &[usize]); 19] = [
        (Window, &[]),
        (Hears, &[]),
        (Releases, &[]),
        (Ends, &[]),
        (Hears, &[]),
        (Releases, &[]),
        (Waits, &[4, 1, 0, 1, 1, 2]),
        (Hears, &[]),
        (Waits, &[4]),
        (Hears, &[]),
        (Releases, &[]),
        (Arrives, &[0, 1]),
        // The owner sets "You manage", and orders a flatten.
        (Orders, &[0, 4, 1]),
        (Orders, &[]),
        (Hears, &[]),
        (Releases, &[]),
        (Arrives, &[0, 1, 2]),
        (Hears, &[]),
        // The owner gives the trade back to the engine.
        (Orders, &[0, 3]),
    ];
    let mut ways = vec![Way {
        before: 0,
        what: Waits,
        choices: Box::new([]),
    }];
    for (what, choices) in steps {
        let before = ways.len() - 1;
        let choices = choices.into();
        ways.push(Way {
            before,
            what,
            choices,
        });
    }
    let run = rebuilt(&Run::at_the_start(&row(2)), &ways, ways.len() - 1);
    assert_eq!(run.started_by_window, 1);
    assert_eq!(run.state(), Some(LadderState::Ended));
}
