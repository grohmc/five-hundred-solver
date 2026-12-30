//! Cards, trump ordering and scoring.
//!
//! A card id is `suit * 13 + (rank - 2)` for ranks 2..=14 (J=11, Q=12, K=13,
//! A=14), or `JOKER`. Suits: 0 spades, 1 clubs, 2 diamonds, 3 hearts.
//! Five players use every card; four leave out the 2s, 3s and black 4s.

pub type Card = u8;
pub const JOKER: Card = 52;
/// Largest supported table; the smallest is four.
pub const MAX_PLAYERS: usize = 5;
/// Trump value meaning "no trump".
pub const NO_TRUMP: usize = 4;
const JACK: u8 = 11;

pub fn card(suit: usize, rank: u8) -> Card {
    (suit * 13) as u8 + rank - 2
}
pub fn suit_of(c: Card) -> usize {
    (c / 13) as usize
}
pub fn rank_of(c: Card) -> u8 {
    c % 13 + 2
}
/// Is the card in the deck for this many players?
pub fn exists(c: Card, players: usize) -> bool {
    let lowest = match (players, suit_of(c)) {
        (5, _) => 2,
        (_, 0 | 1) => 5,
        _ => 4,
    };
    c == JOKER || (c < JOKER && rank_of(c) >= lowest)
}
/// Ten cards for each player and three for the kitty.
pub fn deck(players: usize) -> Vec<Card> {
    (0..=JOKER).filter(|&c| exists(c, players)).collect()
}
/// The other suit of the same colour.
pub fn partner_suit(s: usize) -> usize {
    s ^ 1
}

/// Suit the card belongs to for following suit, and its strength in that suit.
/// The left bower belongs to trump. With no trump, the joker is alone in suit 4.
/// Strengths are always below 15.
pub fn effective(c: Card, trump: usize) -> (usize, u8) {
    if c == JOKER {
        return if trump == NO_TRUMP { (4, 0) } else { (trump, 14) };
    }
    let (s, r) = (suit_of(c), rank_of(c));
    if trump != NO_TRUMP && r == JACK {
        if s == trump {
            return (trump, 13);
        }
        if s == partner_suit(trump) {
            return (trump, 12);
        }
    }
    // Close the gap left by the jack in the trump suit so aces stay below bowers.
    let v = if trump != NO_TRUMP && s == trump && r > JACK { r - 3 } else { r - 2 };
    (s, v)
}

/// The card to call in `suit`: the highest one not in `hand`, if it lacks any.
/// Bowers are trumps here, as in play: with the right bower in hand, the left bower is the
/// highest trump missing. The joker is left out, as only some house rules allow calling it.
pub fn highest_missing(hand: &[Card], players: usize, trump: usize, suit: usize) -> Option<Card> {
    let missing = deck(players).into_iter().filter(|&c| c != JOKER && !hand.contains(&c));
    missing.filter(|&c| effective(c, trump).0 == suit).max_by_key(|&c| effective(c, trump).1)
}

/// Avondale value of a bid of `tricks` (6..=10).
pub fn bid_value(trump: usize, tricks: u32) -> i32 {
    40 + 20 * trump as i32 + 100 * (tricks as i32 - 6)
}

/// Points for the bidding side: lose the bid if set; all ten tricks pay at least 250.
pub fn score(trump: usize, bid: u32, taken: u32) -> i32 {
    let v = bid_value(trump, bid);
    if taken < bid {
        -v
    } else if taken == 10 {
        v.max(250)
    } else {
        v
    }
}

/// Points for the defenders: 10 for each trick they take, whether or not the bid makes.
pub fn defender_points(taken: u32) -> i32 {
    10 * (10 - taken as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decks_deal_out_evenly() {
        assert_eq!(deck(4).len(), 4 * 10 + 3);
        assert_eq!(deck(5).len(), 5 * 10 + 3);
        assert!(exists(card(2, 4), 4) && !exists(card(1, 4), 4) && !exists(card(2, 3), 4));
    }

    #[test]
    fn trump_order() {
        // Hearts: joker, JH, JD, A, K, Q, 10 ... 2
        let order = [JOKER, card(3, 11), card(2, 11), card(3, 14), card(3, 13), card(3, 12),
            card(3, 10), card(3, 9), card(3, 8), card(3, 7), card(3, 6), card(3, 5), card(3, 4), card(3, 3), card(3, 2)];
        for w in order.windows(2) {
            let (a, b) = (effective(w[0], 3), effective(w[1], 3));
            assert_eq!((a.0, b.0), (3, 3));
            assert!(a.1 > b.1);
        }
        assert_eq!(effective(card(2, 11), 0).0, 2);
        assert_eq!(effective(card(2, 11), NO_TRUMP).0, 2);
    }

    #[test]
    fn calls_follow_the_trump_order() {
        let calls = |hand: &[Card], players, trump| [0, 1, 2, 3].map(|s| highest_missing(hand, players, trump, s));
        let (js, jc, ace) = (card(0, 11), card(1, 11), |s| Some(card(s, 14)));
        // Spades are trump: right bower, then left bower, then ace. The joker is never called.
        assert_eq!(calls(&[], 4, 0), [Some(js), ace(1), ace(2), ace(3)]);
        assert_eq!(calls(&[js], 4, 0), [Some(jc), ace(1), ace(2), ace(3)]);
        assert_eq!(calls(&[js, jc], 4, 0), [ace(0), ace(1), ace(2), ace(3)]);
        // The left bower is not a club, so below the queen comes the 10. In no trump it is.
        let clubs = [14, 13, 12].map(|r| card(1, r));
        assert_eq!(calls(&clubs, 4, 0)[1], Some(card(1, 10)));
        assert_eq!(calls(&clubs, 4, NO_TRUMP), [ace(0), Some(jc), ace(2), ace(3)]);
        // Holding a whole suit leaves nothing to call there. Five players have lower cards too.
        let spades: Vec<Card> = (5..=14).map(|r| card(0, r)).collect();
        assert_eq!(calls(&spades, 4, NO_TRUMP)[0], None);
        assert_eq!(calls(&spades, 4, 0)[0], Some(jc));
        assert_eq!(calls(&spades, 5, NO_TRUMP)[0], Some(card(0, 4)));
    }

    #[test]
    fn scoring() {
        assert_eq!(bid_value(0, 6), 40);
        assert_eq!(bid_value(3, 7), 200);
        assert_eq!(bid_value(NO_TRUMP, 10), 520);
        assert_eq!(score(0, 6, 5), -40);
        assert_eq!(score(0, 6, 9), 40);
        assert_eq!(score(0, 6, 10), 250);
        assert_eq!(score(3, 9, 10), 400);
        assert_eq!(defender_points(10), 0);
        assert_eq!(defender_points(7), 30);
    }
}
