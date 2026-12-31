//! Who decides what happens next in a run of the exits: chance, or a search that tries each way.
//!
//! A random run draws every choice. A search gives the choices of one move as a script and learns
//! how many ways each one had, so that it can try all of them, one script after the other. What a
//! search may leave out is named where it happens.
use super::super::random::Rng;

/// What a search may leave out: what can go wrong, and what the owner or the venue do unasked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rare {
    /// An answer of the venue is lost on its way.
    Lost,
    /// The venue rejects a new order.
    Rejected,
    /// The venue rejects with a code that is in no list.
    Unlisted,
    /// The venue cancels an order by itself.
    VenueCancel,
    Expiry,
    CancelRefused,
    ChangeRefused,
    /// The venue calls an order ended that works on.
    WrongEnd,
    /// The record of a command is not durable in time.
    NoRecord,
    /// The venue is not ready when the command would leave.
    NotReady,
    /// The account's submit hold.
    Hold,
    /// The re-check before dispatch refuses.
    Recheck,
    Price,
    Stop,
    Flatten,
    Limit,
    /// A new price for the owner's limit exit.
    NewPrice,
    /// The owner cancels a sell of the trade.
    OwnerCancel,
    Policy,
    /// The owner sells at the broker.
    Sale,
    /// The owner rests a sell at the broker, which fills or is cancelled later.
    Rests,
    Resolution,
    Window,
    Close,
    Connection,
    Restart,
    /// The journal fails or hangs.
    Journal,
    /// `emergency.log` fails or hangs too.
    Emergency,
    Resume,
    Acknowledge,
}

pub(super) const RARE: usize = Rare::Acknowledge as usize + 1;

/// How the choices of one move are made.
#[derive(Clone, Debug)]
pub(super) enum Chooser {
    Random(Rng),
    Script(Script),
}

/// The choices of one move, and what may happen in the search.
#[derive(Clone, Debug, Default)]
pub(super) struct Script {
    given: Vec<usize>,
    at: usize,
    /// How many ways each choice had, as the move went.
    ways: Vec<usize>,
    pub(super) allowed: [bool; RARE],
}

impl Chooser {
    pub(super) const fn random(seed: u64) -> Self {
        Self::Random(Rng::of(seed))
    }
    /// A choice among `n` ways.
    pub(super) fn below(&mut self, n: usize) -> usize {
        match self {
            Self::Random(rng) => rng.below(n),
            Self::Script(script) => script.pick(n),
        }
    }
    pub(super) fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
    /// From 1 to `most`.
    pub(super) fn qty(&mut self, most: u32) -> u32 {
        match self {
            Self::Random(rng) => rng.qty(most),
            Self::Script(script) => 1 + script.pick(most as usize) as u32,
        }
    }
    pub(super) fn chance(&mut self, percent: u64) -> bool {
        match self {
            Self::Random(rng) => rng.chance(percent),
            Self::Script(_) if percent == 0 => false,
            Self::Script(script) => script.pick(2) == 1,
        }
    }
    /// A choice among `n` ways of which only those from each of `firsts` on differ. A search tries
    /// one of each.
    pub(super) fn case(&mut self, n: usize, firsts: &[usize]) -> usize {
        match self {
            Self::Random(rng) => rng.below(n),
            Self::Script(script) => firsts[script.pick(firsts.len())],
        }
    }
    /// A price from 1 to `most`. A search tries the lowest and the highest.
    pub(super) fn price(&mut self, most: u32) -> u32 {
        match self {
            Self::Random(rng) => rng.qty(most),
            Self::Script(script) => [1, most][script.pick(2)],
        }
    }
    /// Whether it may happen here.
    pub(super) fn uses(&self, rare: Rare) -> bool {
        match self {
            Self::Random(_) => true,
            Self::Script(script) => script.allowed[rare as usize],
        }
    }
    /// It happens no more in this search: the model of the record has one of it.
    pub(super) const fn spends(&mut self, rare: Rare) {
        if let Self::Script(script) = self {
            script.allowed[rare as usize] = false;
        }
    }
}

impl Script {
    /// No choice made yet.
    pub(super) fn with(allowed: [bool; RARE]) -> Self {
        Self {
            allowed,
            ..Self::default()
        }
    }
    /// These choices, and then the first way of each.
    pub(super) fn given(choices: &[usize], allowed: [bool; RARE]) -> Self {
        Self {
            given: choices.to_vec(),
            ..Self::with(allowed)
        }
    }
    /// The choices that the next move will make first.
    pub(super) fn planned(&self) -> &[usize] {
        &self.given
    }
    fn pick(&mut self, n: usize) -> usize {
        if self.at == self.given.len() {
            self.given.push(0);
        }
        let choice = self.given[self.at];
        self.ways.truncate(self.at);
        self.ways.push(n);
        self.at += 1;
        choice
    }
    /// The script for the next way of the same move, `false` after the last.
    pub(super) fn next_way(&mut self) -> bool {
        self.given.truncate(self.at);
        while let Some(last) = self.given.pop() {
            let ways = self.ways[self.given.len()];
            if last + 1 < ways {
                self.given.push(last + 1);
                self.at = 0;
                return true;
            }
        }
        false
    }
    /// The same choices once more, from the first.
    pub(super) fn again(&mut self) {
        self.at = 0;
        self.ways.clear();
    }
}
