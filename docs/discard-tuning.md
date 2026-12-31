# Tuning the discard weights

After picking up the kitty, the bidder has 13 cards and must bury three.
`choose()` in [`discard.rs`](../engine/src/discard.rs) decides which, by scoring every
sensible set of ten cards to keep and taking the best:

    score = weight 0 × feature 0 + weight 1 × feature 1 + ...

[`tune.rs`](../engine/examples/tune.rs) finds the weights by solving many hands and fitting to the results.
Solving every option in every simulated game would be far slower, and the solver sees all
hands, which the bidder can't. The rule sees only the bidder's 13 cards and whether
a partner holds the called card.

There are three sets of weights, each used for 4 and 5 players, and for called and fixed partners:

- `SUIT_WEIGHTS`
- `JOKER_WEIGHTS`: no trump, when the bidder holds the joker
- `NO_JOKER_WEIGHTS`: no trump, when they don't

No trump needs two because short suits work the other way round. Running out of a suit lets you
play your joker, but without the joker you just can't stop the defenders running that suit. A partner's
joker doesn't count, as the bidder's short suits don't help them play it.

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
| 14 | Top run: how many cards in a row our side has from the ace down, up to the suit length |

9 and 10 are 0 when there is no called card or it was in the kitty. The joker in no
trump belongs to no suit, so it adds nothing; it is never buried.

## Method

1. **Deal a hand worth bidding**, call a card and add a random kitty.
   - Suit: at least five trumps, or four including the joker or a bower. Calls one of those it lacks, or a side ace.
   - No trump with the joker: calls a missing ace.
   - No trump without it: at least two aces, and calls a missing one. A quarter of the hands call the
     joker instead, and need only one ace.
2. **List the sensible discards.** Within a suit the lowest cards go first, which
   leaves at most 20.
3. **Solve each one** over the same 40 random layouts of the other hands, and average
   the tricks taken. The partner must play the called card on the first trick of its suit, the app's default.
4. **Fit** those averages to the features by least squares, with a small ridge
   penalty. Tricks and features are first centered within each hand, so the weights
   learn which discard is better, not which hand is better.
5. **Fit again** on only the best 8 discards of each hand, going by the first fit. The rest are never
   close to being picked, and there are enough of them to drown out the ones that matter.
6. **Test** weights fitted on the first half of the hands against the second half.
   The weights printed at the end are fitted on all of them.

## Results

From step 6, with 480 hands for each set:

| Mean tricks on held-out hands | Suit | No trump, joker | No trump, no joker |
|---|---|---|---|
| The rule | 8.084 | 8.387 | 7.568 |
| Best of 20 samples: solve each discard over 20 layouts, take the best | 8.070 | 8.361 | 7.562 |
| Average sensible discard | 7.333 | 7.941 | 7.173 |

Matching 20 samples doesn't make the rule perfect, as 20 is few enough for luck to matter. Simulating a
discard properly still does slightly better: see the [simulation notes](simulation-notes.md#suggesting-a-discard).

The split by joker, the top run and step 5 came later. Before them, no trump had one set of weights, fitted
only on hands that held the joker or called it. Of the 16 clearest misses in 280 hands, 13 were without the joker, and
there those weights tended to keep too many short suits and leave kings unguarded. Tricks gained a hand by the change, on hands
the weights weren't fitted on:

| | Hands | Tricks gained |
|---|---|---|
| No trump, all | 1,600 | +0.031 ± 0.008 |
| No trump, holding the joker | 835 | +0.016 ± 0.008 |
| No trump, not holding it | 765 | +0.046 ± 0.014 |
| Suit | 480 | +0.004 ± 0.005 |

Doing only some of it gained less: none for step 5 alone, and about half for splitting the weights without the top run.

## Running it

From `engine/`:

    cargo run --release --example tune -- suit 480
    cargo run --release --example tune -- joker 480
    cargo run --release --example tune -- no-joker 480

The arguments are the mode, the number of hands, and the players if not 4. These
commands produced the current weights and the first results table above. They take a few minutes each
on an 8-core Mac.

`tune` only prints the weights. To use them, paste them into `discard.rs`, then run
`cargo test` and `./build.sh`. Refit every set after changing `features()` or the
rules of the game.

## Limits

- Results assume everyone plays perfectly with all hands visible, so the weights
  favor discards that suit that kind of play.
- The weights are fitted only on 4-player hands with a called partner. The other kinds of game were only
  checked for getting worse than with the weights before, and none did by more than chance: a fixed partner
  (+0.014 ± 0.014 tricks in no trump, +0.005 ± 0.008 in a suit), 5 players (+0.05 ± 0.03, +0.00 ± 0.01), and in no
  trump, a partner free to keep the called card back (+0.030 ± 0.016) or called with the joker (+0.010 ± 0.017).
- The features overlap, so a single weight says little on its own.
