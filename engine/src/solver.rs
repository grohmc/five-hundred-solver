//! Exact double-dummy solver: how many tricks the bidding side takes when
//! everybody sees all cards and plays perfectly.
//!
//! Null-window alpha-beta over whole tricks with a transposition table. Each
//! search also reports which high cards its result depended on (a `Cut`). The
//! table then matches any position with the same leader, the same number of
//! cards of each suit in each hand and the same owners of those high cards:
//! it does not matter who holds which of the cards below them.
//!
//! A house rule can force the called card onto the first trick of its suit. Until it
//! falls it is not interchangeable with its holder's other cards, so the table also
//! matches whether it is still held and how many of the holder's cards are above it.
//!
//! Suits 0..=3 are the real ones; suit 4 holds only the no-trump joker.

use crate::cards::{effective, Card, MAX_PLAYERS};

/// The table is made of 65,536 lists. Positions with the same suit lengths share one, and it has to keep
/// them all: some deals have hundreds, and solving them again and again can make a deal 15 times slower.
const LIST_BITS: u32 = 16;
/// Most entries in the table (32 MB). If it fills up it starts over, but only about one deal in a thousand
/// needs even a tenth of that.
const MAX_ENTRIES: usize = 1 << 20;
/// Marks the end of a list.
const END: u32 = u32::MAX;
const NO_MOVE: u8 = 255;

/// For each suit, the lowest rank that mattered; everything below is interchangeable.
type Cut = [u8; 4];
const NOTHING: Cut = [15; 4];

#[derive(Clone, Copy)]
struct Entry {
    /// Suit lengths and the state of the called card, from `Solver::key`.
    key: u64,
    /// Owners of the cards that mattered: `Solver::owners` must equal `high` on the bits in `mask`.
    high: u64,
    mask: u64,
    /// The next entry in its list.
    next: u32,
    /// Leader, tricks left and whether the no-trump joker is still out.
    place: u8,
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
    players: usize,
    hand: [[u16; 5]; MAX_PLAYERS],
    rem: [u16; 5],
    att: [bool; MAX_PLAYERS],
    trump: usize,
    /// The card that must go on the first trick of its suit: its holder's seat, its suit
    /// and its bit. The bit is 0 if there is no such card.
    called: (usize, usize, u16),
    /// Cards of suits 0..=2 in each hand, 4 bits each. With the hand size, that fixes suit 3 too.
    lens: u64,
    /// pattern[suit][mask]: the same for all masks whose cards have the same owners in
    /// the same order. The pattern of the top few cards is the top bits of the pattern.
    pattern: [Vec<u16>; 4],
    entries: Vec<Entry>,
    /// The first entry of each list, and the table it belongs to: older ones count as empty.
    lists: Vec<(u32, u32)>,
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

/// One card of suit `s` in player `p`'s hand, as counted by `Solver::lens`.
fn one(p: usize, s: usize) -> u64 {
    if s < 3 { 1 << (4 * (p * 3 + s)) } else { 0 }
}

/// The lowest of the `k` highest cards in `mask`.
fn lowest_of_top(mut mask: u16, k: u32) -> u8 {
    for _ in 1..k {
        mask ^= 1 << top(mask);
    }
    top(mask) as u8
}

/// The cut that covers what either of two results depended on.
fn both(a: Cut, b: Cut) -> Cut {
    std::array::from_fn(|s| a[s].min(b[s]))
}

impl Solver {
    pub fn new() -> Self {
        Solver {
            players: 4,
            hand: [[0; 5]; MAX_PLAYERS],
            rem: [0; 5],
            att: [false; MAX_PLAYERS],
            trump: 0,
            called: (0, 0, 0),
            lens: 0,
            pattern: Default::default(),
            entries: vec![],
            lists: vec![(0, END); 1 << LIST_BITS],
            gen: 0,
            nodes: 0,
        }
    }

    /// Tricks taken by the seats flagged in `att`. Hands must be equal in size,
    /// one for each player. `forced` must go on the first trick of its suit: its holder
    /// has to play it when the suit is led, and lead it before anything else in the suit.
    /// When they can't follow suit, they are free to play anything.
    pub fn solve(&mut self, hands: &[Vec<Card>], trump: usize, leader: usize, att: &[bool], forced: Option<Card>) -> u32 {
        self.forget();
        self.trump = trump;
        self.players = hands.len();
        self.att = [false; MAX_PLAYERS];
        self.att[..att.len()].copy_from_slice(att);
        self.hand = [[0; 5]; MAX_PLAYERS];
        self.rem = [0; 5];
        self.lens = 0;
        for (p, h) in hands.iter().enumerate() {
            for &c in h {
                let (s, r) = effective(c, trump);
                self.hand[p][s] |= 1 << r;
                self.rem[s] |= 1 << r;
                self.lens += one(p, s);
            }
        }
        self.called = (0, 0, 0);
        if let Some(c) = forced {
            let (s, r) = effective(c, trump);
            // The no-trump joker has no suit that could be led.
            if let (Some(p), 0..=3) = (hands.iter().position(|h| h.contains(&c)), s) {
                // The bit it will have once the suit is compacted.
                self.called = (p, s, 1 << (self.rem[s] & ((1 << r) - 1)).count_ones());
            }
        }
        for s in 0..4 {
            self.compact(s);
            self.find_patterns(s);
        }
        let n = hands[0].len() as i32;
        // Walk from a typical result towards the exact value.
        let mut v = (n * 7 / 10).max(1);
        if self.node(leader, n, v).0 {
            while v < n && self.node(leader, n, v + 1).0 {
                v += 1;
            }
        } else {
            v -= 1;
            while v > 0 && !self.node(leader, n, v).0 {
                v -= 1;
            }
        }
        v as u32
    }

    /// The defenders' cards that win a trick, in order, in one perfectly played game.
    /// Call it straight after `solve`, with the same hands and leader and its result.
    /// Where several plays are equally good, it takes the one the search tries first.
    pub fn losses(&mut self, hands: &[Vec<Card>], mut leader: usize, tricks: u32) -> Vec<Card> {
        // The solver numbers each suit's cards from the lowest one dealt.
        let mut cards: [Vec<Card>; 5] = Default::default();
        for &c in hands.iter().flatten() {
            cards[effective(c, self.trump).0].push(c);
        }
        for suit in &mut cards {
            suit.sort_by_key(|&c| effective(c, self.trump).1);
        }
        let mut lost = vec![];
        let mut v = tricks as i32;
        for n in (1..=hands[0].len() as i32).rev() {
            if v == n {
                break; // the bidding side takes the rest
            }
            let mut t = Trick { led: 0, suit: 0, rank: 0, winner: leader };
            let mut played = [(0u8, 0u8); MAX_PLAYERS];
            let mut p = leader;
            for pos in 0..self.players {
                let (moves, count) = if pos == 0 { self.leads(p, NO_MOVE) } else { self.replies(pos, p, &t) };
                for (i, m) in moves[..count].iter().enumerate() {
                    let s = m.suit as usize;
                    let wins = pos == 0 || self.beats(s, m.rank, &t);
                    // Of equal cards, win with the highest, as people do. The called card has no equals.
                    let equals = self.held(p, self.called.1) == 0;
                    let rank = if wins && equals { self.top_of_run(p, s, m.rank) } else { m.rank };
                    let next = if wins { Trick { led: m.led as usize, suit: s, rank, winner: p } } else { t };
                    played[pos] = (m.suit, rank);
                    self.hand[p][s] ^= 1 << rank;
                    self.lens -= one(p, s);
                    // Does this play keep the result? The last option must.
                    let good = i + 1 == count || {
                        let need = if self.att[p] { v } else { v + 1 };
                        self.follow(pos + 1, self.after(p), next, &mut played, n, need).0 == self.att[p]
                    };
                    if good {
                        t = next;
                        break;
                    }
                    self.hand[p][s] ^= 1 << rank;
                    self.lens += one(p, s);
                }
                p = self.after(p);
            }
            for &(s, r) in &played[..self.players] {
                self.rem[s as usize] ^= 1 << r;
            }
            if self.att[t.winner] {
                v -= 1;
            } else {
                lost.push(cards[t.suit][t.rank as usize]);
            }
            leader = t.winner;
        }
        lost
    }

    /// The highest card in player `p`'s hand that is as good as the one of rank `r`.
    fn top_of_run(&self, p: usize, s: usize, mut r: u8) -> u8 {
        loop {
            let above = self.rem[s] >> r >> 1;
            let next = r + 1 + above.trailing_zeros() as u8;
            if above == 0 || self.hand[p][s] >> next & 1 == 0 {
                return r;
            }
            r = next;
        }
    }

    /// Empty the table.
    fn forget(&mut self) {
        self.gen += 1;
        self.entries.clear();
    }

    /// The first entry in a list, or `END`.
    fn first(&self, list: usize) -> u32 {
        let (gen, first) = self.lists[list];
        if gen == self.gen { first } else { END }
    }

    /// The called card's bit if it is in suit `s` and player `p` still holds it, otherwise 0.
    fn held(&self, p: usize, s: usize) -> u16 {
        if (p, s) == (self.called.0, self.called.1) { self.hand[p][s] & self.called.2 } else { 0 }
    }

    /// What a table entry must match exactly: the suit lengths and, in the four bits they
    /// leave free, 0 once the called card is gone or 1 + its holder's cards above it.
    fn key(&self) -> u64 {
        let (p, s, bit) = self.called;
        let state = if self.held(p, s) == 0 { 0 } else { 1 + (self.hand[p][s] & !(bit | (bit - 1))).count_ones() };
        self.lens | (state as u64) << 60
    }

    /// Renumber a suit's cards 0, 1, 2... from the lowest one dealt.
    fn compact(&mut self, s: usize) {
        let all = self.rem[s];
        for hand in &mut self.hand[..self.players] {
            let mut packed = 0;
            for r in 0..15 {
                if hand[s] >> r & 1 == 1 {
                    packed |= 1 << (all & ((1 << r) - 1)).count_ones();
                }
            }
            hand[s] = packed;
        }
        self.rem[s] = ((1u32 << all.count_ones()) - 1) as u16;
    }

    /// Fill in `pattern` for a compacted suit.
    fn find_patterns(&mut self, s: usize) {
        let len = self.rem[s].count_ones() as usize;
        let owner = |r: usize| (0..self.players).find(|&p| self.hand[p][s] >> r & 1 == 1).unwrap();
        // prev[r][p]: player p's highest card below r.
        let mut prev = [[0u8; MAX_PLAYERS]; 16];
        for r in 0..len {
            prev[r + 1] = prev[r];
            prev[r + 1][owner(r)] = r as u8;
        }
        let owners: [usize; 15] = std::array::from_fn(|r| if r < len { owner(r) } else { 0 });
        // Move every card, highest first, up to its owner's first card below the
        // previous one. Masks with the same owners all end up the same.
        let t = &mut self.pattern[s];
        t.clear();
        t.resize(1 << len, 0);
        for m in 1..1usize << len {
            let above = t[m & (m - 1)];
            let from = if above == 0 { len } else { above.trailing_zeros() as usize };
            t[m] = above | 1 << prev[from][owners[m.trailing_zeros() as usize]];
        }
    }

    /// Who owns the remaining cards, 16 bits for each suit, counting only ranks from `cut` up.
    fn owners(&self, cut: &Cut) -> u64 {
        (0..4).fold(0, |k, s| k << 16 | self.pattern[s][(self.rem[s] >> cut[s] << cut[s]) as usize] as u64)
    }

    /// The cut that a table entry's `high` stands for in this position.
    fn cut_of(&self, high: u64) -> Cut {
        std::array::from_fn(|s| {
            let k = (high >> (48 - 16 * s) & 0xFFFF).count_ones();
            if k == 0 { NOTHING[s] } else { lowest_of_top(self.rem[s], k) }
        })
    }

    /// If `leader` can certainly cash `need` tricks without losing the lead, the cards that takes.
    fn cashable(&self, leader: usize, need: i32) -> Option<Cut> {
        let t = self.trump;
        let (mut trumps, mut side) = (0, 0);
        let mut runs = [0; 5];
        for s in 0..5 {
            let mine = self.hand[leader][s];
            if mine == 0 {
                continue;
            }
            // Length of my unbroken run from the top of the suit.
            let theirs = self.rem[s] & !mine;
            let mut run = if theirs == 0 { mine.count_ones() } else { (mine >> (top(theirs) + 1)).count_ones() };
            // The called card has to be led first, so it must be a winner too.
            let called = self.held(leader, s);
            if called != 0 && theirs > called {
                run = 0;
            }
            if s == t {
                trumps = run as i32;
                runs[s] = trumps;
                continue;
            }
            // Opponents holding trump must be made to follow.
            for p in 0..self.players {
                if self.att[p] != self.att[leader] && self.hand[p][t] != 0 {
                    run = run.min(self.hand[p][s].count_ones());
                }
            }
            side += run as i32;
            runs[s] = run as i32;
        }
        // A partner need not trump my winners until only trumps are left. That
        // first forced trump still wins the trick, but takes the lead away.
        for p in 0..self.players {
            if p != leader && self.att[p] == self.att[leader] && self.hand[p][t] != 0 {
                let others: u32 = (0..5).filter(|&s| s != t).map(|s| self.hand[p][s].count_ones()).sum();
                side = side.min(others as i32 + (trumps == 0) as i32);
            }
        }
        if trumps + side < need {
            return None;
        }
        // Count trumps first, then as many side winners as needed.
        let mut cut = NOTHING;
        let mut left = need;
        for s in std::iter::once(t).chain((0..5).filter(|&s| s != t)) {
            let k = runs[s].min(left);
            left -= k;
            if k > 0 && s < 4 && self.rem[s] != self.hand[leader][s] {
                cut[s] = lowest_of_top(self.hand[leader][s], k as u32);
                let called = self.held(leader, s);
                if called != 0 {
                    cut[s] = cut[s].min(called.trailing_zeros() as u8);
                }
            }
        }
        Some(cut)
    }

    /// Top trumps in one hand always win, whoever leads.
    fn trump_winners(&self, side: bool) -> i32 {
        let t = self.trump;
        let mut best = 0;
        for p in 0..self.players {
            if self.att[p] == side && self.hand[p][t] != 0 {
                let theirs = self.rem[t] & !self.hand[p][t];
                let run = if theirs == 0 { self.hand[p][t] } else { self.hand[p][t] >> (top(theirs) + 1) };
                best = best.max(run.count_ones() as i32);
            }
        }
        best
    }

    /// The cards behind the first `need` tricks counted by `trump_winners`.
    fn trump_winners_cut(&self, side: bool, need: i32) -> Option<Cut> {
        let t = self.trump;
        for p in 0..self.players {
            if self.att[p] == side && self.hand[p][t] != 0 {
                let mine = self.hand[p][t];
                let theirs = self.rem[t] & !mine;
                let run = if theirs == 0 { mine } else { mine >> (top(theirs) + 1) };
                if run.count_ones() as i32 >= need {
                    let mut cut = NOTHING;
                    if theirs != 0 {
                        cut[t] = lowest_of_top(mine, need as u32);
                    }
                    return Some(cut);
                }
            }
        }
        None
    }

    /// Can the bidding side take at least `need` of the remaining `n` tricks?
    /// Also says which cards that depended on.
    fn node(&mut self, leader: usize, n: i32, need: i32) -> (bool, Cut) {
        if need <= 0 {
            return (true, NOTHING);
        }
        if need > n {
            return (false, NOTHING);
        }
        self.nodes += 1;
        let side = self.att[leader];
        // Tricks the bidders need, and tricks the defenders need to stop them.
        for (who, goal) in [(true, need), (false, n - need + 1)] {
            if self.trump_winners(who) >= goal {
                return (who, self.trump_winners_cut(who, goal).unwrap());
            }
            if side == who {
                if let Some(cut) = self.cashable(leader, goal) {
                    return (who, cut);
                }
            }
        }

        let place = (leader as u8) << 5 | (n as u8) << 1 | (self.rem[4] != 0) as u8;
        let key = self.key();
        let hash = (key ^ (place as u64) << 56 ^ key >> 29).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let list = (hash >> (64 - LIST_BITS)) as usize;
        let owners = self.owners(&[0; 4]);
        let mut hint = NO_MOVE;
        let mut i = self.first(list);
        let mut before = END;
        while i != END {
            let e = self.entries[i as usize];
            if e.key == key && e.place == place {
                if hint == NO_MOVE {
                    hint = e.mv;
                }
                if owners & e.mask == e.high && (e.lo as i32 >= need || (e.hi as i32) < need) {
                    if before != END {
                        // Move it to the front.
                        self.entries[before as usize].next = e.next;
                        self.entries[i as usize].next = self.lists[list].1;
                        self.lists[list].1 = i;
                    }
                    return (e.lo as i32 >= need, self.cut_of(e.high));
                }
            }
            before = i;
            i = e.next;
        }

        let (moves, count) = self.leads(leader, hint);
        let mut result = !side;
        let mut cut = NOTHING;
        let mut best = NO_MOVE;
        let mut same = [0; 5];
        for m in &moves[..count] {
            let (s, bit) = (m.suit as usize, 1u16 << m.rank);
            if m.rank < same[s] {
                continue;
            }
            self.hand[leader][s] ^= bit;
            self.lens -= one(leader, s);
            let t = Trick { led: m.led as usize, suit: s, rank: m.rank, winner: leader };
            let mut played = [(0u8, 0u8); MAX_PLAYERS];
            played[0] = (m.suit, m.rank);
            let (r, c) = self.follow(1, self.after(leader), t, &mut played, n, need);
            self.hand[leader][s] ^= bit;
            self.lens += one(leader, s);
            let c = self.whole_run(leader, m, c);
            if r == side {
                result = side;
                cut = c;
                best = m.suit * 16 + (self.rem[s] & (bit - 1)).count_ones() as u8;
                break;
            }
            cut = both(cut, c);
            self.note_same(leader, m, &c, &mut same);
        }

        let high = self.owners(&cut);
        let mask = (0..4).fold(0, |k, s| {
            let h = (high >> (48 - 16 * s)) as u16;
            k << 16 | (h | h.wrapping_neg()) as u64
        });
        let (lo, hi) = if result { (need as u8, n as u8) } else { (0, need as u8 - 1) };
        if self.entries.len() == MAX_ENTRIES {
            self.forget();
        }
        let next = self.first(list);
        self.lists[list] = (self.gen, self.entries.len() as u32);
        self.entries.push(Entry { key, high, mask, next, place, lo, hi, mv: best });
        (result, cut)
    }

    /// Only the lowest of a run of equal cards is tried. If the cut separates
    /// them, lower it so that it covers the whole run.
    fn whole_run(&self, p: usize, m: &Play, mut cut: Cut) -> Cut {
        let (s, r) = (m.suit as usize, m.rank);
        if s < 4 && cut[s] > r {
            let theirs = (self.rem[s] & !self.hand[p][s]) >> r;
            let end = if theirs == 0 { 15 } else { r + theirs.trailing_zeros() as u8 };
            if self.hand[p][s] >> cut[s] != 0 && cut[s] < end {
                cut[s] = r;
            }
        }
        cut
    }

    /// After a play that failed: if its rank didn't matter, the player's other cards of the suit below
    /// the cut fail in the same way. `same` holds the rank below which that goes for each suit.
    fn note_same(&self, p: usize, m: &Play, cut: &Cut, same: &mut [u8; 5]) {
        let s = m.suit as usize;
        // The called card is never like the others, and it matters how many are above it.
        if s < 4 && m.rank < cut[s] && self.held(p, s) == 0 {
            same[s] = same[s].max(cut[s]);
        }
    }

    fn follow(&mut self, pos: usize, p: usize, t: Trick, played: &mut [(u8, u8); MAX_PLAYERS], n: i32, need: i32) -> (bool, Cut) {
        if pos == self.players {
            for &(s, r) in &played[..pos] {
                self.rem[s as usize] ^= 1 << r;
            }
            let won = self.att[t.winner] as i32;
            let (r, mut cut) = self.node(t.winner, n - 1, need - won);
            for &(s, r) in &played[..pos] {
                self.rem[s as usize] ^= 1 << r;
            }
            // The winner's rank only matters if it beat another card of its suit.
            if t.suit < 4 && played[..pos].iter().filter(|c| c.0 as usize == t.suit).count() > 1 {
                cut[t.suit] = cut[t.suit].min(t.rank);
            }
            return (r, cut);
        }
        let (moves, count) = self.replies(pos, p, &t);
        let side = self.att[p];
        let mut cut = NOTHING;
        let mut same = [0; 5];
        for m in &moves[..count] {
            let (s, bit) = (m.suit as usize, 1u16 << m.rank);
            if m.rank < same[s] {
                continue;
            }
            self.hand[p][s] ^= bit;
            self.lens -= one(p, s);
            let next = if self.beats(s, m.rank, &t) {
                Trick { led: t.led, suit: s, rank: m.rank, winner: p }
            } else {
                t
            };
            played[pos] = (m.suit, m.rank);
            let (r, c) = self.follow(pos + 1, self.after(p), next, played, n, need);
            self.hand[p][s] ^= bit;
            self.lens += one(p, s);
            let c = self.whole_run(p, m, c);
            if r == side {
                return (side, c);
            }
            cut = both(cut, c);
            self.note_same(p, m, &c, &mut same);
        }
        (!side, cut)
    }

    /// The next player clockwise.
    fn after(&self, p: usize) -> usize {
        if p + 1 == self.players { 0 } else { p + 1 }
    }

    fn beats(&self, s: usize, r: u8, t: &Trick) -> bool {
        if s == t.suit { r > t.rank } else { s == self.trump }
    }

    /// Calls `f` with one card from each run of equivalent cards in a hand's suit.
    /// The called card is a run of its own.
    fn each_distinct(&self, p: usize, s: usize, mut f: impl FnMut(u8)) {
        let mine = self.hand[p][s];
        let called = self.held(p, s);
        let mut m = mine;
        while m != 0 {
            let r = m.trailing_zeros() as u8;
            m &= m - 1;
            let below = self.rem[s] & ((1u16 << r) - 1);
            if below == 0 || mine >> top(below) & 1 == 0 || called & (1 << r | 1 << top(below)) != 0 {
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
                // No-trump joker lead: the leader names the suit to be followed. Naming one that
                // has run out can only help by sparing the called card. Its holder can't name its suit.
                let out_still = self.held(self.called.0, self.called.1) != 0;
                let mut any = false;
                for led in 0..4 {
                    if (self.rem[led] != 0 || out_still) && self.held(p, led) == 0 {
                        any = true;
                        push(&mut out, Play { suit: 4, rank: 0, led: led as u8, score: 20 });
                    }
                }
                if !any {
                    push(&mut out, Play { suit: 4, rank: 0, led: 0, score: 20 });
                }
                continue;
            }
            let called = self.held(p, s);
            let best = top(self.rem[s]) as u8;
            let holder = (0..self.players).find(|&q| self.hand[q][s] >> best & 1 == 1).unwrap_or(p);
            let ruffed = s != t && (0..self.players).any(|q| self.att[q] != side && self.hand[q][s] == 0 && self.hand[q][t] != 0);
            self.each_distinct(p, s, |r| {
                if called != 0 && called != 1 << r {
                    return; // the called card must be led first
                }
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
        let called = if must_follow { self.held(p, t.led) } else { 0 };
        for s in 0..5 {
            if self.hand[p][s] == 0 || (must_follow && s != t.led) {
                continue;
            }
            // Strongest card an opponent still to play holds in this suit.
            let mut threat = -1;
            let mut q = p;
            for _ in pos + 1..self.players {
                q = self.after(q);
                if self.att[q] != self.att[p] && self.hand[q][s] != 0 {
                    threat = threat.max(top(self.hand[q][s]));
                }
            }
            let len = self.hand[p][s].count_ones() as i32;
            self.each_distinct(p, s, |r| {
                if called != 0 && called != 1 << r {
                    return; // its suit is led, so the called card must be played
                }
                let wins = self.beats(s, r, t);
                let mut score = -(r as i32);
                if wins && !ours {
                    score += if r as i32 > threat { 60 } else { 10 };
                } else if s == self.trump && !must_follow {
                    score -= 30;
                } else if !must_follow {
                    score += len;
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
    use crate::cards::{card, deck, JOKER, NO_TRUMP};
    use crate::sim::Rng;

    /// Deliberately naive reference: plain minimax written straight from the rules.
    fn brute(hands: &mut [Vec<Card>], trump: usize, p: usize, att: &[bool], forced: Option<Card>, trick: &mut Vec<(usize, Card)>, led: usize) -> u32 {
        if trick.len() == hands.len() {
            let power = |c: Card| {
                let (s, r) = effective(c, trump);
                if c == JOKER { 1000 } else if s == trump { 100 + r as i32 } else if s == led { r as i32 } else { -1 }
            };
            let w = trick.iter().max_by_key(|x| power(x.1)).unwrap().0;
            let rest = if hands[0].is_empty() { 0 } else { brute(hands, trump, w, att, forced, &mut vec![], 9) };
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
        // The first trick of the called card's suit must have the called card on it.
        if let Some(f) = forced.filter(|f| hands[p].contains(f)) {
            let called = effective(f, trump).0;
            options.retain(|&(c, l)| c == f || l != called);
        }
        let mut best: Option<u32> = None;
        for (c, l) in options {
            let i = hands[p].iter().position(|&x| x == c).unwrap();
            hands[p].remove(i);
            trick.push((p, c));
            let mut tr = trick.clone();
            let v = brute(hands, trump, (p + 1) % hands.len(), att, forced, &mut tr, l);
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
    fn names_the_cards_that_beat_the_bidder() {
        // Spades are trump. The defender on the left holds the ace and king of hearts:
        // the ace gets the credit for the first trick, then the king.
        let hands = vec![
            vec![card(3, 12), card(3, 10), JOKER],
            vec![card(3, 14), card(3, 13), card(1, 5)],
            vec![card(3, 5), card(3, 6), card(3, 7)],
            vec![card(2, 5), card(2, 6), card(2, 7)],
        ];
        let mut sv = Solver::new();
        let v = sv.solve(&hands, 0, 0, &[true, false, true, false], None);
        assert_eq!(v, 1);
        assert_eq!(sv.losses(&hands, 0, v), [card(3, 14), card(3, 13)]);
    }

    #[test]
    fn matches_brute_force() {
        let mut rng = Rng::new(7);
        let mut solver = Solver::new();
        let mut seen = [0; 6];
        let mut cost = 0; // tricks lost to the called card being forced
        for i in 0..3000 {
            let players = 4 + i / 5 % 2;
            let n = if i % 10 == 0 { 4 } else { 3 };
            // Trim the deck half the time so trumps, bowers and the joker are common.
            let mut d = deck(players);
            if i % 2 == 0 {
                d.retain(|&c| c == JOKER || crate::cards::rank_of(c) >= 10);
            }
            rng.shuffle(&mut d);
            let mut hands: Vec<Vec<Card>> = d.chunks_exact(n).take(players).map(<[Card]>::to_vec).collect();
            let trump = i % (NO_TRUMP + 1);
            let mut att = vec![false; players];
            att[0] = true;
            let partner = rng.below(players);
            att[partner] = true; // partner == 0 means playing alone
            let leader = rng.below(players);
            // Without a house rule, then with each of the partner's cards as the called one.
            let calls = if partner == 0 { vec![] } else { hands[partner].clone() };
            let mut free = 0;
            for forced in std::iter::once(None).chain(calls.into_iter().map(Some)) {
                let want = brute(&mut hands, trump, leader, &att, forced, &mut vec![], 9);
                assert_eq!(solver.solve(&hands, trump, leader, &att, forced), want, "deal {i} {hands:?} trump {trump} leader {leader} {att:?} forced {forced:?}");
                if forced.is_none() {
                    seen[want as usize] += 1;
                    free = want;
                }
                // The rule only takes choices away from the bidding side.
                assert!(want <= free, "deal {i}");
                cost += free - want;
                // In no trump the joker has no suit to be forced in.
                assert!(want == free || forced != Some(JOKER) || trump != NO_TRUMP, "deal {i}");
                let lost = solver.losses(&hands, leader, want);
                assert_eq!(lost.len(), n - want as usize, "deal {i}");
                for (j, c) in lost.iter().enumerate() {
                    assert!(!lost[..j].contains(c) && (0..players).any(|p| !att[p] && hands[p].contains(c)), "deal {i} {lost:?}");
                }
            }
        }
        assert!(seen[..4].iter().all(|&x| x > 50), "{seen:?}");
        assert!(cost > 50, "the forced card cost only {cost} tricks");
    }

    #[test]
    fn called_card_goes_on_the_first_trick_of_its_suit() {
        // Tricks without the rule, then with it. The partner is seat 2.
        let solve = |hands: &[Vec<Card>], trump, leader, called| {
            let mut sv = Solver::new();
            let att = [true, false, true, false];
            [None, Some(called)].map(|forced| sv.solve(hands, trump, leader, &att, forced))
        };
        // The partner would rather play the five of hearts and let the bidder's lone king win.
        let hands = [
            vec![card(3, 13), card(0, 14)],
            vec![card(3, 12), card(3, 11)],
            vec![card(3, 14), card(3, 5)],
            vec![card(1, 5), card(1, 6)],
        ];
        // A defender leads a heart, so the called ace must go on it.
        assert_eq!(solve(&hands, NO_TRUMP, 1, card(3, 14)), [2, 1]);
        // The partner leads, and must start hearts with the called ace.
        assert_eq!(solve(&hands, NO_TRUMP, 2, card(3, 14)), [2, 1]);
        // On lead with another suit to play: the called club can wait.
        let hands = [
            vec![card(3, 6), card(3, 7)],
            vec![card(3, 8), card(3, 9)],
            vec![card(1, 5), card(3, 14)],
            vec![card(1, 14), card(1, 13)],
        ];
        assert_eq!(solve(&hands, NO_TRUMP, 2, card(1, 5)), [1, 1]);
        // Out of the suit led: the called joker need not beat the bidder's ace.
        let hands = [
            vec![card(3, 14), card(3, 13)],
            vec![card(3, 5), card(3, 6)],
            vec![JOKER, card(1, 5)],
            vec![card(1, 14), card(1, 13)],
        ];
        assert_eq!(solve(&hands, 0, 0, JOKER), [2, 2]);
        assert_eq!(solve(&hands, NO_TRUMP, 0, JOKER), [2, 2]);
    }

    #[test]
    fn called_joker_falls_on_the_first_trump_trick() {
        // Tricks without the rule, then with it. Spades are trump and the partner is seat 2.
        // The partner would rather play the five and keep the joker for the bidder's losing club.
        let hands = [
            vec![card(0, 11), card(1, 6)],
            vec![card(0, 12), card(3, 14)],
            vec![JOKER, card(0, 5)],
            vec![card(0, 13), card(0, 9)],
        ];
        let mut sv = Solver::new();
        let mut solve = |leader| [None, Some(JOKER)].map(|forced| sv.solve(&hands, 0, leader, &[true, false, true, false], forced));
        // A defender leads a trump, so the joker falls with the right bower.
        assert_eq!(solve(1), [2, 1]);
        // The partner has only trumps to lead, and must start with the joker.
        assert_eq!(solve(2), [2, 1]);
        // The bidder leads the club first, as the joker can trump it: only trump leads force it.
        assert_eq!(solve(0), [2, 2]);
    }
}
