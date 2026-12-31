//! Plain C-style exports, so the browser needs no generated glue code.
//! JS writes card ids at `input()`: the ten in hand, and for `discards` and `play_discard` the three
//! from the kitty as well. Then it calls one of the functions below.

use crate::{cards, discard, sim, solver::Solver};
use std::cell::{Cell, RefCell};

thread_local! {
    static INPUT: Cell<[u8; 13]> = const { Cell::new([0; 13]) };
    static DISCARDS: Cell<[[u8; 13]; 20]> = const { Cell::new([[0; 13]; 20]) };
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
    let cards = INPUT.with(|i| i.get());
    cards::highest_missing(&cards[..10], players as usize, trump as usize, suit as usize).map_or(-1, i32::from)
}

/// Passed instead of a called card when the partner is the player opposite.
const FIXED_PARTNER: u32 = 255;

/// Play one game with the ten cards at `input()`, a random kitty and the discard the weights pick.
/// `forced` is 1 if a partner must play the called card on the first trick of its suit, otherwise 0.
/// Calling a card in hand means going alone.
/// Tricks taken, plus 16 if the bidder was alone, or -1 for invalid input.
#[no_mangle]
pub extern "C" fn play_game(players: u32, trump: u32, called: u32, forced: u32, seed: u32, index: u32) -> i32 {
    game(10, sim::play, players, trump, called, forced, seed, index)
}

/// Like `play_game`, but keeping the first ten cards at `input()` and burying the three after them.
/// Games with the same seed and index have the same other hands whichever three are buried.
#[no_mangle]
pub extern "C" fn play_discard(players: u32, trump: u32, called: u32, forced: u32, seed: u32, index: u32) -> i32 {
    game(13, sim::play_discard, players, trump, called, forced, seed, index)
}

type Play = fn(&mut Solver, &[u8], usize, usize, Option<u8>, bool, u32, u32) -> sim::Outcome;

fn game(count: usize, play: Play, players: u32, trump: u32, called: u32, forced: u32, seed: u32, index: u32) -> i32 {
    let input = INPUT.with(|i| i.get());
    let (cards, players, trump) = (&input[..count], players as usize, trump as usize);
    let Some(called) = parse_call(called).filter(|&c| sim::valid(cards, players, trump, c)) else { return -1 };
    let o = SOLVER.with(|s| play(&mut s.borrow_mut(), cards, players, trump, called, forced != 0, seed, index));
    let mut lost = [0; 10];
    lost[..o.lost.len()].copy_from_slice(&o.lost);
    LOST.with(|l| l.set(lost));
    o.tricks as i32 + if o.alone { 16 } else { 0 }
}

/// The called card, or `Some(None)` for a fixed partner. `None` if it isn't a card.
fn parse_call(called: u32) -> Option<Option<u8>> {
    match called {
        FIXED_PARTNER => Some(None),
        c => (c <= cards::JOKER as u32).then_some(Some(c as u8)),
    }
}

/// List the sensible discards from the 13 cards at `input()`, the one the weights pick first.
/// Returns how many there are, at most 20, or -1 for invalid input. They are at `discard_list()`.
#[no_mangle]
pub extern "C" fn discards(players: u32, trump: u32, called: u32) -> i32 {
    let cards = INPUT.with(|i| i.get());
    let Some(called) = parse_call(called).filter(|&c| sim::valid(&cards, players as usize, trump as usize, c)) else { return -1 };
    let options = discard::discards(&cards, trump as usize, sim::partner_card(&cards, called));
    let mut list = [[0; 13]; 20];
    for (to, from) in list.iter_mut().zip(&options) {
        to.copy_from_slice(from);
    }
    DISCARDS.with(|d| d.set(list));
    options.len() as i32
}

/// 13 cards for each discard that `discards` listed: the ten to keep, then the three to bury.
/// They can be copied to `input()` as they are, for `play_discard`.
#[no_mangle]
pub extern "C" fn discard_list() -> *const u8 {
    DISCARDS.with(|d| d.as_ptr() as *const u8)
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
