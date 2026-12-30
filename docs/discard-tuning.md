# Tuning the discard weights

After picking up the kitty, the bidder has 13 cards and must bury three.
`choose()` in [`discard.rs`](../engine/src/discard.rs) decides which, by scoring every
sensible set of ten cards to keep and taking the best:

    score = weight 0 × feature 0 + weight 1 × feature 1 + ...

[`tune.rs`](../engine/examples/tune.rs) finds the weights by solving many hands and fitting to the results.
Solving every option inside the app would be far slower, and the solver sees all
hands, which the bidder can't. The rule sees only the bidder's 13 cards and whether
a partner holds the called card.

There are two sets of weights, `SUIT_WEIGHTS` and `NO_TRUMP_WEIGHTS`. Each is used
for 4 and 5 players, and for called and fixed partners.

## Features

Computed by `features()` from the ten cards kept. All except the first are added up
over the side suits (in no trump, all four suits). "Our side" has a card if the
bidder keeps it or it is the called card and a partner holds it.

| # | Feature |
|---|---|
| 0 | Number of trumps (0 in no trump) |
| 1 | Ace |
| 2 | King, when our side has the ace |
| 3 | King without the ace, with at least one other card in the suit |
| 4 | King without the ace, alone in the suit |
| 5 | Void |
| 6 | Singleton |
| 7 | Doubleton |
| 8 | Void, when keeping six or more trumps |
| 9 | Void in the called card's suit |
| 10 | Singleton in the called card's suit |
| 11 | Suit length squared, / 10 |
| 12 | Sum of card ranks, / 10 (a 4 counts 0, an ace 10) |
| 13 | Suit length × how many of its A, K and Q our side has, / 3 |

9 and 10 are 0 when there is no called card or it was in the kitty. The joker in no
trump belongs to no suit, so it adds nothing; it is never buried.

## Method

1. **Deal a hand worth bidding**, call a card and add a random kitty.
   - Suit: at least five trumps, or four including the joker or a bower. Calls one of those it lacks, or a side ace.
   - No trump: the joker or at least one ace. Calls the joker, or a missing ace if
     holding it.
2. **List the sensible discards.** Within a suit the lowest cards go first, which
   leaves at most 20.
3. **Solve each one** over the same 40 random layouts of the other hands, and average
   the tricks taken.
4. **Fit** those averages to the features by least squares, with a small ridge
   penalty. Tricks and features are first centered within each hand, so the weights
   learn which discard is better, not which hand is better.
5. **Test** weights fitted on the first half of the hands against the second half.
   The weights printed at the end are fitted on all of them.

## Results

From step 5, with 480 hands for each kind of bid:

| Mean tricks on held-out hands | Suit | No trump |
|---|---|---|
| The rule | 8.126 | 8.103 |
| Best of 20 samples: solve each discard over 20 layouts, take the best | 8.124 | 8.108 |
| Average sensible discard | 7.406 | 7.689 |

## Running it

From `engine/`:

    cargo run --release --example tune -- suit 480
    cargo run --release --example tune -- nt 480

The arguments are the mode, the number of hands, and the players if not 4. These two
commands produced the current weights and the results above; running both at once took
about 6 minutes on an 8-core Mac.

`tune` only prints the weights. To use them, paste them into `discard.rs`, then run
`cargo test` and `./build.sh`. Refit both sets after changing `features()` or the
rules of the game.

## Limits

- Results assume everyone plays perfectly with all hands visible, so the weights
  favor discards that suit that kind of play.
- The weights are fitted only on 4-player hands with a called partner. Fitting 5 players
  or fixed partners separately does give different weights, but they play about the
  same: the most gained was about 0.03 tricks a hand, in no trump with a fixed partner,
  and the rest gained less than 0.02.
- The fit lets the partner keep the called card back. When it must go on the first trick of
  its suit (the app's default), the weights still pick discards as good as the best of 20
  samples, to within about 0.03 tricks a hand (96 hands for each kind of bid).
- The features overlap, so a single weight says little on its own.
