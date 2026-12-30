# Five Hundred Solver

Enter ten cards and trump. The app simulates random deals, finds the best card to call
(or set a fixed partner under the cog) and shows how many tricks you take and the
expected points for each bid.

    ./build.sh     # first time and after changing the engine (needs Rust + wasm32-unknown-unknown)
    ./serve.sh     # then open http://localhost:8500
    cd engine && cargo test

## Rules used

- 4 players, 43 cards: red 4s and all 5s to aces, plus one joker. The kitty has 3 cards.
- 5 players (choose it under the cog), 53 cards: the 2s, 3s and black 4s come back in.
  Everyone still gets ten cards, with 3 in the kitty.
- The bidder picks up the kitty, buries three and leads the first trick.
- Whoever holds the called card is the partner. If it was in the kitty, the bidder plays alone.
  The bidder can also choose to go alone, by calling a card they hold.
- The partner must play the called card on the first trick of its suit, and can't lead that suit
  without leading the called card first. When they can't follow suit they can play anything.
  Setting the called card to Free under the cog turns this off.
- The joker can't be called unless Joker calls under the cog is set to 10 bids (only a 10 bid
  can call it) or Always (any bid can). A called joker counts as a trump, so when forced it
  falls the first time trumps are led. In no trump it has no suit, so it's never forced.
- With a fixed partner (4 players only, chosen under the cog), it's the player opposite instead
  and no card is called.
- No trump: the joker beats everything, can only be played when out of the suit led,
  and names the suit to follow when it is led.
- Avondale scoring (6 spades = 40 to 10 no trump = 520). Failing loses the bid's value;
  taking all ten tricks scores at least 250.
- Defenders score 10 per trick, counted once as a team. Expected points are net:
  the bidding side's points minus the defenders'.

## How it works

- `engine/` (Rust, no dependencies): `cards.rs` rules and scoring, `solver.rs` exact
  play with all hands visible, `discard.rs` what to bury, `sim.rs` random deals,
  `wasm.rs` browser interface.
- The discard wight tuning is done by `engine/examples/tune.rs`.
- `web/`: static app. Web Workers share the games out between CPU cores.

### Choosing the card to call

The app tries the highest card you lack in each suit and shows the one that takes the most
tricks on average. Bowers count as trumps: with spades as trump and the jack of spades in
hand, the highest spade is the jack of clubs.

If any bid can call the joker and you don't hold it, it's the only call tried. On 250 random hands
without it, the joker took more tricks than the best other call by about 0.4 in a suit (0.5 with
5 players) and 1.1 in no trump, and was never behind by more than chance.

The number of games in the settings is the total for all the calls. Each call first plays 2.5%
of it (at least 20 games). After every round, calls more than 2 standard errors behind the
leader drop out and the rest double their games, until one is left or the games run out.

On 104 suit and 48 no trump hands (4 players), this picked as good a call as splitting the
games equally, and left more of them for the call on screen, so its margins are smaller:

| Games | Tricks lost by not finding the best call | Share of games for the call shown |
|---|---|---|
| 1,000 | 0.01 suit, 0.02 no trump (equal split: 0.01, 0.03) | 55% suit, 45% no trump (equal split: 25%) |
| 10,000 | under 0.005 (equal split: the same) | 77% suit, 67% no trump (equal split: 25%) |

Trying each call on 5% of the games and then playing only the leader lost 3 to 6 times as many tricks.

### Calling the joker for 10 bids only

If you don't hold the joker, the 10 row of the results is for calling it and the other rows are
for the best other call. The 10 bid is only recommended if it has more expected net points than
every lower bid. The chart, average tricks and cards to watch are for the recommended bid's call.

The joker plays the same rounds as the other calls but isn't compared with them, as it would
always win. Once it has had 10% of the games it stops, unless its 10 bid could still be the best
bid (not more than 2 standard errors behind any lower bid, or behind not bidding).

The 10% is a compromise. Average margins (±) with 10,000 games, on 48 suit hands (4 players):

| Joker's share | Best bid up to 9 | 10 bid |
|---|---|---|
| No minimum (3% on average) | 3.7 | 46 |
| At least 10% | 3.9 | 23 |
| At least 20% | 4.2 | 16 |
| Equal split between all five calls | 6.8 | 16 |

On 192 hands without the joker, no other call took all ten tricks more often than the joker by
more than chance.

### Going alone

You can call a card you hold to keep a partner from scoring. The app never suggests it, but the
expandable "Going alone" section shows the results, from at least 10% of the games. They are played with
a call from your own hand. Which card makes no difference, as the simulated players see every hand.

The games in which the called card turned up in the kitty are no substitute. Their kitty always
holds the best card you lack, and a kitty picked up when going alone holds it only one time in eleven
(one in 14 with 5 players). On 28 hands of each kind (18 with 5 players) those games took too many tricks:

| Hands | Going alone | Called card in the kitty |
|---|---|---|
| Suit | 4.7 | 6.3 |
| Suit, calling the joker | 4.2 | 6.4 |
| No trump | 4.5 | 6.0 |
| Suit, 5 players | 3.6 | 5.4 |

The discard rule is tuned with a partner, but works as well alone: on 90 suit and 90 no trump hands,
weights fitted to going alone gained nothing.
