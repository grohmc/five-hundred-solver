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
// How the games are shared between the calls: see run().
const FIRST_ROUND = 0.025; // of all games, for each call
const FIRST_ROUND_MIN = 20;
const CLEARLY_BEHIND = 2; // standard errors
const EXTRA_SHARE = 0.1; // of all games, the least for each call that isn't compared: going alone, and the joker when it's only for 10 bids
const NO_ENGINE = 'Could not load the engine. Run ./build.sh, then reload.';
const FIXED_PARTNER = 255; // sent to the engine instead of a called card
const $ = (id) => document.getElementById(id);

const suitOf = (c) => Math.floor(c / 13);
const rankOf = (c) => c % 13 + 2;
const rankName = (c) => RANKS[rankOf(c)] ?? String(rankOf(c));
const cardName = (c) => (c === JOKER ? 'JK' : rankName(c) + SUITS[suitOf(c)]);
const cardFace = (c) => (c === JOKER ? 'JK' : `${rankName(c)}<small>${SUITS[suitOf(c)]}</small>`); // suit below the rank
// Four players leave out the 2s, 3s and black 4s.
const exists = (c, players) => c === JOKER || players === 5 || rankOf(c) >= (suitOf(c) < 2 ? 5 : 4);

const state = { players: 4, games: 10000, hand: new Set(), trump: null, fixed: false, forced: true, jokerCalls: 'never', ...load() };
let workers = [];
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

const cardButtons = new Map();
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

function stop(message) {
  workers.forEach((w) => w.terminate());
  workers = [];
  $('progress').hidden = true;
  $('status').textContent = message;
  $('run').textContent = 'Simulate';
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

/**
 * Play the games, sharing them between the calls. Each call starts with a few. After every round the ones
 * clearly behind drop out and the rest double their games, so most go to the call that ends up on screen.
 *
 * Two calls play alongside without being compared with the others, until they have EXTRA_SHARE of the games:
 * - Going alone, which is calling a card you hold. It's never suggested, only shown under "Going alone".
 * - The joker, if it can only be called for 10 bids, as it would always win. It goes on for longer if its
 *   10 bid could be the best bid.
 */
function run() {
  if (!engine) return stop(NO_ENGINE);
  const { players, games: total } = state;
  const trump = currentTrump();
  const forced = forcedCall();
  const hand = [...state.hand];
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  const count = Math.max(1, Math.min(8, navigator.hardwareConcurrency || 4));
  const tally = (called) => ({ called, tricks: Array(11).fill(0), lost: Array(JOKER + 1).fill(0), alone: 0 });
  let calls = (fixedPartner() ? [FIXED_PARTNER] : possibleCalls(hand, players, trump)).map(tally);
  const ten = jokerCalls() === 'tens' && !state.hand.has(JOKER) ? tally(JOKER) : null; // the call for 10 bids, if it has its own
  const alone = fixedPartner() ? null : tally(hand[0]); // any card will do, as the simulation shows everyone your hand
  let playing = [...calls, ten, alone].filter(Boolean);
  let [played, each, running] = [0, 0, 0]; // games in all, games for each call still playing, busy workers
  const started = performance.now();
  $('results').hidden = true;
  $('run').textContent = 'Stop';
  $('progress').max = total;
  $('progress').value = 0;
  $('progress').hidden = false;
  $('status').textContent = 'Dealing…';

  const playRound = () => {
    if (total - played < playing.length) playing = calls = calls.slice(0, 1); // too few left to go round
    const share = Math.floor((total - played) / playing.length);
    const round = each || Math.max(FIRST_ROUND_MIN, Math.ceil(total * FIRST_ROUND));
    const from = each;
    each += playing.length > 1 ? Math.min(share, round) : share;
    running = count;
    workers.forEach((w, i) => w.postMessage({
      hand, players, trump, calls: playing.map((c) => c.called), forced, seed, from: from + i, to: each, step: count,
    }));
  };
  const endRound = () => {
    calls = contenders(calls);
    const extras = playing.filter((c) => (c === ten || c === alone)
      && (each < total * EXTRA_SHARE || (c === ten && tenInContention(ten, calls[0], trump))));
    playing = [...calls, ...extras];
    if (played < total) return playRound();
    stop(`${total.toLocaleString()} games in ${((performance.now() - started) / 1000).toFixed(1)} s`);
    $('progress').hidden = false; // leave the full bar up until something changes
    show({ call: calls[0], ten: ten ?? calls[0], alone, players, trump });
  };
  workers = Array.from({ length: count }, () => {
    const w = new Worker('worker.js');
    w.onerror = () => stop('Something went wrong while simulating.');
    w.onmessage = ({ data }) => {
      if (data.error) return stop(data.error);
      data.batch.forEach((results, i) => {
        for (const r of results) {
          playing[i].tricks[r & 15]++;
          if (r & 16) playing[i].alone++;
        }
        played += results.length;
      });
      data.lost?.forEach((cards, i) => cards.forEach((n, c) => { playing[i].lost[c] += n; }));
      $('progress').value = played;
      $('status').textContent = `${played.toLocaleString()} of ${total.toLocaleString()} games`;
      if (data.done && --running === 0) endRound();
    };
    return w;
  });
  playRound();
}

// --- Results ---

const pct = (x) => (x > 0 && x < 0.01 ? '<1%' : x < 1 && x > 0.99 ? '>99%' : `${Math.round(x * 100)}%`);
const signed = (x) => (Math.round(x) > 0 ? '+' : Math.round(x) < 0 ? '−' : '') + Math.abs(Math.round(x));

/** Fill a table with the results of each bid, `best` in bold. `calls` adds the called cards. */
function fillTable(id, bids, best, symbol, calls) {
  $(id).replaceChildren(...bids.map((b) => {
    const tr = document.createElement('tr');
    if (b === best) tr.className = 'best';
    for (const text of [`${b.bid}${symbol}`, ...(calls ? [cardName(b.by.called)] : []), b.worth, pct(b.makes), `${signed(b.mean)} ± ${Math.round(b.margin)}`]) {
      tr.insertCell().textContent = text;
    }
    return tr;
  }));
}

/** Fill in "Going alone". The best bid is named even at a loss, as that can be worth it to deny someone else the points. */
function showAlone(tricks, players, trump, symbol) {
  const bids = bidResults(() => ({ tricks }), trump);
  const best = bestBid(bids);
  $('alone-summary').textContent = `Best bid alone: ${best.bid}${symbol}, worth ${signed(best.mean)} net points on average. `
    + `You take ${average(tricks).mean.toFixed(1)} tricks on average.`;
  $('alone-note').textContent = `If you call a card you hold, you have no partner and the other ${players - 1} players defend together. `
    + `These results are from ${sum(tricks).toLocaleString()} games of their own. It doesn’t matter which of your cards you call, `
    + 'as everyone in the simulation sees every hand. At the table the defenders may not know that you’re alone, which can help you.';
  fillTable('alone-bids', bids, best, symbol, false);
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
  const symbol = trump < 4 ? SUITS[trump] : 'NT';

  $('title').textContent = `${players} players: ${SUIT_NAMES[trump]}, ${fixed ? 'partner opposite' : `calling ${cardName(called)}`}`;
  $('summary').textContent = best
    ? `Best bid: ${best.bid}${symbol}${fixed ? '' : ` calling ${cardName(called)}`}, worth ${signed(best.mean)} net points on average. You take ${taken} tricks on average.`
    : `Every bid has a net loss on average. You take ${taken} tricks on average.`;
  $('call-heading').hidden = fixed;
  fillTable('bids', bids, best, symbol, !fixed);
  const ownTen = ten !== call;
  $('note').textContent = `Net points are yours minus the defenders’, who get 10 per trick (${defenders} on average here). `
    + (fixed ? '' : (call.called === JOKER ? 'JK was the only call tried, as it’s the strongest card you lack. '
      : `Of the calls tried${ownTen ? ' for bids up to 9' : ''}, the highest card you lack in each suit, ${cardName(call.called)} took the most tricks. `)
      + `These results are from its ${sum(call.tricks).toLocaleString()} games. `
      + (ownTen ? `A 10 bid calls JK, the strongest card you lack, and has ${sum(ten.tricks).toLocaleString()} games of its own. ` : '')
      + `${cardName(called)} was in the kitty in ${pct(inKitty / total)} of its games, and you played those alone. `)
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
  $('alone').hidden = !alone;
  if (alone) showAlone(alone.tricks, players, trump, symbol);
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
  .catch(() => { $('status').textContent = NO_ENGINE; });
if ('serviceWorker' in navigator) navigator.serviceWorker.register('sw.js').catch(() => {});
