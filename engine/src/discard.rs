//! Choosing which three cards to bury, using only what the bidder knows.
//!
//! Within a suit the lowest cards always go first, which leaves at most 20
//! sensible discards. A linear evaluator ranks them; its weights come from
//! `examples/tune.rs`, which regresses solver results on these features.

use crate::cards::{effective, Card, JOKER, NO_TRUMP};

pub const FEATURES: usize = 15;

/// Every sensible 10-card hand that can be kept from `cards`.
pub fn candidates(cards: &[Card], trump: usize) -> Vec<Vec<Card>> {
    let bury = cards.len() - 10;
    let mut suits: [Vec<Card>; 5] = Default::default();
    for &c in cards {
        suits[effective(c, trump).0].push(c);
    }
    for s in suits.iter_mut() {
        s.sort_by_key(|&c| effective(c, trump).1);
    }
    let mut out = vec![];
    // The no-trump joker (suit 4) is never buried.
    for a in 0..=bury.min(suits[0].len()) {
        for b in 0..=(bury - a).min(suits[1].len()) {
            for c in 0..=(bury - a - b).min(suits[2].len()) {
                let d = bury - a - b - c;
                if d > suits[3].len() {
                    continue;
                }
                let cut = [a, b, c, d, 0];
                out.push((0..5).flat_map(|s| suits[s][cut[s]..].iter().copied()).collect());
            }
        }
    }
    out
}

// In the order `features` lists them. Fitted by `tune` on 4 players and a called partner, and used
// for every kind of game. No trump has one set for when the bidder holds the joker, and one for when they
// don't: running out of a suit lets you play your joker, but without it you just can't stop that suit.
const SUIT_WEIGHTS: [f64; FEATURES] = [
    0.095, 0.435, 0.015, 0.133, 0.006, 1.195, 0.512, 0.116, -0.117, -0.153, 0.034, -0.438, 0.034, 0.178, 0.217,
];
const JOKER_WEIGHTS: [f64; FEATURES] = [
    0.0, 0.257, -0.008, 0.107, 0.003, 0.001, 0.099, 0.067, 0.0, -0.107, 0.004, 0.411, 0.089, 0.270, 0.218,
];
const NO_JOKER_WEIGHTS: [f64; FEATURES] = [
    0.0, 1.175, -0.081, 0.237, 0.003, -0.119, 0.008, 0.039, 0.0, 0.263, 0.097, 0.159, 0.094, 0.226, 0.304,
];

/// How good the weights think a kept hand is.
fn value(kept: &[Card], trump: usize, partner_card: Option<Card>) -> f64 {
    let w = match trump {
        NO_TRUMP if kept.contains(&JOKER) => &JOKER_WEIGHTS, // it's never buried
        NO_TRUMP => &NO_JOKER_WEIGHTS,
        _ => &SUIT_WEIGHTS,
    };
    features(kept, trump, partner_card).iter().zip(w).map(|(f, w)| f * w).sum()
}

/// The ten cards to keep.
pub fn choose(cards: &[Card], trump: usize, partner_card: Option<Card>) -> Vec<Card> {
    let value = |h: &Vec<Card>| value(h, trump, partner_card);
    candidates(cards, trump).into_iter().max_by(|a, b| value(a).total_cmp(&value(b))).unwrap()
}

/// Every sensible discard, the one the weights like most first. Each lists all of `cards`: those to keep, then those to bury.
pub fn discards(cards: &[Card], trump: usize, partner_card: Option<Card>) -> Vec<Vec<Card>> {
    let mut all: Vec<(f64, Vec<Card>)> = candidates(cards, trump).into_iter().map(|h| (value(&h, trump, partner_card), h)).collect();
    // Reversed first, so ties go the same way as in `choose`.
    all.reverse();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|(_, mut h)| {
        h.extend(cards.iter().filter(|c| !h.contains(c)).copied().collect::<Vec<_>>());
        h
    }).collect()
}

/// Describe a kept hand. `partner_card` is the called card if a partner holds it.
pub fn features(kept: &[Card], trump: usize, partner_card: Option<Card>) -> [f64; FEATURES] {
    let mut f = [0.0; FEATURES];
    let mut suits: [Vec<u8>; 5] = Default::default();
    for &c in kept {
        let (s, r) = effective(c, trump);
        suits[s].push(r);
    }
    let called = partner_card.map(|c| effective(c, trump));
    let trumps = if trump == NO_TRUMP { 0 } else { suits[trump].len() };
    f[0] = trumps as f64;
    for s in 0..4 {
        if s == trump {
            continue;
        }
        let v = &suits[s];
        let n = v.len();
        let has = |r: u8| v.contains(&r);
        let ours = |r: u8| has(r) || called == Some((s, r));
        let (ace, king, queen) = (12, 11, 10);
        let mut add = |i: usize, on: bool| f[i] += on as u8 as f64;
        add(1, has(ace));
        add(2, has(king) && ours(ace));
        add(3, has(king) && !ours(ace) && n >= 2);
        add(4, has(king) && !ours(ace) && n == 1);
        add(5, n == 0);
        add(6, n == 1);
        add(7, n == 2);
        add(8, n == 0 && trumps >= 6);
        add(9, called.map(|c| c.0) == Some(s) && n == 0);
        add(10, called.map(|c| c.0) == Some(s) && n == 1);
        f[11] += (n * n) as f64 / 10.0;
        f[12] += v.iter().map(|&r| r as f64 - 2.0).sum::<f64>() / 10.0;
        // Length and top honors are worth more together than apart.
        let honors = [ace, king, queen].into_iter().filter(|&r| ours(r)).count();
        f[13] += (n * honors) as f64 / 3.0;
        // Cards that win from the top down. A partner's called card counts if it fills a gap.
        f[14] += (0..=ace).rev().take_while(|&r| ours(r)).count().min(n) as f64;
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::card;

    #[test]
    fn counts_the_cards_that_win_from_the_top() {
        let top_run = |suit: usize, ranks: &[u8], partner| {
            let hand: Vec<Card> = ranks.iter().map(|&r| card(suit, r)).collect();
            features(&hand, NO_TRUMP, partner)[14]
        };
        assert_eq!(top_run(3, &[14, 13, 12, 9], None), 3.0);
        assert_eq!(top_run(3, &[14, 12], None), 1.0);
        assert_eq!(top_run(3, &[13, 12], None), 0.0);
        // A partner's ace fills the gap, but the king still wins only as many tricks as there are cards.
        assert_eq!(top_run(3, &[13, 12], Some(card(3, 14))), 2.0);
        assert_eq!(top_run(3, &[5], Some(card(3, 14))), 1.0);
        assert_eq!(top_run(3, &[13, 12], Some(card(0, 14))), 0.0);
    }
}
