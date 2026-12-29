//! Choosing which three cards to bury, using only what the bidder knows.
//!
//! Within a suit the lowest cards always go first, which leaves at most 20
//! sensible discards. A linear evaluator ranks them; its weights come from
//! `examples/tune.rs`, which regresses solver results on these features.

use crate::cards::{effective, Card, NO_TRUMP};

pub const FEATURES: usize = 16;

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

const SUIT_WEIGHTS: [f64; FEATURES] = [
    0.213, 0.634, 0.277, 0.157, 0.011, 0.144, 0.141, 0.005, 1.136, 0.450, 0.083, -0.152, -0.578, -0.124, -0.255, 0.163,
];
const NO_TRUMP_WEIGHTS: [f64; FEATURES] = [
    0.0, 0.697, 0.342, 0.141, 0.002, 0.276, 0.162, -0.039, 0.289, 0.266, 0.131, 0.0, -0.285, -0.113, 0.445, 0.266,
];

/// The ten cards to keep.
pub fn choose(cards: &[Card], trump: usize, partner_card: Option<Card>) -> Vec<Card> {
    let w = if trump == NO_TRUMP { &NO_TRUMP_WEIGHTS } else { &SUIT_WEIGHTS };
    let value = |h: &Vec<Card>| -> f64 { features(h, trump, partner_card).iter().zip(w).map(|(f, w)| f * w).sum() };
    candidates(cards, trump).into_iter().max_by(|a, b| value(a).total_cmp(&value(b))).unwrap()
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
        add(5, has(queen) && ours(ace) && ours(king));
        add(6, has(queen) && (ours(ace) != ours(king)));
        add(7, has(queen) && !ours(ace) && !ours(king) && n >= 3);
        add(8, n == 0);
        add(9, n == 1);
        add(10, n == 2);
        add(11, n == 0 && trumps >= 6);
        add(12, called.map(|c| c.0) == Some(s) && n == 0);
        add(13, called.map(|c| c.0) == Some(s) && n == 1);
        f[14] += (n * n) as f64 / 10.0;
        f[15] += v.iter().map(|&r| r as f64 - 2.0).sum::<f64>() / 10.0;
    }
    f
}
