//! Choosing which three cards to bury, using only what the bidder knows.
//!
//! Within a suit the lowest cards always go first, which leaves at most 20
//! sensible discards. A linear evaluator ranks them; its weights come from
//! `examples/tune.rs`, which regresses solver results on these features.

use crate::cards::{effective, Card, NO_TRUMP};

pub const FEATURES: usize = 14;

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

// In the order `features` lists them. Fitted on 4 players and a called partner,
// with `tune -- suit 480` and `tune -- nt 480`, and used for every kind of game.
const SUIT_WEIGHTS: [f64; FEATURES] = [
    0.056, 0.689, 0.208, 0.170, -0.001, 1.394, 0.596, 0.137, -0.191, -0.438, -0.044, -0.635, 0.054, 0.209,
];
const NO_TRUMP_WEIGHTS: [f64; FEATURES] = [
    0.0, 0.739, 0.159, 0.150, 0.009, -0.058, 0.091, 0.083, 0.0, -0.258, 0.006, 0.400, 0.114, 0.323,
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
    }
    f
}
