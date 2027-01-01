# Simulation notes

How the app picks a call, shares out the games and suggests a discard, with the measurements behind those choices.

## Choosing the card to call

The app tries the highest card you lack in each suit and shows the one that takes the most
tricks on average.

If any bid can call the joker and you don't hold it, it's the only call tried. On 250 random hands
without it, the joker took more tricks than the best other call by about 0.4 in a suit (0.5 with
5 players) and 1.1 in no trump, and was never behind by more than chance.

The number of games in the settings is the total for all the calls. Each call first plays 2.5%
of it (at least 20 games). After every round, calls more than 2 standard errors behind the
leader drop out and the rest double their games, until one is left or the games run out.

On 104 suit and 48 no trump hands (4 players), this picked as good a call as splitting the
games equally, and left more of them for the call on screen, so its margins are smaller.

## Calling the joker for 10 bids only

With the setting to allow joker calls on 10 trick bids if you don't hold the joker, the 10 row of the results is for calling it and the other rows are
for the best other call. The 10 bid is only recommended if it has more expected net points than
every lower bid. The chart, average tricks and cards to watch are for the recommended bid's call.

The joker plays the same rounds as the other calls but isn't compared with them, as it would
always win. Once it has had 10% of the games it stops, unless its 10 bid could still be the best
bid (not more than 2 standard errors behind any lower bid, or behind not bidding).

## Going alone

You can call a card you hold to keep a partner from scoring. The app never suggests it, but the
expandable "Going alone" section shows the results, from at least 10% of the games. They are played with
a call from your own hand. Which card makes no difference, as the simulated players see every hand.

The discard rule is tuned with a partner. An earlier version worked as well alone: on 90 suit and 90 no trump
hands, weights fitted to going alone gained nothing. The current one is as good or better: +0.016 ± 0.013 tricks a hand
in no trump and −0.006 ± 0.010 in a suit, on 240 hands each.

## Suggesting a discard

The games already played can't say much about the best discard. Each had a random kitty, and with 4 players
there are 5,456 possible ones, so about one game in 5,456 had the right one. Each was also played with only one
discard, the one the [weights](discard-tuning.md) pick.

So the app plays new games. It knows 13 cards by then, and the 8 discards the weights like most play the same
deals of the rest. That way luck mostly cancels out, and it takes fewer games to tell the discards apart. Each discard starts with 2.5% of the games (at least 20),
and they drop out like the calls do, except that the standard errors are of the differences between two discards on the
same deals.

It looks for the most net points for the bid, and suggests the weights' pick unless the leader beats that
by more than 1 standard error.

Net points gained a hand over the weights' pick (4 players, on 130 suit and 170 no trump hands worth bidding, with
a random kitty):

| | Suit | No trump |
|---|---|---|
| Suggested discard, 4,000 games | +0.5 ± 0.5 | +3.0 ± 1.6 |
| Trying every sensible discard, not just 8 | +0.5 ± 0.5 | +3.2 ± 1.6 |
| Trying only 4 | +0.5 ± 0.5 | +2.5 ± 1.2 |
| 1,500 games | +0.2 ± 0.5 | +2.7 ± 1.6 |
| 500 games | +0.1 ± 0.5 | +2.0 ± 1.6 |

The weights are nearly as good as simulating in a suit. In no trump they are now and then far off, and it gained more
than 10 points on 9% of hands.

When trying them all, the suggested discard was this far down the weights' ranking:

| Not in their top | 1 | 2 | 3 | 4 | 6 | 8 |
|---|---|---|---|---|---|---|
| Suit | 12% | 4% | 0% | 0% | 0% | 0% |
| No trump | 30% | 11% | 8% | 4% | 4% | 1% |

The biggest gain, 97 points, was for their 7th choice. Trying fewer doesn't make the suggestion any better, as poor
discards drop out early anyway, but the first results show in about half the time.

The top 8 also did as well as trying them all, to within chance, with 5 players (36 suit and 36 no trump hands) and with a
fixed partner (60 and 90), at 1,500 games a hand. The suggested discard was outside it on 3 of those 222 hands. With a
fixed partner in no trump it was outside the top 4 on 18 of 90, so 4 would be too few.

Close calls go to the weights because with few games the leader is often just lucky. On an earlier 120 suit and 84 no
trump hands with 1,500 games each, always taking the leader gained less: +0.4 rather than +0.8 in a suit, and +2.3
rather than +3.1 in no trump.
