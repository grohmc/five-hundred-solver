//! Exact double-dummy solver: how many tricks the bidding side takes when
//! everybody sees all cards and plays perfectly.
//!
//! Null-window alpha-beta over whole tricks with a transposition table. Table
//! keys describe, suit by suit, only *who* owns the remaining cards from low
//! to high, so positions that differ in irrelevant spot cards share an entry.

use crate::cards::{effective, Card};

/// About a million entries (32 MB). Smaller tables thrash on hands with many free discards.
const TT_BITS: u32 = 20;
const NO_MOVE: u8 = 255;

#[derive(Clone, Copy)]
struct Entry {
    key: u128,
    gen: u32,
    lo: u8,
    hi: u8,
    /// Best lead: suit * 16 + number of remaining cards below it.
    mv: u8,
}

#[derive(Clone, Copy, Default)]
struct Play {
    suit: u8,
    rank: u8,
    /// Suit that must be followed (only differs from `suit` for a joker lead in no trump).
    led: u8,
    score: i32,
}

/// The trick so far.
#[derive(Clone, Copy)]
struct Trick {
    led: usize,
    suit: usize,
    rank: u8,
    winner: usize,
}

type Moves = ([Play; 16], usize);

pub struct Solver {
    hand: [[u16; 5]; 4],
    rem: [u16; 5],
    att: [bool; 4],
    trump: usize,
    /// owners[suit][mask]: sentinel 1, then the owner of each card in mask, base 4.
    owners: Vec<[u32; 8192]>,
    tt: Vec<Entry>,
    gen: u32,
    pub nodes: u64,
}

impl Default for Solver {
    fn default() -> Self {
        Self::new()
    }
}

fn top(mask: u16) -> i32 {
    15 - mask.leading_zeros() as i32
}

impl Solver {
    pub fn new() -> Self {
        let empty = Entry { key: 0, gen: 0, lo: 0, hi: 0, mv: NO_MOVE };
        Solver {
            hand: [[0; 5]; 4],
            rem: [0; 5],
            att: [false; 4],
            trump: 0,
            owners: vec![[1; 8192]; 4],
            tt: vec![empty; 1 << TT_BITS],
            gen: 0,
            nodes: 0,
        }
    }

    /// Tricks taken by the seats flagged in `att`. Hands must be equal in size.
    pub fn solve(&mut self, hands: &[Vec<Card>; 4], trump: usize, leader: usize, att: [bool; 4]) -> u32 {
        self.gen += 1;
        self.trump = trump;
        self.att = att;
        self.hand = [[0; 5]; 4];
        self.rem = [0; 5];
        for (p, h) in hands.iter().enumerate() {
            for &c in h {
                let (s, r) = effective(c, trump);
                self.hand[p][s] |= 1 << r;
                self.rem[s] |= 1 << r;
            }
        }
        for s in 0..4 {
            let mut owner = [0u32; 13];
            for p in 0..4 {
                for (r, o) in owner.iter_mut().enumerate() {
                    if self.hand[p][s] >> r & 1 == 1 {
                        *o = p as u32;
                    }
                }
            }
            let t = &mut self.owners[s];
            for m in 1..8192usize {
                let hi = m.ilog2() as usize;
                t[m] = t[m & !(1 << hi)] * 4 + owner[hi];
            }
        }
        let n = hands[0].len() as i32;
        // Walk from a typical result towards the exact value.
        let mut v = (n * 7 / 10).max(1);
        if self.node(leader, n, v) {
            while v < n && self.node(leader, n, v + 1) {
                v += 1;
            }
        } else {
            v -= 1;
            while v > 0 && !self.node(leader, n, v) {
                v -= 1;
            }
        }
        v as u32
    }

    fn key(&self, leader: usize) -> u128 {
        let mut k = leader as u128;
        let joker = if self.rem[4] == 0 {
            0
        } else {
            1 + (0..4).position(|p| self.hand[p][4] != 0).unwrap() as u128
        };
        k = k << 3 | joker;
        for s in 0..4 {
            k = k << 27 | self.owners[s][self.rem[s] as usize] as u128;
        }
        k
    }

    /// Tricks `leader` can certainly cash right now without losing the lead.
    fn cashable(&self, leader: usize) -> i32 {
        let t = self.trump;
        let (mut trumps, mut side) = (0, 0);
        for s in 0..5 {
            let mine = self.hand[leader][s];
            if mine == 0 {
                continue;
            }
            // Length of my unbroken run from the top of the suit.
            let theirs = self.rem[s] & !mine;
            let mut run = if theirs == 0 { mine.count_ones() } else { (mine >> (top(theirs) + 1)).count_ones() };
            if s == t {
                trumps = run as i32;
                continue;
            }
            // Opponents holding trump must be made to follow.
            for p in 0..4 {
                if self.att[p] != self.att[leader] && self.hand[p][t] != 0 {
                    run = run.min(self.hand[p][s].count_ones());
                }
            }
            side += run as i32;
        }
        // A partner need not trump my winners until only trumps are left. That
        // first forced trump still wins the trick, but takes the lead away.
        for p in 0..4 {
            if p != leader && self.att[p] == self.att[leader] && self.hand[p][t] != 0 {
                let others: u32 = (0..5).filter(|&s| s != t).map(|s| self.hand[p][s].count_ones()).sum();
                side = side.min(others as i32 + (trumps == 0) as i32);
            }
        }
        trumps + side
    }

    /// Top trumps in one hand always win, whoever leads.
    fn trump_winners(&self, side: bool) -> i32 {
        let t = self.trump;
        let mut best = 0;
        for p in 0..4 {
            if self.att[p] == side && self.hand[p][t] != 0 {
                let theirs = self.rem[t] & !self.hand[p][t];
                let run = if theirs == 0 { self.hand[p][t] } else { self.hand[p][t] >> (top(theirs) + 1) };
                best = best.max(run.count_ones() as i32);
            }
        }
        best
    }

    /// Can the bidding side take at least `need` of the remaining `n` tricks?
    fn node(&mut self, leader: usize, n: i32, need: i32) -> bool {
        if need <= 0 {
            return true;
        }
        if need > n {
            return false;
        }
        self.nodes += 1;
        let (mut sure_att, mut sure_def) = (self.trump_winners(true), self.trump_winners(false));
        let cash = self.cashable(leader);
        if self.att[leader] {
            sure_att = sure_att.max(cash);
        } else {
            sure_def = sure_def.max(cash);
        }
        if sure_att >= need {
            return true;
        }
        if n - sure_def < need {
            return false;
        }

        let key = self.key(leader);
        let slot = (((key ^ (key >> 61)) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - TT_BITS)) as usize;
        let e = self.tt[slot];
        let hit = e.gen == self.gen && e.key == key;
        if hit {
            if e.lo as i32 >= need {
                return true;
            }
            if (e.hi as i32) < need {
                return false;
            }
        }

        let (moves, count) = self.leads(leader, if hit { e.mv } else { NO_MOVE });
        let side = self.att[leader];
        let mut result = !side;
        let mut best = NO_MOVE;
        for m in &moves[..count] {
            let (s, bit) = (m.suit as usize, 1u16 << m.rank);
            self.hand[leader][s] ^= bit;
            let t = Trick { led: m.led as usize, suit: s, rank: m.rank, winner: leader };
            let mut played = [(0u8, 0u8); 4];
            played[0] = (m.suit, m.rank);
            let r = self.follow(1, (leader + 1) & 3, t, &mut played, n, need);
            self.hand[leader][s] ^= bit;
            if r == side {
                result = side;
                best = m.suit * 16 + (self.rem[s] & (bit - 1)).count_ones() as u8;
                break;
            }
        }

        let old = self.tt[slot];
        let same = old.gen == self.gen && old.key == key;
        let (mut lo, mut hi, mut mv) = if same { (old.lo, old.hi, old.mv) } else { (0, n as u8, NO_MOVE) };
        if result {
            lo = lo.max(need as u8);
        } else {
            hi = hi.min(need as u8 - 1);
        }
        if best != NO_MOVE {
            mv = best;
        }
        self.tt[slot] = Entry { key, gen: self.gen, lo, hi, mv };
        result
    }

    fn follow(&mut self, pos: usize, p: usize, t: Trick, played: &mut [(u8, u8); 4], n: i32, need: i32) -> bool {
        if pos == 4 {
            for &(s, r) in played.iter() {
                self.rem[s as usize] ^= 1 << r;
            }
            let won = self.att[t.winner] as i32;
            let r = self.node(t.winner, n - 1, need - won);
            for &(s, r) in played.iter() {
                self.rem[s as usize] ^= 1 << r;
            }
            return r;
        }
        let (moves, count) = self.replies(pos, p, &t);
        let side = self.att[p];
        for m in &moves[..count] {
            let (s, bit) = (m.suit as usize, 1u16 << m.rank);
            self.hand[p][s] ^= bit;
            let next = if self.beats(s, m.rank, &t) {
                Trick { led: t.led, suit: s, rank: m.rank, winner: p }
            } else {
                t
            };
            played[pos] = (m.suit, m.rank);
            let r = self.follow(pos + 1, (p + 1) & 3, next, played, n, need);
            self.hand[p][s] ^= bit;
            if r == side {
                return side;
            }
        }
        !side
    }

    fn beats(&self, s: usize, r: u8, t: &Trick) -> bool {
        if s == t.suit { r > t.rank } else { s == self.trump }
    }

    /// Calls `f` with one card from each run of equivalent cards in a hand's suit.
    fn each_distinct(&self, p: usize, s: usize, mut f: impl FnMut(u8)) {
        let mine = self.hand[p][s];
        let mut m = mine;
        while m != 0 {
            let r = m.trailing_zeros() as u8;
            m &= m - 1;
            let below = self.rem[s] & ((1u16 << r) - 1);
            if below == 0 || mine >> top(below) & 1 == 0 {
                f(r);
            }
        }
    }

    fn leads(&self, p: usize, hint: u8) -> Moves {
        let mut out: Moves = ([Play::default(); 16], 0);
        let t = self.trump;
        let side = self.att[p];
        for s in 0..5 {
            if self.hand[p][s] == 0 {
                continue;
            }
            if s == 4 {
                // No-trump joker lead: the leader names the suit to be followed.
                let mut any = false;
                for led in 0..4 {
                    if self.rem[led] != 0 {
                        any = true;
                        push(&mut out, Play { suit: 4, rank: 0, led: led as u8, score: 20 });
                    }
                }
                if !any {
                    push(&mut out, Play { suit: 4, rank: 0, led: 0, score: 20 });
                }
                continue;
            }
            let best = top(self.rem[s]) as u8;
            let holder = (0..4).find(|&q| self.hand[q][s] >> best & 1 == 1).unwrap_or(p);
            let ruffed = s != t && (0..4).any(|q| self.att[q] != side && self.hand[q][s] == 0 && self.hand[q][t] != 0);
            self.each_distinct(p, s, |r| {
                let run_top = self.rem[s] >> r == (self.hand[p][s] >> r);
                let mut score = -(r as i32);
                if ruffed {
                    score -= 20;
                } else if run_top {
                    score += 60;
                } else if self.att[holder] == side {
                    score += 40;
                }
                if s == t {
                    score += if side { 15 } else { -10 };
                }
                if hint != NO_MOVE
                    && hint >> 4 == s as u8
                    && (hint & 15) as u32 == (self.rem[s] & ((1 << r) - 1)).count_ones()
                {
                    score += 1000;
                }
                push(&mut out, Play { suit: s as u8, rank: r, led: s as u8, score });
            });
        }
        out
    }

    fn replies(&self, pos: usize, p: usize, t: &Trick) -> Moves {
        let mut out: Moves = ([Play::default(); 16], 0);
        let ours = self.att[t.winner] == self.att[p];
        let must_follow = self.hand[p][t.led] != 0;
        for s in 0..5 {
            if self.hand[p][s] == 0 || (must_follow && s != t.led) {
                continue;
            }
            // Strongest card an opponent still to play holds in this suit.
            let mut threat = -1;
            for k in 1..(4 - pos) {
                let q = (p + k) & 3;
                if self.att[q] != self.att[p] && self.hand[q][s] != 0 {
                    threat = threat.max(top(self.hand[q][s]));
                }
            }
            let len = self.hand[p][s].count_ones() as i32;
            self.each_distinct(p, s, |r| {
                let wins = self.beats(s, r, t);
                let mut score = -(r as i32);
                if wins && !ours {
                    score += if r as i32 > threat { 60 } else { 10 };
                } else if s == self.trump && !must_follow {
                    score -= 30;
                } else if !must_follow {
                    score -= len;
                }
                push(&mut out, Play { suit: s as u8, rank: r, led: t.led as u8, score });
            });
        }
        out
    }
}

/// Insert keeping the list sorted by descending score.
fn push(out: &mut Moves, m: Play) {
    let mut i = out.1;
    while i > 0 && out.0[i - 1].score < m.score {
        out.0[i] = out.0[i - 1];
        i -= 1;
    }
    out.0[i] = m;
    out.1 += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{deck, JOKER, NO_TRUMP};
    use crate::sim::Rng;

    /// Deliberately naive reference: plain minimax written straight from the rules.
    fn brute(hands: &mut [Vec<Card>; 4], trump: usize, p: usize, att: [bool; 4], trick: &mut Vec<(usize, Card)>, led: usize) -> u32 {
        if trick.len() == 4 {
            let power = |c: Card| {
                let (s, r) = effective(c, trump);
                if c == JOKER { 1000 } else if s == trump { 100 + r as i32 } else if s == led { r as i32 } else { -1 }
            };
            let w = trick.iter().max_by_key(|x| power(x.1)).unwrap().0;
            let rest = if hands[0].is_empty() { 0 } else { brute(hands, trump, w, att, &mut vec![], 9) };
            return rest + att[w] as u32;
        }
        let mut options = vec![];
        for &c in &hands[p] {
            let s = effective(c, trump).0;
            if trick.is_empty() {
                if s == 4 { (0..4).for_each(|x| options.push((c, x))) } else { options.push((c, s)) }
            } else if s == led || hands[p].iter().all(|&d| effective(d, trump).0 != led) {
                options.push((c, led));
            }
        }
        let mut best: Option<u32> = None;
        for (c, l) in options {
            let i = hands[p].iter().position(|&x| x == c).unwrap();
            hands[p].remove(i);
            trick.push((p, c));
            let mut tr = trick.clone();
            let v = brute(hands, trump, (p + 1) % 4, att, &mut tr, l);
            trick.pop();
            hands[p].insert(i, c);
            best = Some(match best {
                None => v,
                Some(b) if att[p] => b.max(v),
                Some(b) => b.min(v),
            });
        }
        best.unwrap()
    }

    #[test]
    fn matches_brute_force() {
        let mut rng = Rng::new(7);
        let mut solver = Solver::new();
        let mut seen = [0; 6];
        for i in 0..3000 {
            let n = if i % 10 == 0 { 4 } else { 3 };
            // Trim the deck half the time so trumps, bowers and the joker are common.
            let mut d = deck();
            if i % 2 == 0 {
                d.retain(|&c| c == JOKER || crate::cards::rank_of(c) >= 10);
            }
            rng.shuffle(&mut d);
            let mut hands: [Vec<Card>; 4] = std::array::from_fn(|p| d[p * n..(p + 1) * n].to_vec());
            let trump = i % (NO_TRUMP + 1);
            let mut att = [true, false, false, false];
            let partner = rng.below(4);
            att[partner] = true; // partner == 0 means playing alone
            let leader = rng.below(4);
            let want = brute(&mut hands, trump, leader, att, &mut vec![], 9);
            assert_eq!(solver.solve(&hands, trump, leader, att), want, "deal {i} {hands:?} trump {trump} leader {leader} {att:?}");
            seen[want as usize] += 1;
        }
        assert!(seen[..4].iter().all(|&x| x > 50), "{seen:?}");
    }
}
