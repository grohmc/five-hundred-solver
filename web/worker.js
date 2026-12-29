// Plays a share of the games: indices from, from + step, ... below total.
let engine;

onmessage = async ({ data: { hand, players, trump, called, seed, from, step, total } }) => {
  try {
    if (!engine) {
      const bytes = await (await fetch('engine.wasm')).arrayBuffer();
      engine = (await WebAssembly.instantiate(bytes)).instance.exports;
    }
    new Uint8Array(engine.memory.buffer, engine.input(), 10).set(hand);
    let batch = [];
    let sent = performance.now();
    for (let i = from; i < total; i += step) {
      const r = engine.play_game(players, trump, called, seed, i);
      if (r < 0) throw new Error('The engine rejected this hand.');
      batch.push(r);
      if (performance.now() - sent > 100) {
        postMessage({ batch });
        batch = [];
        sent = performance.now();
      }
    }
    postMessage({ batch, done: true });
  } catch (e) {
    postMessage({ error: e.message });
  }
};
