//! Fit the discard weights: `cargo run --release --example tune -- suit 200`
//! or `-- nt 60` (mode, then number of hands, then players if not 4).
//!
//! For random biddable hands and kitties, every sensible discard is solved
//! over the same random layouts. A least-squares fit of the results gives the
//! weights; regret is then measured on hands left out of the fit.
use five_hundred::{cards::*, discard::*, sim::*, solver::Solver};

struct Row { f: [f64; FEATURES], fit: f64, check: f64 }
const WORLDS: usize = 40;

fn biddable(rng: &mut Rng, players: usize, nt: bool) -> (Vec<Card>, usize, Card) {
    loop {
        let mut d = deck(players);
        rng.shuffle(&mut d);
        let h = d[..10].to_vec();
        let aces: Vec<Card> = (0..4).map(|s| card(s, 14)).filter(|c| !h.contains(c)).collect();
        if nt {
            let joker = h.contains(&JOKER);
            // Needs the joker or an ace. With all five, there is nothing to call.
            if aces.len() == if joker { 0 } else { 4 } { continue }
            let call = if joker { aces[rng.below(aces.len())] } else { JOKER };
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

fn group(seed: u64, players: usize, nt: bool, sv: &mut Solver) -> Vec<Row> {
    let mut rng = Rng::new(seed);
    let (hand, trump, called) = biddable(&mut rng, players, nt);
    let d = deal(&hand, players, &mut rng);
    let mut all = hand;
    all.extend(&d.rest);
    let pc = (!all.contains(&called)).then_some(called);
    let worlds: Vec<_> = (0..WORLDS).map(|_| deal(&all, players, &mut rng).others).collect();
    candidates(&all, trump).into_iter().map(|kept| {
        let f = features(&kept, trump, pc);
        let mut sum = [0.0; 2];
        for (i, o) in worlds.iter().enumerate() {
            let hands: Vec<_> = std::iter::once(&kept).chain(o).cloned().collect();
            sum[i % 2] += sv.solve(&hands, trump, 0, &sides(o, called), None) as f64;
        }
        Row { f, fit: sum[0] / (WORLDS / 2) as f64, check: sum[1] / (WORLDS / 2) as f64 }
    }).collect()
}

fn regress(gs: &[Vec<Row>]) -> [f64; FEATURES] {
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
    let groups: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(if mode == "nt" { 60 } else { 200 });
    let players = std::env::args().nth(3).map_or(4, |s| s.parse().unwrap());
    for nt in [mode == "nt"] {
        let gs: Vec<Vec<Row>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..8u64).map(|t| sc.spawn(move || {
                let mut sv = Solver::new();
                (0..groups / 8).map(|i| group((i * 8 + t) * 7919 + 13, players, nt, &mut sv)).collect::<Vec<_>>()
            })).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let half = gs.len() / 2;
        let w = regress(&gs[..half]);
        let val = |r: &Row, w: &[f64; FEATURES]| r.f.iter().zip(w).map(|(a, b)| a * b).sum::<f64>();
        // Regret on held-out hands. The best discard is picked on one half of the
        // layouts and scored on the other, so luck does not flatter it.
        let (mut rule, mut sampled, mut avg) = (0.0, 0.0, 0.0);
        for g in &gs[half..] {
            let pick = |f: &dyn Fn(&Row) -> f64| g.iter().max_by(|a, b| f(a).total_cmp(&f(b))).unwrap().check;
            rule += pick(&|r| val(r, &w));
            sampled += pick(&|r| r.fit);
            avg += g.iter().map(|r| r.check).sum::<f64>() / g.len() as f64;
        }
        let n = (gs.len() - half) as f64;
        println!("{players} players, nt={nt}: mean tricks: rule {:.3}, best of 20 samples {:.3}, random sensible {:.3}", rule / n, sampled / n, avg / n);
        println!("{:.3?}", regress(&gs));
    }
}
