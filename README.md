# Five Hundred Solver

Works out what to bid in the card game 500. Enter your ten cards, and it plays thousands of
random deals to find your best bid and which card to call for a partner.

**[Open the app](https://grohmc.github.io/five-hundred-solver/)**. It works on phones too, and
offline after your first visit.

## How to use it

1. Tap your ten cards.
2. Pick a trump suit, or NT for no trump. If you don't pick, it uses your longest suit.
3. Press **Simulate**. The results show early on and get more precise as more games are played. Press
   **Stop** if you've seen enough, and the results so far stay.

It only tries one trump at a time, so run it again to compare suits.

If you win the bid, go to **What to discard** under the results and tap the three cards in the kitty. It
plays the most promising discards on new deals and suggests the best one.

The results show:

- **Best bid**, and the card to call for it. If every bid loses points on average, it says so.
- **Tricks taken**: how often you take each number of tricks.
- **Points by bid**: how often you'd make each bid from 6 to 10, and the points you'd average.
  These are net points: yours minus the defenders'.
- **Cards to watch**: the cards that most often win tricks for the defenders.
- **Going alone**: how you'd do without a partner.
- **What to discard**: which three cards to bury once you've seen the kitty, with the tricks you'd average, how
  often you'd make the bid and the net points for each of the best choices. It has its own cards to watch, which
  leave out the ones you picked up. It assumes you made the suggested bid and call.

The simulated players see everyone's cards and never make a mistake. Real games are messier, so
use the numbers as a guide.

## Settings

Click the cog to match your house rules.

| Setting | Default | What it does |
|---|---|---|
| Players | 4 | 4 or 5. |
| Partner | Call | **Call**: whoever holds the card you call is your partner. **Fixed**: your partner sits opposite you (4 players only). |
| Called card | Forced | **Forced**: your partner must play the called card the first time its suit is led, and can't lead that suit with any other card first. **Free**: it plays like any other card. |
| Joker calls | 10 bids | Whether you can call the joker: never, only on a 10 bid, or always. It counts as a trump, and in no trump your partner is never forced to play it. |
| Games to simulate | 10,000 | 1,000 to 100,000. More games take longer but give more precise results. |

## Rules it plays by

- **Deck**: 4 players use 43 cards: the joker, 5s to aces, and the red 4s. 5 players use all 52 cards
  plus the joker. Everyone gets ten cards, and three go in the kitty.
- **Kitty**: the bidder picks it up, buries three cards and leads the first trick. If the called card
  was in the kitty, the bidder plays alone.
- **Joker in no trump**: it beats everything, but you can only play it when you're out of the suit led.
  If you lead it, you name the suit to follow.
- **Scoring**: Avondale, from 40 for 6 spades to 520 for 10 no trump. If you miss your bid, you lose
  its value. Taking all ten tricks scores at least 250. The defenders get 10 points for each trick
  they take.

## Running it yourself

You'll need Rust (with rustup) for the game engine, and Python 3 for the local web server.

```sh
rustup target add wasm32-unknown-unknown
./build.sh    # first time, and after changing the engine
./serve.sh    # then open http://localhost:8500
```

The solver is in `engine/` (Rust) and the web app is in `web/` (plain JavaScript). To run the tests,
use `cargo test` in `engine/`. Pushing to `main` updates the live app.

For the details, see how it [chooses the card to call and suggests a discard](docs/simulation-notes.md), and
[which cards the simulated bidder buries](docs/discard-tuning.md).
