# Five Hundred Solver

Enter ten cards, trump and the card you'll call (or set a fixed partner under the cog). The app simulates random deals 
and shows how many tricks you take and the expected
points for each bid.

    ./build.sh     # first time and after changing the engine (needs Rust + wasm32-unknown-unknown)
    ./serve.sh     # then open http://localhost:8500
    cd engine && cargo test

## Rules used

- 4 players, 43 cards: red 4s and all 5s to aces, plus one joker. The kitty has 3 cards.
- 5 players (choose it under the cog), 53 cards: the 2s, 3s and black 4s come back in.
  Everyone still gets ten cards, with 3 in the kitty.
- The bidder picks up the kitty, buries three and leads the first trick.
- Whoever holds the called card is the partner. If it was in the kitty, the bidder plays alone.
- The partner must play the called card on the first trick of its suit, and can't lead that suit
  without leading the called card first. When they can't follow suit they can play anything.
  Setting the called card to Free under the cog turns this off.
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
