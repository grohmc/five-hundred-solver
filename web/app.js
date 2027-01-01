// Card ids match engine/src/cards.rs: suit * 13 + rank - 2, joker 52.
const SUITS = ['♠', '♣', '♦', '♥'];
const SUIT_NAMES = ['Spades', 'Clubs', 'Diamonds', 'Hearts', 'NT'];
const RANKS = { 11: 'J', 12: 'Q', 13: 'K', 14: 'A' };
const JOKER = 52;
const [MIN_GAMES, MAX_GAMES] = [1000, 100000]; // the slider in index.html runs over their log10, 3 to 5
const PLAYERS = [4, 5];
// When the joker can be the called card: see possibleCalls() and run(). The keys are what's saved, so they stay the same if a label changes.
const JOKER_CALLS = { never: 'Never', tens: '10 bids', allowed: 'Always' };
const THREATS = 8; // cards listed under "Cards to watch"
const DISCARDS = 5; // discards listed, the best first
const DISCARDS_TRIED = 8; // the ones the engine's weights like most: the best is hardly ever further down
// How the games are shared between the options: see playRounds().
const FIRST_ROUND = 0.025; // of all games, for each call
const FIRST_ROUND_DISCARD = 0.01; // the same for each discard, as there are more of them
const FIRST_ROUND_MIN = 20;
const CLEARLY_BEHIND = 2; // standard errors
const TOO_CLOSE = 1; // standard errors: for discards this close, the engine's weights decide
const FIRST_RESULTS = 100; // games for the leading call or discard before the results show
const REFRESH = 500; // ms between updates of the results while games are played
const EXTRA_SHARE = 0.1; // of all games, the least for each call that isn't compared: going alone, and the joker when it's only for 10 bids
const NO_ENGINE = 'Could not load the engine. Run ./build.sh, then reload.';
const FIXED_PARTNER = 255; // sent to the engine instead of a called card
const $ = (id) => document.getElementById(id);

const suitOf = (c) => Math.floor(c / 13);
const rankOf = (c) => c % 13 + 2;
const rankName = (c) => RANKS[rankOf(c)] ?? String(rankOf(c));
const cardName = (c) => (c === JOKER ? 'JK' : rankName(c) + SUITS[suitOf(c)]);
const cardFace = (c) => (c === JOKER ? 'JK' : `${rankName(c)}<small>${SUITS[suitOf(c)]}</small>`); // suit below the rank
const suitClass = (s) => (s === 2 || s === 3 ? 'red' : ''); // also for NT and the joker, which count as suit 4
// Four players leave out the 2s, 3s and black 4s.
const exists = (c, players) => c === JOKER || players === 5 || rankOf(c) >= (suitOf(c) < 2 ? 5 : 4);

const state = { players: 4, games: 10000, hand: new Set(), trump: null, fixed: false, forced: true, jokerCalls: 'tens', ...load() };
const kitty = new Set(); // not saved: it's only for the results on screen
let contract; // what the discards are for: the suggested bid and called card, and whether the bid is worth making
let workers = []; // busy with the simulation or the discards, never both
let simulating = false;
let engine;

function load() {
  try {
    const s = JSON.parse(localStorage.getItem('five-hundred'));
    if (!s) return {};
    if (!s.players) {
      // Saved before five-player support, when ids were suit * 11 + rank - 4 and the joker was 44.
      s.hand = s.hand.map((c) => (c === 44 ? JOKER : Math.floor(c / 11) * 13 + c % 11 + 2));
    }
    if (!(Number.isInteger(s.games) && s.games >= MIN_GAMES && s.games <= MAX_GAMES)) delete s.games; // use the default
    delete s.called; // saved when you picked the card to call yourself
    return { ...s, hand: new Set(s.hand) };
  } catch {
    return {};
  }
}
function save() {
  try {
    localStorage.setItem('five-hundred', JSON.stringify({ ...state, hand: [...state.hand] }));
  } catch { /* private browsing: just don't remember */ }
}

function button(html, onclick, className = '') {
  const b = document.createElement('button');
  b.innerHTML = html;
  b.className = className;
  b.onclick = onclick;
  return b;
}

// --- Inputs ---

/** Fill an element with a button for every card, a row for each suit and one for the joker. Returns the buttons by card. */
function cardGrid(id, onclick) {
  const buttons = new Map();
  for (let s = 0; s < 5; s++) {
    const row = document.createElement('div');
    row.className = 'suit';
    for (let c = s < 4 ? s * 13 + 12 : JOKER; c >= s * 13; c--) {
      const b = button(cardFace(c), () => onclick(c), suitClass(s));
      b.setAttribute('aria-label', c === JOKER ? 'Joker' : cardName(c));
      buttons.set(c, b);
      row.append(b);
    }
    $(id).append(row);
  }
  return buttons;
}

/** Show which cards of a grid are picked. Once there are `size`, or if they are `taken`, the others can't be. */
function renderGrid(id, buttons, picked, size, taken = new Set()) {
  for (const [c, b] of buttons) {
    b.setAttribute('aria-pressed', picked.has(c));
    b.disabled = taken.has(c) || (picked.size === size && !picked.has(c));
    b.hidden = !exists(c, state.players);
  }
  $(id).classList.toggle('all-ranks', state.players === 5);
}

let handButtons;
let kittyButtons;
function buildInputs() {
  handButtons = cardGrid('hand', toggle);
  kittyButtons = cardGrid('kitty', toggleKitty);
  SUIT_NAMES.forEach((name, t) => {
    const b = button(t < 4 ? SUITS[t] : 'NT', () => change({ trump: t }), suitClass(t));
    b.setAttribute('aria-label', name);
    $('trump').append(b);
  });
  for (const players of PLAYERS) {
    const b = button(players, () => setPlayers(players));
    b.dataset.players = players;
    $('players').append(b);
  }
  for (const [mode, label] of Object.entries(JOKER_CALLS)) {
    const b = button(label, () => change({ jokerCalls: mode }));
    b.dataset.mode = mode;
    $('joker-calls').append(b);
  }
  $('partner-fixed').onchange = (e) => change({ fixed: e.target.checked });
  $('call-forced').onchange = (e) => change({ forced: e.target.checked });
  $('games-slider').oninput = (e) => setGames(Number((10 ** e.target.value).toPrecision(2)));
  $('games').onchange = (e) => setGames(Number(e.target.value.replace(/\D/g, '')) || state.games);
  $('settings-toggle').onclick = () => showSettings($('settings').hidden);
  // Clicking, tapping or tabbing to anything else closes the settings, as does Escape.
  const outside = (e) => {
    if (!$('settings').contains(e.target) && !$('settings-toggle').contains(e.target)) showSettings(false);
  };
  document.addEventListener('pointerdown', outside);
  document.addEventListener('focusin', outside);
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || $('settings').hidden) return;
    $('settings-toggle').focus();
    showSettings(false);
  });
  $('clear').onclick = () => change({ hand: new Set(), trump: null });
  $('run').onclick = () => (simulating ? stopEarly() : run());
  $('kitty-clear').onclick = () => changeKitty(() => kitty.clear());
  $('discard-run').onclick = () => (workers.length ? stopDiscardEarly() : findDiscard()); // the simulation is over by now, so only discards keep them busy
}

function showSettings(open) {
  if (!open && $('settings').contains(document.activeElement)) document.activeElement.blur(); // keep a number still being typed
  $('settings').hidden = !open;
  $('settings-toggle').setAttribute('aria-expanded', open);
}

/** Change the deck, dropping any chosen cards it doesn't have. */
function setPlayers(players) {
  if (players === state.players) return;
  const hand = new Set([...state.hand].filter((c) => exists(c, players)));
  change({ players, hand });
}

function setGames(n) {
  const games = Math.min(MAX_GAMES, Math.max(MIN_GAMES, n));
  if (games === state.games) render(); // tidy up what was typed
  else change({ games });
}

function toggle(c) {
  const hand = new Set(state.hand);
  if (!hand.delete(c)) hand.add(c);
  change({ hand });
}

function change(patch) {
  Object.assign(state, patch);
  save();
  stop('');
  $('results').hidden = true;
  render();
}

/** The suit with the most trumps in hand, counting the left bower. Ties go to the higher cards, then the higher suit. Spades if there are none. */
function longestSuit() {
  const score = (t) => [...state.hand].reduce((sum, c) => {
    if (c === JOKER) return sum; // a trump in every suit
    if (rankOf(c) === 11 && suitOf(c) >> 1 === t >> 1) return sum + 1000 + (suitOf(c) === t ? 16 : 15);
    return suitOf(c) === t ? sum + 1000 + rankOf(c) : sum;
  }, 0);
  return [0, 1, 2, 3].reduce((best, t) => (score(t) && score(t) >= score(best) ? t : best));
}

/** The trump: the one picked, or the longest suit until one is. */
const currentTrump = () => state.trump ?? longestSuit();

/**
 * The calls to try. If the joker can be called for any bid and isn't in hand, it's taken to be the best call.
 * Otherwise they are the highest card missing from each suit, as a lower one is never better.
 * The engine knows that the left bower belongs to the trump suit.
 */
function possibleCalls(hand, players, trump) {
  if (jokerCalls() === 'allowed' && !hand.includes(JOKER)) return [JOKER];
  new Uint8Array(engine.memory.buffer, engine.input(), 10).set(hand);
  return [0, 1, 2, 3].map((suit) => engine.highest_missing(players, trump, suit)).filter((c) => c >= 0);
}

/** Whether the partner is the player opposite. The setting is kept, but unused, while there are five players. */
const fixedPartner = () => state.fixed && state.players === 4;

/** Whether the partner must play the called card on the first trick of its suit. The setting is kept, but unused, with a fixed partner. */
const forcedCall = () => state.forced && !fixedPartner();

/** When the joker can be the called card, as a key of JOKER_CALLS. The setting is kept, but unused, with a fixed partner. */
const jokerCalls = () => (fixedPartner() ? 'never' : state.jokerCalls);

function render() {
  const full = state.hand.size === 10;
  const trump = currentTrump();
  $('count').textContent = `${state.hand.size} of 10`;
  renderGrid('hand', handButtons, state.hand, 10);
  for (const b of $('players').children) b.setAttribute('aria-pressed', Number(b.dataset.players) === state.players);
  $('partner-fixed').checked = fixedPartner();
  $('partner-fixed').disabled = state.players !== 4;
  $('call-forced').checked = forcedCall();
  $('call-forced').disabled = fixedPartner();
  for (const b of $('joker-calls').children) {
    b.setAttribute('aria-pressed', b.dataset.mode === jokerCalls());
    b.disabled = fixedPartner();
  }
  $('games').value = state.games.toLocaleString('en-US');
  $('games-slider').value = Math.log10(state.games);
  $('games-slider').setAttribute('aria-valuetext', `${$('games').value} games`);
  [...$('trump').children].forEach((b, t) => b.setAttribute('aria-pressed', t === trump));
  $('run').disabled = !full;
  $('run').textContent = 'Simulate';
}

// --- Simulation ---

function stopWorkers() {
  workers.forEach((w) => w.terminate());
  workers = [];
}

/** Stop the simulation, and any discards being compared. */
function stop(message) {
  stopWorkers();
  simulating = false;
  $('progress').hidden = true;
  $('status').textContent = message;
  $('run').textContent = 'Simulate';
}

/** Stop the simulation, but keep the results so far if there are any. */
function stopEarly() {
  if ($('results').hidden) return stop('Stopped.');
  stop(`Stopped after ${$('progress').value.toLocaleString()} games.`);
  offerDiscard();
}

const sum = (values) => values.reduce((a, b) => a + b, 0);

/** The mean of `value` over a tally of games by tricks taken, and its standard error. */
function average(tricks, value = (t) => t) {
  const n = sum(tricks);
  const mean = sum(tricks.map((k, t) => k * value(t))) / n;
  const variance = sum(tricks.map((k, t) => k * (value(t) - mean) ** 2)) / n;
  return { mean, error: Math.sqrt(variance / n) };
}

/** The mean net points for a bid over a tally of games by tricks taken, and its standard error. */
const netPoints = (tricks, trump, bid) => average(tricks, (t) => engine.score(trump, bid, t) - engine.defender_points(t));

/** The calls that could still take the most tricks, the leader first. */
function contenders(calls) {
  const [best, ...rest] = calls.map((call) => ({ call, ...average(call.tricks) })).sort((a, b) => b.mean - a.mean);
  const close = rest.filter((c) => best.mean - c.mean <= CLEARLY_BEHIND * Math.hypot(best.error, c.error));
  return [best, ...close].map((c) => c.call);
}

/** The results of bidding 6 to 10. `callFor` gives the call whose games to use for a bid. */
function bidResults(callFor, trump) {
  return [6, 7, 8, 9, 10].map((bid) => {
    const by = callFor(bid);
    const { mean, error } = netPoints(by.tricks, trump, bid);
    const makes = sum(by.tricks.slice(bid)) / sum(by.tricks);
    return { bid, by, worth: engine.score(trump, bid, bid), makes, mean, margin: 1.96 * error };
  });
}

/** The bid with the most net points, the lowest if equal. */
const bestBid = (bids) => bids.reduce((a, b) => (b.mean > a.mean ? b : a));

/** Whether a 10 bid with its own call could still be the best bid, against the lower bids with `call` and not bidding. */
function tenInContention(ten, call, trump) {
  const { mean, error } = netPoints(ten.tricks, trump, 10);
  const others = [{ mean: 0, error: 0 }, ...[6, 7, 8, 9].map((bid) => netPoints(call.tricks, trump, bid))];
  return others.every((o) => o.mean - mean <= CLEARLY_BEHIND * Math.hypot(o.error, error));
}

/** An option to play games with, and its results: the card to call and the cards known, as in worker.js. */
const option = (called, cards) => ({
  called,
  cards,
  tricks: Array(11).fill(0), // games by tricks taken
  games: [], // tricks taken in each game. Options played side by side get the same deals in the same order.
  lost: Array(JOKER + 1).fill(0), // games in which each card won the defenders a trick
  alone: 0, // games without a partner
});

/**
 * Play `total` games, sharing them between the options. Each starts with `first` games. After every round `next`
 * takes the options that played and returns those to go on with, the best first, and they double their games.
 * Then `done` is called with the time taken. While the games are played, `refresh` gets the options still
 * playing every REFRESH ms. `id` is the progress bar's; the status is next to it.
 */
function playRounds({ options, total, first, next, refresh, done, fail, id }) {
  const { players } = state;
  const trump = currentTrump();
  const forced = forcedCall();
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  const count = Math.max(1, Math.min(8, navigator.hardwareConcurrency || 4));
  const [bar, status] = [$(id), $(id).nextElementSibling];
  let playing = options;
  let [played, each, running] = [0, 0, 0]; // games in all, games for each option still playing, busy workers
  const started = performance.now();
  let refreshed = started;
  bar.max = total;
  bar.value = 0;
  bar.hidden = false;
  status.textContent = 'Dealing…';

  const playRound = () => {
    if (total - played < playing.length) playing = playing.slice(0, 1); // too few left to go round
    const share = Math.floor((total - played) / playing.length);
    const from = each;
    each += playing.length > 1 ? Math.min(share, each || first) : share;
    running = count;
    workers.forEach((w, i) => w.postMessage({
      options: playing.map(({ called, cards }) => ({ called, cards })), players, trump, forced, seed, from: from + i, to: each, step: count,
    }));
  };
  const endRound = () => {
    playing = next(playing, each);
    if (played < total) return playRound();
    stopWorkers();
    done(`${total.toLocaleString()} games in ${((performance.now() - started) / 1000).toFixed(1)} s`);
  };
  workers = Array.from({ length: count }, () => {
    const w = new Worker('worker.js');
    w.onerror = () => fail('Something went wrong while simulating.');
    w.onmessage = ({ data }) => {
      if (data.error) return fail(data.error);
      data.batch.forEach((results, i) => {
        for (const r of results) {
          playing[i].tricks[r & 15]++;
          playing[i].games.push(r & 15);
          if (r & 16) playing[i].alone++;
        }
        played += results.length;
      });
      data.lost.forEach((cards, i) => cards.forEach((n, c) => { playing[i].lost[c] += n; }));
      bar.value = played;
      status.textContent = `${played.toLocaleString()} of ${total.toLocaleString()} games`;
      if (data.done && --running === 0) return endRound();
      if (performance.now() - refreshed < REFRESH) return;
      refresh(playing);
      refreshed = performance.now();
    };
    return w;
  });
  playRound();
}

/** How many games each option starts with, for a share of all the games. */
const firstRound = (total, share) => Math.max(FIRST_ROUND_MIN, Math.ceil(total * share));

/**
 * Simulate the calls. After every round the ones clearly behind drop out, so most games go to the call that
 * ends up on screen. The results show early on and are updated as the games come in.
 *
 * Two calls play alongside without being compared with the others, until they have EXTRA_SHARE of the games:
 * - Going alone, which is calling a card you hold. It's never suggested, only shown under "Going alone".
 * - The joker, if it can only be called for 10 bids, as it would always win. It goes on for longer if its
 *   10 bid could be the best bid.
 */
function run() {
  if (!engine) return stop(NO_ENGINE);
  stop('');
  const { players, games: total } = state;
  const trump = currentTrump();
  const hand = [...state.hand];
  let calls = (fixedPartner() ? [FIXED_PARTNER] : possibleCalls(hand, players, trump)).map((c) => option(c, hand));
  const ten = jokerCalls() === 'tens' && !state.hand.has(JOKER) ? option(JOKER, hand) : null; // the call for 10 bids, if it has its own
  const alone = fixedPartner() ? null : option(hand[0], hand); // any card will do, as the simulation shows everyone your hand
  const results = (call) => ({ call, ten: ten ?? call, alone, players, trump });
  simulating = true;
  $('results').hidden = true;
  $('discard').hidden = true; // until the bid is settled, and the workers are free
  $('run').textContent = 'Stop';
  playRounds({
    options: [...calls, ten, alone].filter(Boolean),
    total,
    first: firstRound(total, FIRST_ROUND),
    id: 'progress',
    next: (playing, each) => {
      calls = contenders(calls.filter((c) => playing.includes(c)));
      const extras = playing.filter((c) => (c === ten || c === alone)
        && (each < total * EXTRA_SHARE || (c === ten && tenInContention(ten, calls[0], trump))));
      return [...calls, ...extras];
    },
    refresh: () => {
      const [leader] = contenders(calls);
      if (leader.games.length >= FIRST_RESULTS) show(results(leader));
    },
    done: (time) => {
      stop(time);
      $('progress').hidden = false; // leave the full bar up until something changes
      show(results(calls[0]));
      offerDiscard();
    },
    fail: (message) => {
      stop(message);
      $('results').hidden = true;
    },
  });
}

// --- Discards ---

/** Show "What to discard", with an empty kitty, for the bid the simulation ended up suggesting. */
function offerDiscard() {
  kitty.clear();
  renderDiscard();
  $('discard').hidden = false;
}

function toggleKitty(c) {
  changeKitty(() => { if (!kitty.delete(c)) kitty.add(c); });
}

/** Change the kitty, dropping the results for the old one. */
function changeKitty(update) {
  update();
  renderDiscard();
}

function renderDiscard() {
  const { bid, called, worthwhile } = contract;
  const trump = currentTrump();
  $('discard-contract').replaceChildren(
    worthwhile ? 'Assumes you bid ' : 'Every bid has a net loss on average, so this assumes the one that loses least: ',
    ...bidAndCall(bid, trump, called), '.',
  );
  $('discard-makes').replaceChildren('Makes ', bidText(bid, trump));
  $('kitty-count').textContent = `${kitty.size} of 3`;
  renderGrid('kitty', kittyButtons, kitty, 3, state.hand);
  $('discard-run').disabled = kitty.size !== 3;
  stopDiscard('');
  $('discard-results').hidden = true;
}

/** Stop comparing discards. */
function stopDiscard(message) {
  stopWorkers();
  $('discard-progress').hidden = true;
  $('discard-status').textContent = message;
  $('discard-run').textContent = 'Simulate';
}

/** Stop comparing discards, but keep the results so far if there are any. */
function stopDiscardEarly() {
  stopDiscard($('discard-results').hidden ? 'Stopped.' : `Stopped after ${$('discard-progress').value.toLocaleString()} games.`);
}

/** How far option `a` is ahead of `b` on average, and the standard error, over the games both played. They are the same deals, so luck mostly cancels out. */
function lead(a, b, value) {
  const n = Math.min(a.games.length, b.games.length);
  const gaps = Array.from({ length: n }, (_, i) => value(a.games[i]) - value(b.games[i]));
  const mean = sum(gaps) / n;
  return { mean, error: Math.sqrt(sum(gaps.map((g) => (g - mean) ** 2))) / n };
}

/**
 * Play the most promising discards on the same deals and show the ones with the most net points for the bid.
 * The results show early on and are updated as the games come in, as five players can take a while.
 */
function findDiscard() {
  renderDiscard(); // clears the results of an earlier run
  $('discard-run').textContent = 'Stop';
  const { bid, called } = contract;
  const trump = currentTrump();
  const value = (t) => engine.score(trump, bid, t) - engine.defender_points(t);
  new Uint8Array(engine.memory.buffer, engine.input(), 13).set([...state.hand, ...kitty]);
  const count = Math.min(DISCARDS_TRIED, engine.discards(state.players, trump, called));
  const total = state.games;
  const options = Array.from({ length: count }, (_, i) => (
    option(called, [...new Uint8Array(engine.memory.buffer, engine.discard_list() + i * 13, 13)])));
  const favorite = options[0]; // the engine lists the one its weights like most first
  let trusted = true; // until a round ends with the favorite clearly behind
  const leading = (playing) => playing.reduce((a, b) => (lead(b, a, value).mean > 0 ? b : a));
  const within = (errors, leader, o) => {
    const { mean, error } = lead(leader, o, value);
    return mean <= errors * error;
  };
  // The weights are a good guide, so with few games it takes more than a narrow lead to overrule them.
  const update = (leader) => showDiscards(options, trusted && within(TOO_CLOSE, leader, favorite) ? favorite : leader, value);
  playRounds({
    options,
    total,
    first: firstRound(total, FIRST_ROUND_DISCARD),
    id: 'discard-progress',
    next: (playing) => {
      const leader = leading(playing);
      trusted &&= within(CLEARLY_BEHIND, leader, favorite);
      update(leader);
      return [leader, ...playing.filter((o) => o !== leader && within(CLEARLY_BEHIND, leader, o))];
    },
    refresh: (playing) => {
      const leader = leading(playing);
      if (!$('discard-results').hidden || leader.games.length >= FIRST_RESULTS) update(leader);
    },
    done: (time) => {
      stopDiscard(time);
      $('discard-progress').hidden = false; // leave the full bar up until something changes
    },
    fail: stopDiscard,
  });
}

/** List the discards by `value`, the suggested one first. */
function showDiscards(options, best, value) {
  const { bid, called } = contract;
  // The others may have stopped early, so they are measured against the best one's results on the same games.
  const mean = (o, v) => average(best.tricks, v).mean - lead(best, o, v).mean;
  const rows = options.map((o) => ({
    o,
    value: mean(o, value),
    tricks: mean(o, (t) => t),
    makes: Math.min(1, Math.max(0, mean(o, (t) => (t >= bid ? 1 : 0)))),
  })).sort((a, b) => (b.o === best) - (a.o === best) || b.value - a.value).slice(0, DISCARDS);
  const buried = (o) => o.cards.slice(10).sort((a, b) => (a === JOKER) - (b === JOKER) || suitOf(a) - suitOf(b) || b - a);

  $('discard-best').replaceChildren(...buried(best).map((c) => {
    const li = document.createElement('li');
    li.innerHTML = cardTile(c);
    return li;
  }));
  $('discard-alone').hidden = !kitty.has(called);
  $('discard-alone').replaceChildren(cardText(called), ' is in the kitty, so you’re playing alone.');
  $('discards').replaceChildren(...rows.map(({ o, value, tricks, makes }) => {
    const tr = document.createElement('tr');
    if (o === best) tr.className = 'best';
    tr.insertCell().append(...buried(o).flatMap((c) => [cardText(c), ' ']));
    for (const text of [tricks.toFixed(2), pct(makes), signed(value, 1)]) tr.insertCell().textContent = text; // a decimal, as they can be close
    return tr;
  }));
  showThreats('discard-threats', best.lost, sum(best.tricks));
  if (!$('discard-results').hidden) return; // already on screen, from an earlier round
  $('discard-results').hidden = false;
  $('discard-results').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

// --- Results ---

const trumpSymbol = (trump) => (trump < 4 ? SUITS[trump] : 'NT');
const cardTile = (c) => `<span class="card ${suitClass(suitOf(c))}">${cardFace(c)}</span>`;
/** Text in the color of a suit. */
function suited(text, suit) {
  const span = document.createElement('span');
  span.className = suitClass(suit);
  span.textContent = text;
  return span;
}
const cardText = (c) => suited(cardName(c), suitOf(c));
const bidText = (bid, trump) => suited(bid + trumpSymbol(trump), trump);
/** The parts of "8♥ calling J♦", or only the bid with a fixed partner. */
const bidAndCall = (bid, trump, called) => [bidText(bid, trump), ...(called === FIXED_PARTNER ? [] : [' calling ', cardText(called)])];
const pct = (x) => (x > 0 && x < 0.01 ? '<1%' : x < 1 && x > 0.99 ? '>99%' : `${Math.round(x * 100)}%`);
function signed(x, decimals = 0) {
  const size = Math.abs(x).toFixed(decimals);
  return (Number(size) === 0 ? '' : x > 0 ? '+' : '−') + size;
}

/** Fill a table with the results of each bid, `best` in bold. `calls` adds the called cards. */
function fillTable(id, bids, best, trump, calls) {
  $(id).replaceChildren(...bids.map((b) => {
    const tr = document.createElement('tr');
    if (b === best) tr.className = 'best';
    for (const content of [bidText(b.bid, trump), ...(calls ? [cardText(b.by.called)] : []), b.worth, pct(b.makes), `${signed(b.mean)} ± ${Math.round(b.margin)}`]) {
      tr.insertCell().append(content);
    }
    return tr;
  }));
}

/** Fill in "Cards to watch": the ones that most often won the defenders a trick, in `total` games. */
function showThreats(id, lost, total) {
  const threats = lost.map((n, c) => ({ n, c })).filter(({ n }) => n).sort((a, b) => b.n - a.n).slice(0, THREATS);
  $(`${id}-section`).hidden = !threats.length;
  $(id).replaceChildren(...threats.map(({ n, c }) => {
    const li = document.createElement('li');
    li.innerHTML = cardTile(c);
    li.append(pct(n / total));
    return li;
  }));
}

/** Fill in "Going alone". The best bid is named even at a loss, as that can be worth it to deny someone else the points. */
function showAlone(tricks, players, trump) {
  const bids = bidResults(() => ({ tricks }), trump);
  const best = bestBid(bids);
  $('alone-summary').replaceChildren('Best bid alone: ', bidText(best.bid, trump), `, worth ${signed(best.mean)} net points on average. `
    + `You take ${average(tricks).mean.toFixed(1)} tricks on average.`);
  $('alone-note').textContent = `If you call a card you hold, you have no partner and the other ${players - 1} players defend together. `
    + `These results are from ${sum(tricks).toLocaleString()} games of their own. It doesn’t matter which of your cards you call, `
    + 'as everyone in the simulation sees every hand. At the table the defenders may not know that you’re alone, which can help you.';
  fillTable('alone-bids', bids, best, trump, false);
}

/**
 * Show the games of `call`, and those of `ten` for a 10 bid. They are the same unless 10 bids have their own call.
 * The games of `alone`, if any, have a table of their own.
 */
function show({ call, ten, alone, players, trump }) {
  const bids = bidResults((bid) => (bid === 10 ? ten : call), trump);
  const top = bestBid(bids);
  const best = top.mean > 0 ? top : null; // better not to bid
  // Everything else but "Going alone" is about the call for the best bid.
  const { called, tricks, lost, alone: inKitty } = best ? best.by : call;
  const total = sum(tricks); // fewer than were played if several calls were tried
  const taken = average(tricks).mean.toFixed(1);
  const defenders = average(tricks, engine.defender_points).mean.toFixed(1);
  const fixed = called === FIXED_PARTNER;

  $('summary').replaceChildren(
    ...(best ? ['Best bid: ', ...bidAndCall(best.bid, trump, called), `, worth ${signed(best.mean)} net points on average. You take `]
      : ['Every bid has a net loss on average. ', ...(fixed ? ['You take '] : ['Calling ', cardText(called), ', you take '])]),
    `${taken} tricks on average.`,
  );
  $('call-heading').hidden = fixed;
  fillTable('bids', bids, best, trump, !fixed);
  const ownTen = ten !== call;
  $('note').textContent = `Net points are yours minus the defenders’, who get 10 per trick (${defenders} on average here). `
    + (fixed ? '' : (call.called === JOKER ? 'JK was the only call tried, as it’s the strongest card you lack. '
      : `Of the calls tried${ownTen ? ' for bids up to 9' : ''}, the highest card you lack in each suit, ${cardName(call.called)} took the most tricks. `)
      + `These results are from its ${sum(call.tricks).toLocaleString()} games. `
      + (ownTen ? `A 10 bid calls JK, the strongest card you lack, and has ${sum(ten.tricks).toLocaleString()} games of its own. ` : '')
      + `${cardName(called)} was in the kitty in ${pct(inKitty / total)} of its games, and you played those alone. `)
    + `The ± is the 95% margin from the number of games. All ${players} players play perfectly with every hand visible, so real games will vary.`;
  chart(tricks, total);
  showThreats('threats', lost, total);
  $('alone').hidden = !alone;
  if (alone) showAlone(alone.tricks, players, trump);
  contract = { bid: top.bid, called: top.by.called, worthwhile: Boolean(best) };
  if (tipped) showTip(tipped); // its text may have changed
  if (!$('results').hidden) return; // already on screen, from fewer games
  $('results').hidden = false;
  $('results').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

/** Draw the bars. They are made once and then updated, so one keeps its focus and tooltip while the results change. */
function chart(tricks, total) {
  const [W, H, base, slot] = [600, 210, 180, 600 / 11];
  const width = slot - 2; // a sliver of space between bars
  if (!$('chart').firstChild) {
    const bars = tricks.map((_, t) => `<g tabindex="0" role="img">
      <rect x="${slot * t}" y="0" width="${slot}" height="${H}" fill="transparent"/>
      <path class="bar"/><text x="${slot * (t + 0.5)}"></text>
      <text class="tick" x="${slot * (t + 0.5)}" y="${base + 20}">${t}</text></g>`).join('');
    $('chart').innerHTML = `<svg viewBox="0 0 ${W} ${H}">${bars}<line class="axis" x1="0" x2="${W}" y1="${base}" y2="${base}"/></svg>`;
    for (const g of $('chart').querySelectorAll('g')) {
      g.onpointerenter = g.onfocus = () => showTip(g);
      g.onpointerleave = g.onblur = hideTip;
    }
  }
  const peak = Math.max(...tricks);
  $('chart').querySelectorAll('g').forEach((g, t) => {
    const n = tricks[t];
    const h = n ? Math.max(2, (n / peak) * 145) : 0;
    const r = Math.min(4, h);
    g.dataset.tip = `${t} tricks: ${n} of ${total} games (${(n / total * 100).toFixed(1)}%)`;
    g.setAttribute('aria-label', g.dataset.tip);
    g.querySelector('.bar').setAttribute('d', n ? `M${slot * t + 1} ${base}v${r - h}q0 ${-r} ${r} ${-r}h${width - 2 * r}q${r} 0 ${r} ${r}v${h - r}z` : '');
    g.querySelector('text').setAttribute('y', base - h - 7);
    g.querySelector('text').textContent = n ? pct(n / total) : '';
  });
}

// --- Tooltips ---

let tipped; // the element whose tooltip is showing

/** Show an element's tooltip above it, or below it if there is no room. The text is its own, or that of the element describing it. */
function showTip(el) {
  tipped = el;
  const box = el.getBoundingClientRect();
  const tip = $('tip');
  tip.textContent = el.dataset.tip ?? $(el.getAttribute('aria-describedby')).textContent;
  tip.hidden = false;
  const half = tip.offsetWidth / 2 + 8;
  const above = box.y - 4 - tip.offsetHeight;
  tip.style.left = `${Math.min(innerWidth - half, Math.max(half, box.x + box.width / 2))}px`;
  tip.style.top = `${above >= 8 ? above : box.bottom + 4}px`;
}
function hideTip() {
  tipped = null;
  $('tip').hidden = true;
}

// Info buttons open on hover, focus or tap. A tap has no "leave", so tapping elsewhere closes them.
for (const b of document.querySelectorAll('.info')) {
  const open = () => showTip(b);
  b.onclick = b.onfocus = open;
  b.onpointerenter = (e) => { if (e.pointerType === 'mouse') open(); };
  b.onpointerleave = (e) => { if (e.pointerType === 'mouse') hideTip(); };
  b.onblur = hideTip;
}
addEventListener('pointerdown', (e) => { if (!e.target.closest('.info')) hideTip(); });
addEventListener('keydown', (e) => { if (e.key === 'Escape') hideTip(); });
addEventListener('scroll', hideTip, { passive: true });

buildInputs();
render();
fetch('engine.wasm')
  .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject()))
  .then((bytes) => WebAssembly.instantiate(bytes))
  .then((m) => { engine = m.instance.exports; })
  .catch(() => { $('status').textContent = NO_ENGINE; });
if ('serviceWorker' in navigator) navigator.serviceWorker.register('sw.js').catch(() => {});
