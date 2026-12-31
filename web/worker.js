// Plays a share of a round: games from, from + step, ... below to, with each of the options.
// An option is the card to call and the cards the bidder knows: ten in hand, or 13 with the kitty, the three to bury last.
let engine;

onmessage = async ({ data: { options, players, trump, forced, seed, from, to, step } }) => {
  try {
    if (!engine) {
      const bytes = await (await fetch('engine.wasm')).arrayBuffer();
      engine = (await WebAssembly.instantiate(bytes)).instance.exports;
    }
    let batch = options.map(() => []); // results by option
    const none = () => options.map(() => Array(53).fill(0));
    let lost = none(); // by option, then card: games in which it won the defenders a trick
    let sent = performance.now();
    for (let i = from; i < to; i += step) {
      options.forEach(({ cards, called }, k) => {
        new Uint8Array(engine.memory.buffer, engine.input(), cards.length).set(cards);
        const play = cards.length > 10 ? engine.play_discard : engine.play_game;
        const r = play(players, trump, called, forced ? 1 : 0, seed, i);
        if (r < 0) throw new Error('The engine rejected this hand.');
        batch[k].push(r);
        for (const c of new Uint8Array(engine.memory.buffer, engine.lost(), 10 - (r & 15))) lost[k][c]++;
      });
      if (performance.now() - sent > 100) {
        postMessage({ batch, lost });
        batch = options.map(() => []);
        lost = none();
        sent = performance.now();
      }
    }
    postMessage({ batch, lost, done: true });
  } catch (e) {
    postMessage({ error: e.message });
  }
};
