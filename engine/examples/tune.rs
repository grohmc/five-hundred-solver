//! Fit a set of discard weights: `cargo run --release --example tune -- suit 480`
//! (mode, then number of hands, then players if not 4). The modes are `suit`, and for no trump
//! `joker` if the bidder holds the joker and `no-joker` if not.
//!
//! For random biddable hands and kitties, every sensible discard is solved
//! over the same random layouts. A least-squares fit of the results gives the
//! weights; regret is then measured on hands left out of the fit.
use five_hundred::{cards::{card, deck, effective, partner_suit, suit_of, Card, JOKER, NO_TRUMP}, discard::*, sim::*, solver::Solver};

struct Row { f: [f64; FEATURES], fit: f64, check: f64 }
const WORLDS: usize = 40;
/// Discards of each hand used for the final fit: the best by a first fit on all of them. The others
/// are never close to being picked, and there are enough of them to drown out the ones that matter.
const CLOSE: usize = 8;

fn biddable(rng: &mut Rng, players: usize, mode: &str) -> (Vec<Card>, usize, Card) {
    // A quarter of the hands without the joker call it. Settled before dealing, as more hands can.
    let call_joker = mode == "no-joker" && rng.below(4) == 0;
    loop {
        let mut d = deck(players);
        rng.shuffle(&mut d);
        let h = d[..10].to_vec();
        let aces: Vec<Card> = (0..4).map(|s| card(s, 14)).filter(|c| !h.contains(c)).collect();
        if mode != "suit" {
            if h.contains(&JOKER) != (mode == "joker") { continue }
            // The hand needs the joker, or an ace to call it, or two aces to do without. Calls a missing ace otherwise.
            let enough = if mode == "joker" { 0 } else if call_joker { 1 } else { 2 };
            if 4 - aces.len() < enough || aces.is_empty() { continue }
            let call = if call_joker { JOKER } else { aces[rng.below(aces.len())] };
            return (h, NO_TRUMP, call);
        }
        let t = rng.below(4);
        let power = [JOKER, card(t, 11), card(partner_suit(t), 11)];
        let n = h.iter().filter(|&&c| effective(c, t).0 == t).count();
        if n < 4 || n == 4 && !power.iter().any(|c| h.contains(c)) { continue }
        let high = power.iter().copied().find(|c| !h.contains(c));
        let side: Vec<Card> = aces.into_iter().filter(|&c| suit_of(c) != t).collect();
        let call = if rng.below(2) == 0 { high } else { None }.or(side.first().copied()).or(high);
        if let Some(c) = call { return (h, t, c) }
    }
}

fn group(seed: u64, players: usize, mode: &str, sv: &mut Solver) -> Vec<Row> {
    let mut rng = Rng::new(seed);
    let (all, trump, called) = loop {
        let (mut all, trump, called) = biddable(&mut rng, players, mode);
        all.extend(deal(&all, players, &mut rng).rest);
        // If the joker turns up in the kitty, the bidder holds it after all.
        if mode != "no-joker" || !all.contains(&JOKER) { break (all, trump, called) }
    };
    let pc = partner_card(&all, Some(called));
    let worlds: Vec<_> = (0..WORLDS).map(|_| deal(&all, players, &mut rng).others).collect();
    candidates(&all, trump).into_iter().map(|kept| {
        let f = features(&kept, trump, pc);
        let mut sum = [0.0; 2];
        for (i, o) in worlds.iter().enumerate() {
            let hands: Vec<_> = std::iter::once(&kept).chain(o).cloned().collect();
            sum[i % 2] += sv.solve(&hands, trump, 0, &sides(o, called), pc) as f64;
        }
        Row { f, fit: sum[0] / (WORLDS / 2) as f64, check: sum[1] / (WORLDS / 2) as f64 }
    }).collect()
}

fn score(r: &Row, w: &[f64; FEATURES]) -> f64 {
    r.f.iter().zip(w).map(|(a, b)| a * b).sum()
}

/// Fit all the discards, then only the best few of each hand by that fit.
fn fit(gs: &[Vec<Row>]) -> [f64; FEATURES] {
    let mut close: Vec<Vec<&Row>> = gs.iter().map(|g| g.iter().collect()).collect();
    let first = regress(&close);
    for g in &mut close {
        g.sort_by(|a, b| score(b, &first).total_cmp(&score(a, &first)));
        g.truncate(CLOSE);
    }
    regress(&close)
}

fn regress(gs: &[Vec<&Row>]) -> [f64; FEATURES] {
    let mut a = [[0.0; FEATURES + 1]; FEATURES];
    for g in gs {
        let n = g.len() as f64;
        let mean = |k: usize| g.iter().map(|r| r.f[k]).sum::<f64>() / n;
        let m: Vec<f64> = (0..FEATURES).map(mean).collect();
        let my = g.iter().map(|r| r.fit + r.check).sum::<f64>() / n;
        for r in g {
            for i in 0..FEATURES {
                for j in 0..FEATURES { a[i][j] += (r.f[i] - m[i]) * (r.f[j] - m[j]); }
                a[i][FEATURES] += (r.f[i] - m[i]) * (r.fit + r.check - my) / 2.0;
            }
        }
    }
    for i in 0..FEATURES { a[i][i] += 1.0; }
    for i in 0..FEATURES {
        let p = a[i];
        for (j, row) in a.iter_mut().enumerate() {
            if j != i { let k = row[i] / p[i]; for c in 0..=FEATURES { row[c] -= k * p[c]; } }
        }
    }
    std::array::from_fn(|i| a[i][FEATURES] / a[i][i])
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or("suit".into());
    assert!(["suit", "joker", "no-joker"].contains(&mode.as_str()), "the modes are suit, joker and no-joker");
    let groups: u64 = std::env::args().nth(2).map_or(480, |s| s.parse().unwrap());
    let players = std::env::args().nth(3).map_or(4, |s| s.parse().unwrap());
    let gs: Vec<Vec<Row>> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..8u64).map(|t| {
            let mode = &mode;
            sc.spawn(move || {
                let mut sv = Solver::new();
                (0..groups / 8).map(|i| group((i * 8 + t) * 7919 + 13, players, mode, &mut sv)).collect::<Vec<_>>()
            })
        }).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let half = gs.len() / 2;
    let w = fit(&gs[..half]);
    // Regret on held-out hands. The best discard is picked on one half of the
    // layouts and scored on the other, so luck does not flatter it.
    let (mut rule, mut sampled, mut avg) = (0.0, 0.0, 0.0);
    for g in &gs[half..] {
        let pick = |f: &dyn Fn(&Row) -> f64| g.iter().max_by(|a, b| f(a).total_cmp(&f(b))).unwrap().check;
        rule += pick(&|r| score(r, &w));
        sampled += pick(&|r| r.fit);
        avg += g.iter().map(|r| r.check).sum::<f64>() / g.len() as f64;
    }
    let n = (gs.len() - half) as f64;
    println!("{players} players, {mode}: mean tricks: rule {:.3}, best of 20 samples {:.3}, random sensible {:.3}", rule / n, sampled / n, avg / n);
    println!("{:.3?}", fit(&gs));
}
