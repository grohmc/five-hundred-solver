//! Random deals.

use crate::cards::{deck, exists, Card, MAX_PLAYERS, NO_TRUMP};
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
    /// Seats 1, 2 and so on, clockwise from the bidder.
    pub others: Vec<Vec<Card>>,
    pub rest: Vec<Card>,
}

/// Deal every card not in `known`: ten to each other seat, the remainder left over.
pub fn deal(known: &[Card], players: usize, rng: &mut Rng) -> Deal {
    let mut d: Vec<Card> = deck(players).into_iter().filter(|c| !known.contains(c)).collect();
    rng.shuffle(&mut d);
    let rest = d.split_off((players - 1) * 10);
    Deal { others: d.chunks(10).map(<[Card]>::to_vec).collect(), rest }
}

/// Which seats play for the bidder: seat 0 plus whoever holds the called card.
pub fn sides(others: &[Vec<Card>], called: Card) -> Vec<bool> {
    std::iter::once(true).chain(others.iter().map(|h| h.contains(&called))).collect()
}

pub struct Outcome {
    pub tricks: u32,
    /// The bidder held the called card, before or after picking up the kitty, so had no partner.
    pub alone: bool,
    /// The defenders' cards that won tricks.
    pub lost: Vec<Card>,
}

/// A hand is playable if it has ten different real cards, or 13 with the kitty, and calls a real one.
/// Calling nothing means a fixed partner, which takes four players.
pub fn valid(hand: &[Card], players: usize, trump: usize, called: Option<Card>) -> bool {
    (4..=MAX_PLAYERS).contains(&players)
        && matches!(hand.len(), 10 | 13)
        && trump <= NO_TRUMP
        && called.map_or(players == 4, |c| exists(c, players))
        && hand.iter().enumerate().all(|(i, &c)| exists(c, players) && !hand[..i].contains(&c))
}

/// Play game number `index` of a run. The result depends only on the arguments,
/// so games can be split between threads in any way. The bidder leads.
/// Without a called card the partner is the player opposite, seat 2 of 4.
/// Calling a card from `hand` means going alone. Which one makes no difference, as all hands are visible.
/// With `forced`, a partner must play the called card on the first trick of its suit.
pub fn play(sv: &mut Solver, hand: &[Card], players: usize, trump: usize, called: Option<Card>, forced: bool, seed: u32, index: u32) -> Outcome {
    let Deal { others, rest: kitty } = deal(hand, players, &mut game_rng(seed, index));
    let mut all = hand.to_vec();
    all.extend(&kitty);
    let kept = choose(&all, trump, partner_card(&all, called));
    finish(sv, &all, kept, others, trump, called, forced)
}

/// Like `play`, but with the kitty and the discard known: `cards` are the ten to keep, then the three to bury.
/// The other hands don't depend on the order of `cards`, so different discards can be compared on the same games.
pub fn play_discard(sv: &mut Solver, cards: &[Card], players: usize, trump: usize, called: Option<Card>, forced: bool, seed: u32, index: u32) -> Outcome {
    let others = deal(cards, players, &mut game_rng(seed, index)).others;
    finish(sv, cards, cards[..10].to_vec(), others, trump, called, forced)
}

fn game_rng(seed: u32, index: u32) -> Rng {
    Rng::new((seed as u64) << 32 | index as u64)
}

/// The called card if a partner holds it: not the bidder, who has seen the 13 cards in `all`.
pub fn partner_card(all: &[Card], called: Option<Card>) -> Option<Card> {
    called.filter(|c| !all.contains(c))
}

/// Play out the game once the bidder has picked the cards to keep from the 13 in `all`.
fn finish(sv: &mut Solver, all: &[Card], kept: Vec<Card>, others: Vec<Vec<Card>>, trump: usize, called: Option<Card>, forced: bool) -> Outcome {
    let partner_card = partner_card(all, called);
    let att = called.map_or_else(|| vec![true, false, true, false], |c| sides(&others, c));
    let hands: Vec<_> = std::iter::once(kept).chain(others).collect();
    let tricks = sv.solve(&hands, trump, 0, &att, partner_card.filter(|_| forced));
    Outcome { tricks, alone: called.is_some() && partner_card.is_none(), lost: sv.losses(&hands, 0, tricks) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::Solver;

    use crate::cards::{card, JOKER};
    use crate::discard::{candidates, discards};

    #[test]
    fn deals_are_complete() {
        for players in [4, 5] {
            let known: Vec<Card> = deck(players)[..10].to_vec();
            let d = deal(&known, players, &mut Rng::new(3));
            assert_eq!(d.rest.len(), 3);
            assert_eq!(d.others.len(), players - 1);
            assert!(d.others.iter().all(|h| h.len() == 10));
            let mut all: Vec<Card> = known.into_iter().chain(d.rest).chain(d.others.into_iter().flatten()).collect();
            all.sort();
            assert_eq!(all, deck(players));
        }
    }

    #[test]
    fn unbeatable_hand_takes_everything() {
        // Joker, both bowers and A K Q 10 9 8 7 of hearts; the called ace may even be buried.
        let mut hand = vec![JOKER, card(3, 11), card(2, 11)];
        hand.extend([14, 13, 12, 10, 9, 8, 7].map(|r| card(3, r)));
        let mut sv = Solver::new();
        for i in 0..50 {
            assert_eq!(play(&mut sv, &hand, 4 + i as usize % 2, 3, Some(card(0, 14)), i % 4 < 2, 1, i).tricks, 10);
        }
    }

    #[test]
    fn partners_joker_does_not_slow_down_a_sure_hand() {
        // All ten spades in no trump, calling the joker: ten tricks, with hardly any search.
        // The joker has no suit in no trump, so forcing the called card changes nothing.
        let hand: Vec<Card> = (5..=14).map(|r| card(0, r)).collect();
        let mut sv = Solver::new();
        for i in 0..50 {
            assert_eq!(play(&mut sv, &hand, 4, NO_TRUMP, Some(JOKER), i % 2 == 0, 1, i).tricks, 10);
        }
        assert!(sv.nodes < 5000, "{} nodes", sv.nodes);
    }

    #[test]
    fn long_searches_do_not_blow_up() {
        // Going alone against four in hearts, with hundreds of positions for some suit lengths. This game took
        // 39 million nodes instead of 0.7 million when the solver couldn't remember them all, and tried low
        // cards that were bound to fail like the one before.
        let mut cards = vec![card(3, 11), card(2, 11), card(3, 14), card(3, 13), card(3, 10), card(3, 7)];
        cards.extend([card(2, 9), card(0, 14), card(0, 13), card(0, 5)]);
        cards.extend([card(1, 12), card(1, 6), card(1, 4)]); // buried
        let mut sv = Solver::new();
        assert_eq!(play_discard(&mut sv, &cards, 5, 3, Some(card(2, 11)), true, 12345, 600).tricks, 6);
        assert!(sv.nodes < 2_000_000, "{} nodes", sv.nodes);
    }

    #[test]
    fn called_card_is_in_the_kitty_one_time_in_eleven() {
        let hand: Vec<Card> = deck(4)[..10].to_vec();
        let mut rng = Rng::new(5);
        let n = (0..20000).filter(|_| deal(&hand, 4, &mut rng).rest.contains(&JOKER)).count();
        assert!((1700..1940).contains(&n), "{n}");
    }

    #[test]
    fn calling_your_own_card_is_going_alone() {
        let mut sv = Solver::new();
        for players in [4, 5] {
            let hand: Vec<Card> = deck(players).into_iter().step_by(4).take(10).collect(); // some of each suit
            assert!(valid(&hand, players, 0, Some(hand[0])));
            for i in 0..15 {
                // The same deal, solved with nobody on the bidder's side.
                let d = deal(&hand, players, &mut Rng::new(1 << 32 | i as u64));
                let all: Vec<Card> = hand.iter().chain(&d.rest).copied().collect();
                let hands: Vec<_> = std::iter::once(choose(&all, 0, None)).chain(d.others).collect();
                let want = sv.solve(&hands, 0, 0, &[true, false, false, false, false][..players], None);
                for (k, &c) in hand.iter().enumerate() {
                    let o = play(&mut sv, &hand, players, 0, Some(c), k % 2 == 0, 1, i);
                    assert_eq!((o.tricks, o.alone, o.lost.len()), (want, true, 10 - want as usize));
                }
            }
        }
    }

    #[test]
    fn a_known_kitty_plays_like_a_dealt_one() {
        let mut sv = Solver::new();
        for (players, trump, called) in [(4, 0, Some(card(3, 14))), (4, NO_TRUMP, None), (5, 2, Some(JOKER))] {
            let hand: Vec<Card> = deck(players).into_iter().step_by(4).filter(|&c| Some(c) != called).take(10).collect();
            let mut alone = 0;
            for i in 0..30 {
                let mut all = hand.clone();
                all.extend(deal(&hand, players, &mut Rng::new(i as u64)).rest);
                assert!(valid(&all, players, trump, called));
                let partner = partner_card(&all, called);
                let best = choose(&all, trump, partner);
                let options = discards(&all, trump, partner);
                assert_eq!(options.len(), candidates(&all, trump).len());
                // The first one is the one the simulation would pick, and all are the same 13 cards.
                assert_eq!(options[0][..10], best);
                for o in &options {
                    let (mut a, mut b) = (o.clone(), all.clone());
                    (a.sort(), b.sort());
                    assert_eq!(a, b);
                }
                // Same deal, solved directly.
                let others = deal(&all, players, &mut Rng::new(1 << 32 | i as u64)).others;
                let att = called.map_or(vec![true, false, true, false], |c| sides(&others, c));
                for cards in [&options[0], &options[options.len() - 1]] {
                    let hands: Vec<_> = std::iter::once(cards[..10].to_vec()).chain(others.clone()).collect();
                    let want = sv.solve(&hands, trump, 0, &att, partner);
                    let o = play_discard(&mut sv, cards, players, trump, called, true, 1, i);
                    assert_eq!((o.tricks, o.alone, o.lost.len()), (want, called.is_some_and(|c| all.contains(&c)), 10 - want as usize));
                    alone += o.alone as u32;
                }
            }
            assert_eq!(alone > 0, called.is_some(), "the called card should turn up in a few of the 30 kitties");
        }
    }

    #[test]
    fn rejects_bad_input() {
        let hand: Vec<Card> = deck(4)[..10].to_vec();
        assert!(valid(&hand, 4, 0, Some(JOKER)));
        assert!(!valid(&hand[..9], 4, 0, Some(JOKER)));
        // The 2 of spades is only in the five-player deck.
        assert!(!valid(&hand, 4, 0, Some(card(0, 2))));
        assert!(!valid(&hand, 3, 0, Some(JOKER)) && !valid(&hand, 6, 0, Some(JOKER)));
        let low = deck(5)[..10].to_vec();
        assert!(valid(&low, 5, 0, Some(JOKER)) && !valid(&low, 4, 0, Some(JOKER)));
        let mut dup = hand.clone();
        dup[0] = dup[1];
        assert!(!valid(&dup, 4, 0, Some(JOKER)));
    }

    #[test]
    fn fixed_partner_sits_opposite() {
        let hand: Vec<Card> = deck(4)[..10].to_vec();
        assert!(valid(&hand, 4, 0, None) && !valid(&hand, 5, 0, None));
        let mut sv = Solver::new();
        for i in 0..50 {
            // The same deal, solved with seat 2 as the partner.
            let d = deal(&hand, 4, &mut Rng::new(1 << 32 | i as u64));
            let all: Vec<Card> = hand.iter().chain(&d.rest).copied().collect();
            let hands: Vec<_> = std::iter::once(choose(&all, 3, None)).chain(d.others).collect();
            let want = sv.solve(&hands, 3, 0, &[true, false, true, false], None);
            let o = play(&mut sv, &hand, 4, 3, None, true, 1, i); // no called card to force
            assert_eq!((o.tricks, o.alone), (want, false));
        }
    }
}
