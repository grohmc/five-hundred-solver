// Plays a share of the games: indices from, from + step, ... below total.
let engine;

onmessage = async ({ data: { hand, players, trump, called, forced, seed, from, step, total } }) => {
  try {
    if (!engine) {
      const bytes = await (await fetch('engine.wasm')).arrayBuffer();
      engine = (await WebAssembly.instantiate(bytes)).instance.exports;
    }
    new Uint8Array(engine.memory.buffer, engine.input(), 10).set(hand);
    let batch = [];
    const lost = Array(53).fill(0); // by card: games in which it won the defenders a trick
    let sent = performance.now();
    for (let i = from; i < total; i += step) {
      const r = engine.play_game(players, trump, called, forced ? 1 : 0, seed, i);
      if (r < 0) throw new Error('The engine rejected this hand.');
      batch.push(r);
      for (const c of new Uint8Array(engine.memory.buffer, engine.lost(), 10 - (r & 15))) lost[c]++;
      if (performance.now() - sent > 100) {
        postMessage({ batch });
        batch = [];
        sent = performance.now();
      }
    }
    postMessage({ batch, lost, done: true });
  } catch (e) {
    postMessage({ error: e.message });
  }
};
