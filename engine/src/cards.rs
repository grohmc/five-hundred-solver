//! Cards, trump ordering and scoring.
//!
//! A card id is `suit * 11 + (rank - 4)` for ranks 4..=14 (J=11, Q=12, K=13,
//! A=14), or `JOKER`. Suits: 0 spades, 1 clubs, 2 diamonds, 3 hearts.
//! The black fours do not exist, leaving 42 cards plus the joker.

pub type Card = u8;
pub const JOKER: Card = 44;
pub const CARD_IDS: usize = 45;
/// Trump value meaning "no trump".
pub const NO_TRUMP: usize = 4;
const JACK: u8 = 11;

pub fn card(suit: usize, rank: u8) -> Card {
    (suit * 11) as u8 + rank - 4
}
pub fn suit_of(c: Card) -> usize {
    (c / 11) as usize
}
pub fn rank_of(c: Card) -> u8 {
    c % 11 + 4
}
pub fn exists(c: Card) -> bool {
    c <= JOKER && c != card(0, 4) && c != card(1, 4)
}
pub fn deck() -> Vec<Card> {
    (0..CARD_IDS as u8).filter(|&c| exists(c)).collect()
}
/// The other suit of the same colour.
pub fn partner_suit(s: usize) -> usize {
    s ^ 1
}

/// Suit the card belongs to for following suit, and its strength in that suit.
/// The left bower belongs to trump. With no trump, the joker is alone in suit 4.
/// Strengths are always below 13.
pub fn effective(c: Card, trump: usize) -> (usize, u8) {
    if c == JOKER {
        return if trump == NO_TRUMP { (4, 0) } else { (trump, 12) };
    }
    let (s, r) = (suit_of(c), rank_of(c));
    if trump != NO_TRUMP && r == JACK {
        if s == trump {
            return (trump, 11);
        }
        if s == partner_suit(trump) {
            return (trump, 10);
        }
    }
    // Close the gap left by the jack in the trump suit so aces stay below bowers.
    let v = if trump != NO_TRUMP && s == trump && r > JACK { r - 5 } else { r - 4 };
    (s, v)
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
    fn deck_is_43() {
        assert_eq!(deck().len(), 43);
    }

    #[test]
    fn trump_order() {
        // Hearts: joker, JH, JD, A, K, Q, 10 ... 4
        let order = [JOKER, card(3, 11), card(2, 11), card(3, 14), card(3, 13), card(3, 12),
            card(3, 10), card(3, 9), card(3, 8), card(3, 7), card(3, 6), card(3, 5), card(3, 4)];
        for w in order.windows(2) {
            let (a, b) = (effective(w[0], 3), effective(w[1], 3));
            assert_eq!((a.0, b.0), (3, 3));
            assert!(a.1 > b.1);
        }
        assert_eq!(effective(card(2, 11), 0).0, 2);
        assert_eq!(effective(card(2, 11), NO_TRUMP).0, 2);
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
