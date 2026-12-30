// Plays a share of a round: games from, from + step, ... below to, with each of the calls.
let engine;

onmessage = async ({ data: { hand, players, trump, calls, forced, seed, from, to, step } }) => {
  try {
    if (!engine) {
      const bytes = await (await fetch('engine.wasm')).arrayBuffer();
      engine = (await WebAssembly.instantiate(bytes)).instance.exports;
    }
    new Uint8Array(engine.memory.buffer, engine.input(), 10).set(hand);
    let batch = calls.map(() => []); // results by call
    const lost = calls.map(() => Array(53).fill(0)); // by call, then card: games in which it won the defenders a trick
    let sent = performance.now();
    for (let i = from; i < to; i += step) {
      calls.forEach((called, k) => {
        const r = engine.play_game(players, trump, called, forced ? 1 : 0, seed, i);
        if (r < 0) throw new Error('The engine rejected this hand.');
        batch[k].push(r);
        for (const c of new Uint8Array(engine.memory.buffer, engine.lost(), 10 - (r & 15))) lost[k][c]++;
      });
      if (performance.now() - sent > 100) {
        postMessage({ batch });
        batch = calls.map(() => []);
        sent = performance.now();
      }
    }
    postMessage({ batch, lost, done: true });
  } catch (e) {
    postMessage({ error: e.message });
  }
};
