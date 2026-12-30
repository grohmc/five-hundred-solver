//! Plain C-style exports, so the browser needs no generated glue code.
//! JS writes the ten card ids at `input()`, then calls `highest_missing` or `play_game`.

use crate::{cards, sim, solver::Solver};
use std::cell::{Cell, RefCell};

thread_local! {
    static INPUT: Cell<[u8; 10]> = const { Cell::new([0; 10]) };
    static LOST: Cell<[u8; 10]> = const { Cell::new([0; 10]) };
    static SOLVER: RefCell<Solver> = RefCell::new(Solver::new());
}

#[no_mangle]
pub extern "C" fn input() -> *mut u8 {
    INPUT.with(|i| i.as_ptr() as *mut u8)
}

/// The cards that won the defenders' tricks in the last game: one for each trick
/// the bidding side did not take.
#[no_mangle]
pub extern "C" fn lost() -> *const u8 {
    LOST.with(|l| l.as_ptr() as *const u8)
}

/// The highest card of `suit` that the hand at `input()` lacks, or -1 if it has them all.
#[no_mangle]
pub extern "C" fn highest_missing(players: u32, trump: u32, suit: u32) -> i32 {
    let hand = INPUT.with(|i| i.get());
    cards::highest_missing(&hand, players as usize, trump as usize, suit as usize).map_or(-1, i32::from)
}

/// Passed instead of a called card when the partner is the player opposite.
const FIXED_PARTNER: u32 = 255;

/// `forced` is 1 if a partner must play the called card on the first trick of its suit, otherwise 0.
/// Calling a card in hand means going alone.
/// Tricks taken, plus 16 if the bidder was alone, or -1 for invalid input.
#[no_mangle]
pub extern "C" fn play_game(players: u32, trump: u32, called: u32, forced: u32, seed: u32, index: u32) -> i32 {
    let hand = INPUT.with(|i| i.get());
    let players = players as usize;
    let card = (called != FIXED_PARTNER).then_some(called as u8);
    if (card.is_some() && called > cards::JOKER as u32) || !sim::valid(&hand, players, trump as usize, card) {
        return -1;
    }
    let o = SOLVER.with(|s| sim::play(&mut s.borrow_mut(), &hand, players, trump as usize, card, forced != 0, seed, index));
    let mut lost = [0; 10];
    lost[..o.lost.len()].copy_from_slice(&o.lost);
    LOST.with(|l| l.set(lost));
    o.tricks as i32 + if o.alone { 16 } else { 0 }
}

/// Points the defenders get when the bidding side takes `taken`.
#[no_mangle]
pub extern "C" fn defender_points(taken: u32) -> i32 {
    cards::defender_points(taken)
}

/// Points for bidding `bid` and taking `taken`.
#[no_mangle]
pub extern "C" fn score(trump: u32, bid: u32, taken: u32) -> i32 {
    cards::score(trump as usize, bid, taken)
}
