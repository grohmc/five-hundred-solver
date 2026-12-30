// Card ids match engine/src/cards.rs: suit * 13 + rank - 2, joker 52.
const SUITS = ['♠', '♣', '♦', '♥'];
const SUIT_NAMES = ['Spades', 'Clubs', 'Diamonds', 'Hearts', 'NT'];
const RANKS = { 11: 'J', 12: 'Q', 13: 'K', 14: 'A' };
const JOKER = 52;
const NO_TRUMP = 4;
const [MIN_GAMES, MAX_GAMES] = [100, 100000]; // the slider in index.html runs over their log10, 2 to 5
const PLAYERS = [4, 5];
const THREATS = 8; // cards listed under "Cards to watch"
const FIXED_PARTNER = 255; // sent to the engine instead of a called card
const $ = (id) => document.getElementById(id);

const suitOf = (c) => Math.floor(c / 13);
const rankOf = (c) => c % 13 + 2;
const rankName = (c) => RANKS[rankOf(c)] ?? String(rankOf(c));
const cardName = (c) => (c === JOKER ? 'JK' : rankName(c) + SUITS[suitOf(c)]);
const cardFace = (c) => (c === JOKER ? 'JK' : `${rankName(c)}<small>${SUITS[suitOf(c)]}</small>`); // suit below the rank
// Four players leave out the 2s, 3s and black 4s.
const exists = (c, players) => c === JOKER || players === 5 || rankOf(c) >= (suitOf(c) < 2 ? 5 : 4);

const state = { players: 4, games: 10000, hand: new Set(), trump: null, called: null, fixed: false, forced: true, ...load() };
let workers = [];
let engine;

function load() {
  try {
    const s = JSON.parse(localStorage.getItem('five-hundred'));
    if (!s) return {};
    if (!s.players) {
      // Saved before five-player support, when ids were suit * 11 + rank - 4 and the joker was 44.
      const convert = (c) => (c === 44 ? JOKER : Math.floor(c / 11) * 13 + c % 11 + 2);
      s.hand = s.hand.map(convert);
      if (s.called !== null) s.called = convert(s.called);
    }
    if (!(Number.isInteger(s.games) && s.games >= MIN_GAMES && s.games <= MAX_GAMES)) delete s.games; // use the default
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

const cardButtons = new Map();
const LIKELY_CALLS = 4; // calls with their own button, one per suit; the rest are in the dropdown
const callButtons = [];
function buildInputs() {
  for (let s = 0; s < 4; s++) {
    const row = document.createElement('div');
    row.className = 'suit';
    for (let c = s * 13 + 12; c >= s * 13; c--) {
      const b = button(cardFace(c), () => toggle(c), s > 1 ? 'red' : '');
      b.setAttribute('aria-label', cardName(c));
      cardButtons.set(c, b);
      row.append(b);
    }
    $('hand').append(row);
  }
  const joker = button(cardFace(JOKER), () => toggle(JOKER));
  joker.setAttribute('aria-label', 'Joker');
  cardButtons.set(JOKER, joker);
  const jokerRow = document.createElement('div');
  jokerRow.className = 'suit'; // so it's the size of the other cards
  jokerRow.append(joker);
  $('hand').append(jokerRow);

  SUIT_NAMES.forEach((name, t) => {
    const b = button(t < 4 ? SUITS[t] : 'NT', () => change({ trump: t }), t === 2 || t === 3 ? 'red' : '');
    b.setAttribute('aria-label', name);
    $('trump').append(b);
  });
  for (const players of PLAYERS) {
    const b = button(players, () => setPlayers(players));
    b.dataset.players = players;
    $('players').append(b);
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
  for (let i = 0; i < LIKELY_CALLS; i++) {
    const b = button('', () => change({ called: Number(b.dataset.card) })); // render() puts a card on it
    callButtons.push(b);
    $('other-call').before(b);
  }
  $('other-call').onchange = (e) => change({ called: e.target.value === '' ? null : Number(e.target.value) });
  $('clear').onclick = () => change({ hand: new Set(), trump: null, called: null });
  $('run').onclick = () => (workers.length ? stop('Stopped.') : run());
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
  const called = state.called !== null && exists(state.called, players) ? state.called : null;
  change({ players, hand, called });
}

function setGames(n) {
  const games = Math.min(MAX_GAMES, Math.max(MIN_GAMES, n));
  if (games === state.games) render(); // tidy up what was typed
  else change({ games });
}

function toggle(c) {
  const hand = new Set(state.hand);
  if (!hand.delete(c)) hand.add(c);
  change({ hand, called: state.called === c ? null : state.called });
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
 * How promising a call looks for the current hand: rules of thumb, not simulated.
 * Only the order of the scores matters.
 */
function callScore(c) {
  const t = currentTrump();
  if (c === JOKER) return 2000;
  const isLeft = (x) => t < NO_TRUMP && x !== JOKER && rankOf(x) === 11 && suitOf(x) === (t ^ 1);
  const isTrump = (x) => t < NO_TRUMP && (x === JOKER || suitOf(x) === t || isLeft(x));
  const [s, r] = [suitOf(c), rankOf(c)];
  const hand = [...state.hand];

  if (isTrump(c)) {
    if (r === 11) return isLeft(c) ? 950 : 1000;
    // With long trumps the defenders have few left, so side cards matter more.
    const long = hand.filter(isTrump).length >= 7;
    if (r === 14) return long ? 780 : 900;
    return r * 50 - (long ? 100 : 0);
  }

  // The cards held in this suit; the left bower isn't one of them.
  const held = hand.filter((x) => x !== JOKER && suitOf(x) === s && !isLeft(x)).map(rankOf);
  const n = held.length;
  const below = held.filter((x) => x < r).length;
  // Whether every higher card in the suit is held, so the call can't be beaten in its suit.
  let top = true;
  for (let x = r + 1; x <= 14; x++) if (!held.includes(x) && !isLeft(s * 13 + x - 2)) top = false;

  if (t === NO_TRUMP) {
    if (!top) return r * 8 + below * 10;
    if (!below) return r === 14 ? 500 : 300; // nothing in hand for it to help
    let run = 0; // cards directly under the call, which it turns into winners
    while (held.includes(r - 1 - run)) run++;
    return 600 + 40 * (below + run) - 15 * (14 - r);
  }

  // Ties go to the suit with more cards.
  if (r === 14) {
    if (!n && hand.length === 10) return 500; // void, so it could be trumped anyway
    if (held.includes(13)) return 850 + n;
    return (held.includes(12) && n > 1 ? 800 : 700) + n;
  }
  if (top && below) return ({ 13: 750, 12: 660 }[r] ?? 420) + n;
  // Kings and queens that pair up, or a king over low cards, still beat the lowest trumps.
  if (r === 13 && n) return (held.includes(12) && n > 1 ? 470 : 360) + n;
  if (r === 12 && held.includes(13) && n > 1) return 440 + n;
  return r * 8 + n;
}

/** Cards not in hand, most likely calls first. */
function callOptions() {
  return [...cardButtons.keys()]
    .filter((c) => exists(c, state.players) && !state.hand.has(c))
    .map((c) => [callScore(c), c])
    .sort(([a, c], [b, d]) => b - a || rankOf(d) - rankOf(c) || d - c)
    .map(([, c]) => c);
}

/**
 * The calls that get buttons: the highest card missing from each suit, likeliest first. A lower one is never a better call.
 * Only some house rules allow the joker, so it's left to the dropdown.
 */
function likelyCalls() {
  const t = currentTrump();
  // The left bower belongs to the trump suit.
  const suit = (c) => (t < NO_TRUMP && c === (t ^ 1) * 13 + 9 ? t : suitOf(c));
  const suits = new Set();
  // callScore() ranks the highest missing card first within each suit.
  return callOptions().filter((c) => c !== JOKER && !suits.has(suit(c)) && suits.add(suit(c)));
}

/** The card to call: the one picked, or the likeliest until one is. */
const currentCall = () => state.called ?? likelyCalls()[0];

/** Whether the partner is the player opposite. The setting is kept, but unused, while there are five players. */
const fixedPartner = () => state.fixed && state.players === 4;

/** Whether the partner must play the called card on the first trick of its suit. The setting is kept, but unused, with a fixed partner. */
const forcedCall = () => state.forced && !fixedPartner();

function render() {
  const full = state.hand.size === 10;
  const trump = currentTrump();
  $('count').textContent = `${state.hand.size} of 10`;
  for (const [c, b] of cardButtons) {
    b.setAttribute('aria-pressed', state.hand.has(c));
    b.disabled = full && !state.hand.has(c);
    b.hidden = !exists(c, state.players);
  }
  $('hand').classList.toggle('all-ranks', state.players === 5);
  for (const b of $('players').children) b.setAttribute('aria-pressed', Number(b.dataset.players) === state.players);
  $('partner-fixed').checked = fixedPartner();
  $('partner-fixed').disabled = state.players !== 4;
  $('call-forced').checked = forcedCall();
  $('call-forced').disabled = fixedPartner();
  $('call-section').hidden = fixedPartner();
  $('games').value = state.games.toLocaleString('en-US');
  $('games-slider').value = Math.log10(state.games);
  $('games-slider').setAttribute('aria-valuetext', `${$('games').value} games`);
  [...$('trump').children].forEach((b, t) => b.setAttribute('aria-pressed', t === trump));
  const likely = likelyCalls();
  const called = currentCall();
  callButtons.forEach((b, i) => {
    const c = likely[i];
    b.hidden = c === undefined; // the whole suit is in hand
    if (b.hidden) return;
    b.dataset.card = c;
    b.textContent = cardName(c);
    b.className = suitOf(c) > 1 ? 'red' : '';
    b.setAttribute('aria-pressed', c === called);
  });
  const others = callOptions().filter((c) => !likely.includes(c));
  $('other-call').replaceChildren(new Option('Other', ''), ...others.map((c) => new Option(cardName(c), c)));
  $('other-call').value = others.includes(called) ? called : '';
  $('other-call').classList.toggle('chosen', $('other-call').value !== '');
  $('run').disabled = !full;
  $('run').textContent = 'Simulate';
}

// --- Simulation ---

function stop(message) {
  workers.forEach((w) => w.terminate());
  workers = [];
  $('progress').hidden = true;
  $('status').textContent = message;
  $('run').textContent = 'Simulate';
}

function run() {
  const { players, games: total } = state;
  const trump = currentTrump();
  const called = fixedPartner() ? FIXED_PARTNER : currentCall();
  const forced = forcedCall();
  const hand = [...state.hand];
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  const count = Math.max(1, Math.min(8, navigator.hardwareConcurrency || 4));
  const tricks = Array(11).fill(0);
  const lost = Array(JOKER + 1).fill(0);
  let [played, alone, running] = [0, 0, count];
  const started = performance.now();
  $('results').hidden = true;
  $('run').textContent = 'Stop';
  $('progress').max = total;
  $('progress').value = 0;
  $('progress').hidden = false;
  $('status').textContent = 'Dealing…';
  workers = Array.from({ length: count }, (_, from) => {
    const w = new Worker('worker.js');
    w.onerror = () => stop('Something went wrong while simulating.');
    w.onmessage = ({ data }) => {
      if (data.error) return stop(data.error);
      for (const r of data.batch) {
        tricks[r & 15]++;
        if (r & 16) alone++;
      }
      data.lost?.forEach((n, c) => { lost[c] += n; });
      played += data.batch.length;
      $('progress').value = played;
      $('status').textContent = `${played.toLocaleString()} of ${total.toLocaleString()} games`;
      if (data.done && --running === 0) {
        stop(`${total.toLocaleString()} games in ${((performance.now() - started) / 1000).toFixed(1)} s`);
        $('progress').hidden = false; // leave the full bar up until something changes
        show({ tricks, lost, alone, total, players, trump, called });
      }
    };
    w.postMessage({ hand, players, trump, called, forced, seed, from, step: count, total });
    return w;
  });
}

// --- Results ---

const pct = (x) => (x > 0 && x < 0.01 ? '<1%' : x < 1 && x > 0.99 ? '>99%' : `${Math.round(x * 100)}%`);
const signed = (x) => (Math.round(x) > 0 ? '+' : Math.round(x) < 0 ? '−' : '') + Math.abs(Math.round(x));

function show({ tricks, lost, alone, total, players, trump, called }) {
  const bids = [6, 7, 8, 9, 10].map((bid) => {
    const points = tricks.map((_, t) => engine.score(trump, bid, t) - engine.defender_points(t));
    const mean = tricks.reduce((sum, n, t) => sum + n * points[t], 0) / total;
    const variance = tricks.reduce((sum, n, t) => sum + n * (points[t] - mean) ** 2, 0) / total;
    const makes = tricks.slice(bid).reduce((a, b) => a + b, 0) / total;
    return { bid, worth: engine.score(trump, bid, bid), makes, mean, margin: 1.96 * Math.sqrt(variance / total) };
  });
  const best = bids.reduce((a, b) => (b.mean > a.mean ? b : a));
  const average = tricks.reduce((sum, n, t) => sum + n * t, 0) / total;
  const defenders = tricks.reduce((sum, n, t) => sum + n * engine.defender_points(t), 0) / total;
  const fixed = called === FIXED_PARTNER;
  const symbol = trump < 4 ? SUITS[trump] : 'NT';

  $('title').textContent = `${players} players: ${SUIT_NAMES[trump]}, ${fixed ? 'partner opposite' : `calling ${cardName(called)}`}`;
  $('summary').textContent = best.mean > 0
    ? `Best bid: ${best.bid}${symbol}, worth ${signed(best.mean)} net points on average. You take ${average.toFixed(1)} tricks on average.`
    : `Every bid has a net loss on average. You take ${average.toFixed(1)} tricks on average.`;
  $('bids').replaceChildren(...bids.map((b) => {
    const tr = document.createElement('tr');
    if (b === best && b.mean > 0) tr.className = 'best';
    for (const text of [`${b.bid}${symbol}`, b.worth, pct(b.makes), `${signed(b.mean)} ± ${Math.round(b.margin)}`]) {
      tr.insertCell().textContent = text;
    }
    return tr;
  }));
  $('note').textContent = `Net points are yours minus the defenders’, who get 10 per trick (${defenders.toFixed(1)} on average here). `
    + (fixed ? '' : `Your called card was in the kitty in ${pct(alone / total)} of games, and you played those alone. `)
    + `The ± is the 95% margin from the number of games. All ${players} players play perfectly with every hand visible, so real games will vary.`;
  chart(tricks, total);
  const threats = lost.map((n, c) => ({ n, c })).filter(({ n }) => n).sort((a, b) => b.n - a.n).slice(0, THREATS);
  $('threats-section').hidden = !threats.length;
  $('threats').replaceChildren(...threats.map(({ n, c }) => {
    const li = document.createElement('li');
    const red = c !== JOKER && suitOf(c) > 1;
    li.innerHTML = `<span class="card${red ? ' red' : ''}">${cardFace(c)}</span>`;
    li.append(pct(n / total));
    return li;
  }));
  $('results').hidden = false;
  $('results').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

function chart(tricks, total) {
  const [W, H, base, slot] = [600, 210, 180, 600 / 11];
  const width = slot - 2; // a sliver of space between bars
  const peak = Math.max(...tricks);
  const bars = tricks.map((n, t) => {
    const x = slot * (t + 0.5);
    const h = n ? Math.max(2, (n / peak) * 145) : 0;
    const r = Math.min(4, h);
    const label = `${t} tricks: ${n} of ${total} games (${(n / total * 100).toFixed(1)}%)`;
    return `<g tabindex="0" role="img" aria-label="${label}" data-tip="${label}">
      <rect x="${x - slot / 2}" y="0" width="${slot}" height="${H}" fill="transparent"/>
      ${n ? `<path class="bar" d="M${x - width / 2} ${base}v${r - h}q0 ${-r} ${r} ${-r}h${width - 2 * r}q${r} 0 ${r} ${r}v${h - r}z"/>
      <text x="${x}" y="${base - h - 7}">${pct(n / total)}</text>` : ''}
      <text class="tick" x="${x}" y="${base + 20}">${t}</text></g>`;
  }).join('');
  $('chart').innerHTML = `<svg viewBox="0 0 ${W} ${H}">${bars}<line class="axis" x1="0" x2="${W}" y1="${base}" y2="${base}"/></svg>`;
  for (const g of $('chart').querySelectorAll('g')) {
    g.onpointerenter = g.onfocus = () => showTip(g, g.dataset.tip);
    g.onpointerleave = g.onblur = hideTip;
  }
}

// --- Tooltips ---

/** Show text above an element, or below it if there is no room. */
function showTip(el, text) {
  const box = el.getBoundingClientRect();
  const tip = $('tip');
  tip.textContent = text;
  tip.hidden = false;
  const half = tip.offsetWidth / 2 + 8;
  const above = box.y - 4 - tip.offsetHeight;
  tip.style.left = `${Math.min(innerWidth - half, Math.max(half, box.x + box.width / 2))}px`;
  tip.style.top = `${above >= 8 ? above : box.bottom + 4}px`;
}
function hideTip() {
  $('tip').hidden = true;
}

// Info buttons open on hover, focus or tap. A tap has no "leave", so tapping elsewhere closes them.
for (const b of document.querySelectorAll('.info')) {
  const open = () => showTip(b, $(b.getAttribute('aria-describedby')).textContent);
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
  .catch(() => { $('status').textContent = 'Could not load the engine. Run ./build.sh, then reload.'; });
if ('serviceWorker' in navigator) navigator.serviceWorker.register('sw.js').catch(() => {});
