//! Solve times on random deals: `cargo run --release --example bench`, or `-- 5` for five players.
use five_hundred::{cards::*, sim::*, solver::Solver};
fn main() {
    let players = std::env::args().nth(1).map_or(4, |s| s.parse().unwrap());
    std::thread::scope(|sc| {
        for (name, trump, call) in [("suit", 3, card(0, 14)), ("nt, holding joker", 4, card(0, 14)), ("nt, calling joker", 4, JOKER)] {
            sc.spawn(move || {
                let (mut sv, mut rng) = (Solver::new(), Rng::new(9));
                let mut ms: Vec<f64> = vec![];
                let mut alone = (0.0, 0);
                while ms.len() < 150 {
                    let mut d = deck(players);
                    d.retain(|&c| c != call && c != JOKER);
                    rng.shuffle(&mut d);
                    let mut hand = d[..10].to_vec();
                    if call != JOKER { hand[0] = JOKER; }
                    let t = std::time::Instant::now();
                    let o = play(&mut sv, &hand, players, trump, Some(call), 1, ms.len() as u32);
                    let e = t.elapsed().as_secs_f64() * 1e3;
                    if o.alone { alone.0 += e; alone.1 += 1; }
                    ms.push(e);
                }
                ms.sort_by(f64::total_cmp);
                println!("{name}: mean {:.1} ms, median {:.1}, 95th {:.1}, max {:.1}; alone mean {:.1} ({})",
                    ms.iter().sum::<f64>() / 150.0, ms[75], ms[142], ms[149], alone.0 / alone.1.max(1) as f64, alone.1);
            });
        }
    });
}
