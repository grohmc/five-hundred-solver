//! Random deals.

use crate::cards::{deck, exists, Card, NO_TRUMP};
use crate::discard::choose;
use crate::solver::Solver;

/// SplitMix64: small, fast and reproducible on every platform.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (((self.next_u64() >> 32) * n as u64) >> 32) as usize
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

pub struct Deal {
    /// Seats 1, 2 and 3, clockwise from the bidder.
    pub others: [Vec<Card>; 3],
    pub rest: Vec<Card>,
}

/// Deal every card not in `known`: ten to each other seat, the remainder left over.
pub fn deal(known: &[Card], rng: &mut Rng) -> Deal {
    let mut d: Vec<Card> = deck().into_iter().filter(|c| !known.contains(c)).collect();
    rng.shuffle(&mut d);
    let rest = d.split_off(30);
    Deal { others: std::array::from_fn(|i| d[i * 10..i * 10 + 10].to_vec()), rest }
}

/// Which seats play for the bidder: seat 0 plus whoever holds the called card.
pub fn sides(others: &[Vec<Card>; 3], called: Card) -> [bool; 4] {
    let mut att = [true, false, false, false];
    for (i, h) in others.iter().enumerate() {
        att[i + 1] = h.contains(&called);
    }
    att
}

pub struct Outcome {
    pub tricks: u32,
    /// The called card was in the kitty, so the bidder had no partner.
    pub alone: bool,
}

/// A hand is playable if it has ten different real cards and calls one it lacks.
pub fn valid(hand: &[Card], trump: usize, called: Card) -> bool {
    hand.len() == 10
        && trump <= NO_TRUMP
        && exists(called)
        && !hand.contains(&called)
        && hand.iter().enumerate().all(|(i, &c)| exists(c) && !hand[..i].contains(&c))
}

/// Play game number `index` of a run. The result depends only on the arguments,
/// so games can be split between threads in any way. The bidder leads.
pub fn play(sv: &mut Solver, hand: &[Card], trump: usize, called: Card, seed: u32, index: u32) -> Outcome {
    let mut rng = Rng::new((seed as u64) << 32 | index as u64);
    let Deal { others, rest: kitty } = deal(hand, &mut rng);
    let mut all = hand.to_vec();
    all.extend(&kitty);
    let alone = kitty.contains(&called);
    let kept = choose(&all, trump, (!alone).then_some(called));
    let att = sides(&others, called);
    let [a, b, c] = others;
    Outcome { tricks: sv.solve(&[kept, a, b, c], trump, 0, att), alone }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::Solver;

    use crate::cards::{card, JOKER};

    #[test]
    fn deals_are_complete() {
        let known: Vec<Card> = deck()[..10].to_vec();
        let d = deal(&known, &mut Rng::new(3));
        assert_eq!(d.rest.len(), 3);
        let mut all: Vec<Card> = known.into_iter().chain(d.rest).chain(d.others.into_iter().flatten()).collect();
        all.sort();
        assert_eq!(all, deck());
    }

    #[test]
    fn unbeatable_hand_takes_everything() {
        // Joker, both bowers and A K Q 10 9 8 7 of hearts; the called ace may even be buried.
        let mut hand = vec![JOKER, card(3, 11), card(2, 11)];
        hand.extend([14, 13, 12, 10, 9, 8, 7].map(|r| card(3, r)));
        let mut sv = Solver::new();
        for i in 0..50 {
            assert_eq!(play(&mut sv, &hand, 3, card(0, 14), 1, i).tricks, 10);
        }
    }

    #[test]
    fn partners_joker_does_not_slow_down_a_sure_hand() {
        // All ten spades in no trump, calling the joker: ten tricks, with hardly any search.
        let hand: Vec<Card> = (5..=14).map(|r| card(0, r)).collect();
        let mut sv = Solver::new();
        for i in 0..50 {
            assert_eq!(play(&mut sv, &hand, NO_TRUMP, JOKER, 1, i).tricks, 10);
        }
        assert!(sv.nodes < 5000, "{} nodes", sv.nodes);
    }

    #[test]
    fn called_card_is_in_the_kitty_one_time_in_eleven() {
        let hand: Vec<Card> = deck()[..10].to_vec();
        let mut rng = Rng::new(5);
        let n = (0..20000).filter(|_| deal(&hand, &mut rng).rest.contains(&JOKER)).count();
        assert!((1700..1940).contains(&n), "{n}");
    }

    #[test]
    fn rejects_bad_input() {
        let hand: Vec<Card> = deck()[..10].to_vec();
        assert!(valid(&hand, 0, JOKER));
        assert!(!valid(&hand, 0, hand[0]));
        assert!(!valid(&hand[..9], 0, JOKER));
        let mut dup = hand.clone();
        dup[0] = dup[1];
        assert!(!valid(&dup, 0, JOKER));
    }
}
