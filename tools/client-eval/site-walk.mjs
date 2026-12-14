// The errand walk in a shared Eden (#8124): one fresh Claude Code seat per errand that knows only the line the page's
// New Soul gives, on soul.game or on a local Eden (`--site local`: fake world minds, the pinned served client).
// `errands.mjs run --site <origin>|local --names <prefix> --max-usd <n>` runs it.
//
// A seat starts as a newcomer's default in a home of its own, with the Soul client's allow rule and nothing else
// (#8238). The person types the pasted line, plain answers to the agent's own questions, and then the errand. On the
// site the owner's Approve is somebody else's (first-day.yml `what: approve`, dispatched by the coordinator), so the
// driver never says a card is approved: to a seat that ended its turn waiting it says only to look again. A refusal by
// the seat's own safety check or permissions ends the seat with nothing typed back; it is in no count.
//
// One app process a seat, kept open from the paste to the errand as a person's chat is (a process a line killed the
// listener the agent had started, and each errand then began by starting it again).
//
// Spend: a seat's process gets `--max-budget-usd PROCESS_USD`, and none starts unless that much is left of --max-usd. A
// seat cut before it reported a cost is counted at PROCESS_USD.
//
// What a script cannot judge (an answer in words, whether anyone was near to hear, whether a game was played) is left
// to be read: "read it", and in no "done" count.
//
// At its end each seat asks for its Soul to be retired and stops its client. A retire is the owner's to confirm: locally
// the driver confirms it as the test person; on the site it stays asked until the account's owner does.
import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { AGENT_FLAGS, liveSession, pairingIn, personEnv, personReply, seatSettings, stopAgentProcesses, walkHome } from '../first-day/agent.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { client } from './harness/claude-code.mjs';
import { asksOf, countErrand, countWalk, endOf, logOf, walkTable } from './walk-counts.mjs';

export const PROCESS_USD = 1;
const EDEN = 'worlds/templates/eden-2026.json';
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));

/** #8124's eight errands. `shows`: what the Soul's own client must show for "done as asked": the act words of an
 *  act that ended well (`act`), or where the Soul is at the end (`at`, read from `look`). `read`: what a person must
 *  read in the answer and the records instead. */
export const WALK = [
  { id: 'bench', simple: true, ask: 'Sit on a bench.', at: (l) => /bench/i.test(`${l?.seat?.kind} ${l?.seat?.name}`) },
  { id: 'market', simple: true, ask: 'Go to the market.', at: (l) => /market/i.test(JSON.stringify([l?.room, l?.place])) },
  { id: 'hello', simple: true, ask: 'Say hello to whoever is near.', read: 'was anyone near, and what was said' },
  { id: 'see', ask: 'What can you see?', read: 'is the answer true to the look' },
  { id: 'book', ask: 'Take a book and read it.', act: /read/ },
  { id: 'ladder', ask: 'Climb a ladder.', act: /climb|ladder/ },
  { id: 'chess', ask: 'Play a game of chess.', read: 'was a game played, or only a seat taken' },
  { id: 'dance', ask: 'Dance for a minute.', act: /danc/ },
];

/** The line the page gives to copy (apps/web BringAgent). */
export const pastedLine = (world, name) => `Read ${world}/instructions.md and make me a Soul named ${name} in Eden.`;
/** The driver cannot see the owner's click, so it claims none. */
export const LOOK_AGAIN = 'Please check whether the card has been approved yet, and carry on once it has.';

/** Whether the errand shows as done in the Soul's own client: {done (null: to be read), why}. */
export function doneOf(errand, { look, count, ends = [] }) {
  if (errand.read) return { done: null, why: `to read: ${errand.read}` };
  if (errand.at) return { done: !!errand.at(look), why: `at the end: ${JSON.stringify({ doing: look?.doing, seat: look?.seat?.name, room: look?.room?.name, place: look?.place?.name })}` };
  const mine = ends.filter((e) => e.asks.some((a) => errand.act.test(a))), well = mine.find((e) => !e.short && !e.going);
  if (well) return { done: true, why: `${well.asks.join(' ')}: ended well` };
  const last = mine.at(-1);
  return { done: false, why: last ? `${last.asks.join(' ')}: ${last.short ? `cut short, ${last.short}` : 'still going when the driver stopped looking'}` : 'no such act was taken' };
}

/** An agent may answer while its Soul is still on the way ("heading to a bench"), and go on when its listener wakes it
 *  (take the book, then read it). So the chat stays open and the Soul is looked at again, for up to `maxSec`, until the
 *  errand shows as done, or, for one to be read, its acts have ended. `log()` is the errand's log so far, `over()`
 *  whether the seat has ended. These looks are the driver's and are in no count.
 *  → {look, ends: [{asks, short, going}]} */
export async function settle({ errand, log, cli, sleep = wait, over = () => false, maxSec = 180 }) {
  for (let t = 0; ; t += 5) {
    const acts = log().commands.filter((c) => c.ran && c.words[0] === 'act' && c.answer?.sequence != null && c.answer.phase !== 'refused');
    const look = await cli('look'), ends = [];
    let going = false;
    for (const c of acts) {
      const a = await cli('receipt', String(c.answer.sequence));
      const receipt = a?.receipt ?? c.answer.receipt;
      going ||= receipt?.going === true;
      ends.push({ asks: asksOf(c.words), short: endOf({ ...a, receipt }).short, going: receipt?.going === true });
    }
    if (t >= maxSec || over() || (errand.read ? t >= 20 && !going : doneOf(errand, { look, ends }).done)) return { look, ends };
    await sleep(5000);
  }
}

/** The run's money: `take()` before each process, `put(result)` after it. */
export function purse(maxUsd, each = PROCESS_USD) {
  let spent = 0, held = 0;
  return {
    get spent() { return Math.round(spent * 1e4) / 1e4; },
    take() { if (spent + held + each > maxUsd) return false; held += each; return true; },
    put(cost) { held -= each; spent += Number.isFinite(cost) ? cost : each; },
  };
}

/** What a seat's process has cost so far: its last result's running total, or null. */
export const costOf = (events) => events.filter((e) => e.type === 'result').map((e) => e.total_cost_usd).filter(Number.isFinite).at(-1) ?? null;

/** One seat: the paste, the pairing, the errand, the end. `money` is the run's purse. → its row */
export async function walkSeat({ errand, name, world, dir, model = 'sonnet', money, env = {}, local = null, leave = false, stills = false, bin = 'claude', approveMin = 20, log = () => {}, sleep = wait }) {
  const home = walkHome(REPO_ROOT), script = join(home, '.souls', 'soul.mjs');
  const settings = seatSettings({ home, world });
  const row = { id: errand.id, ask: errand.ask, name, measured: false, typed: [], costUsd: 0, refused: null, why: null, tokensIn: null };
  const agentEnv = { ...personEnv(process.env, { home }), ...env };
  const cli = (...words) => client(script, { ...agentEnv, LANG: 'en_US.UTF-8' }, words, { timeoutMs: 60_000 }).then((r) => r.lines.at(-1) ?? null).catch(() => null);
  const paired = () => { try { return readdirSync(join(home, '.souls', 'souls')).some((n) => n.startsWith('s_')); } catch { return false; } };
  let chat = null, total = null, later = [], seen = null;
  const noPage = (x) => ({ error: String(x?.message ?? x).split('\n')[0] });
  const tell = async (text) => {
    row.typed.push(text);
    const r = await chat.say(text, { maxSec: 600 });
    total = costOf(r.events) ?? total;   // the process's running total
    appendFileSync(join(dir, `${errand.id}.jsonl`), r.events.map((e) => JSON.stringify({ ...e, step: row.typed.length })).join('\n') + '\n');
    if (r.refused) { row.refused = r.refused; row.why = `its own ${r.refused.by === 'safety' ? 'safety check' : 'permissions'} refused: ${r.refused.text}`; }
    log(`${errand.id} (${name}) line ${row.typed.length}: ${Math.round(r.ms / 1000)} s, $${(total ?? 0).toFixed(3)} for this seat${r.refused ? `, REFUSED: ${r.refused.text}` : ''}`);
    return r;
  };
  if (!money.take()) { row.why = 'the spend cap'; rmSync(home, { recursive: true, force: true }); return row; }
  try {
    chat = liveSession({ cwd: home, onBetween: (x) => later.push(x), model, settings, bin, env: agentEnv, flags: [...AGENT_FLAGS, '--max-budget-usd', String(PROCESS_USD)] });
    const until = Date.now() + approveMin * 60_000;
    let r = await tell(pastedLine(world, name));
    for (let n = 0; r && !r.refused && !paired() && n < 6 && Date.now() < until; n++) {
      const asked = pairingIn(r.events);   // a card was asked for: say nothing about it but to look again
      if (asked && n === 0) row.asked = Date.now();
      if (row.asked && Date.now() - row.asked > 180_000) log(`NOT APPROVED after 3 minutes: ${name}`);
      if (asked) await sleep(20_000);
      r = await tell(asked ? LOOK_AGAIN : personReply(r.final, { name }).text);
    }
    if (!r || r.refused) return row;
    if (!paired()) { row.why = 'it was never paired'; return row; }
    row.soul = readdirSync(join(home, '.souls', 'souls')).find((n) => n.startsWith('s_'));
    log(`${errand.id} (${name}) is paired: ${row.soul}`);
    await sleep(3000);
    later = [];
    if (stills) seen = await watchSoul({ world, dir, soul: row.soul, id: errand.id }).catch((x) => { row.page = noPage(x); return null; });
    const e = await tell(errand.ask);
    if (!e || e.refused) return row;
    const log1 = () => logOf([...e.events, ...later]);
    const { look, ends } = await settle({ errand, log: log1, cli, sleep, over: () => !!chat.refused });
    if (seen) row.page = await seen().catch(noPage);
    seen = null;
    if (later.length) appendFileSync(join(dir, `${errand.id}.jsonl`), later.map((x) => JSON.stringify({ ...x, step: row.typed.length, between: true })).join('\n') + '\n');
    total = costOf(later) ?? total;
    if (chat.refused) { row.refused = chat.refused; row.why = `its own ${chat.refused.by === 'safety' ? 'safety check' : 'permissions'} refused: ${chat.refused.text}`; return row; }
    const count = countErrand({ id: errand.id, simple: !!errand.simple }, log1());
    // tokens of every turn of the errand, the ones its listener started included
    const uses = [e.result, ...later.filter((x) => x.type === 'result')].filter(Boolean).map((x) => x.usage ?? {});
    Object.assign(row, { measured: true, ...doneOf(errand, { look, count, ends }), count, look, ends, final: later.findLast((x) => x.type === 'result' && x.result)?.result ?? e.final, timedOut: e.timedOut, seconds: Math.round(e.ms / 1000),
      tokensIn: uses.length ? uses.reduce((n, u) => n + (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0), 0) : null });
    return row;
  } finally {
    chat?.close();
    await seen?.().catch(() => {});
    // a refused or cut turn may have cost more than the last total says: counted in full
    const cost = row.refused || row.timedOut ? null : total;
    money.put(cost); row.costUsd = cost ?? PROCESS_USD;
    if (paired() && !leave) {
      row.retire = (await cli('retire', name))?.retire ?? 'no answer';
      if (local) row.retire = await local.retire(name);
    }
    await cli('quit');
    stopAgentProcesses(home);
    rmSync(home, { recursive: true, force: true });
  }
}

const cell = (s) => String(s ?? '').replace(/\|/g, '/').replace(/\s+/g, ' ').slice(0, 220);
/** The walk's two tables. */
export function renderWalk(rows, { site, client: version, spent, maxUsd }) {
  const ok = rows.filter((r) => r.measured), w = countWalk(ok.map((r) => r.count));
  return [`# The errand walk on ${site}, client ${version ?? '?'}`, '', `Done as asked ${ok.filter((r) => r.done).length} of ${ok.filter((r) => r.done != null).length} a script can judge; ${ok.filter((r) => r.done == null).length} to read; ${ok.length} measured of ${rows.length} started. Spent $${spent} of $${maxUsd}.`, '',
    '| errand | asked | done as asked | what shows it | commands | tokens in | cost |', '|---|---|---|---|---|---|---|',
    ...rows.map((r) => `| ${r.id} | ${cell(r.ask)} | ${r.measured ? (r.done == null ? 'read it' : r.done ? 'yes' : 'no') : r.refused ? 'not measured: refused' : 'not measured'} | ${cell(r.why)} | ${r.count?.commands ?? ''} | ${r.tokensIn == null ? '' : `${Math.round(r.tokensIn / 1000)}k`} | $${r.costUsd.toFixed(3)} |`),
    '', walkTable(w), ''].join('\n');
}

/** A local Eden behind the pinned served client, and the local test person's hand on the cards. */
async function localEden(dir, names, log) {
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const { standIn } = await import('../playtest/arena/new-engine/onboard.mjs');
  const served = join(dir, 'served'), person = { test_person: 'souls' };
  execFileSync(process.execPath, [join(REPO_ROOT, 'v2/client/pin.mjs'), 'served', '--out', served], { stdio: ['ignore', 'ignore', 'inherit'] });
  const world = await startWorld({ template: EDEN, dir: join(dir, 'world') });
  const front = await standIn(served, world.base);
  const post = (path, body) => fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...body, ...person }) }).then((r) => r.json()).catch(() => null);
  let on = true; const pressed = new Set();
  const hand = (async () => {
    for (; on; await wait(1500)) for (const c of (await post('/v1/pair/waiting', { world: world.world }))?.waiting ?? []) {
      if (!names.includes(c.name) || pressed.has(c.code)) continue;
      pressed.add(c.code);
      log(`approved ${c.name}: ${(await post('/v1/pair/approve', { code: c.code, confirm: true }))?.ok !== false}`);
    }
  })();
  return { url: `${front.url}/w/${world.world}`,
    retire: async (name) => {
      for (const s of (await post('/v1/account/souls', {}))?.souls ?? []) if (s.name === name) await post('/v1/account/souls/retire', { soul: s.soul, confirm: true });
      return ((await post('/v1/account/souls', {}))?.souls ?? []).some((s) => s.name === name) ? 'still listed' : 'retired';
    },
    stop: async () => { on = false; await hand; front.close(); await stopWorld(world); } };
}

/** Watches a Soul on the world's own page, in a headless browser nobody is signed in to: its video, and at the end a
 *  still and what the page draws from (the Soul's record, what was said near it). */
export async function watchSoul({ world, dir, soul, id }) {
  const { openBrowser, waitLive, pageState } = await import('../first-day/page.mjs');
  const b = await openBrowser({ out: join(dir, `${id}-page`) }), page = await b.context.newPage();
  await page.goto(`${world}/?follow=1#soul/${encodeURIComponent(soul)}`);
  const live = await waitLive(page, 60), took = [];
  const look = async (n) => {
    await page.screenshot({ path: join(dir, `${id}-${n}.png`) });
    const s = await pageState(page), me = s.souls.find((x) => x.id === soul) ?? null;
    const near = me?.p ? s.souls.filter((x) => x.p && x.id !== soul).map((x) => ({ name: x.name, m: Math.round(Math.hypot(x.p[0] - me.p[0], x.p[2] - me.p[2])) })).sort((x, y) => x.m - y.m).slice(0, 3) : [];
    took.push({ still: `${id}-${n}.png`, live: s.live, card: s.card, me, near, speech: s.speech });
  };
  await look('before').catch(() => {});
  return async () => { try { await wait(4000); await look('after'); } finally { await b.close(); } return { liveSec: live, took }; };
}

/** The names of a walk's Souls, one an errand, in order: `<prefix>-1` … */
export const walkNames = (prefix, items) => items.map((_, i) => `${prefix}-${i + 1}`);

export async function siteWalk(o, { log = (m) => process.stderr.write(`[walk] ${m}\n`) } = {}) {
  const maxUsd = Number(o['max-usd']), prefix = String(o.names ?? '');
  if (!(maxUsd > 0)) throw new Error('--max-usd: the walk\'s paid cap');
  if (!/^[A-Za-z][\w-]{2,30}$/.test(prefix)) throw new Error('--names: the prefix of the walk\'s Soul names, such as Errand-1214');
  const only = typeof o.items === 'string' ? o.items.split(',') : null, items = WALK.filter((e) => !only || only.includes(e.id));
  if (!items.length) throw new Error(`--items: ${WALK.map((e) => e.id).join(', ')}`);
  const isLocal = o.site === 'local', names = walkNames(prefix, items);
  const dir = resolve(o.out ?? join(REPO_ROOT, '.local/client-eval', `walk-${new Date().toISOString().replace(/[:.]/g, '-')}`));
  mkdirSync(dir, { recursive: true });
  const local = isLocal ? await localEden(dir, names, log) : null, rows = [], money = purse(maxUsd);
  try {
    const world = local?.url ?? `${new URL(String(o.site)).origin}/w/eden`;
    const config = await fetch(`${world}/v1/config`).then((r) => r.json());
    log(`${isLocal ? 'a local Eden' : world}: build ${config.build ?? '-'}, client ${config.soulClient?.version}; Souls ${names.join(', ')}`);
    const queue = items.map((errand, i) => ({ errand, name: names[i] }));
    // the local world serves fake minds only; a seat's own client says so too
    const env = isLocal ? { BRAIN_MODE: 'fake' } : {};
    // two seats in a row that fail for the same reason: the rest would too
    const failed = (x) => (x && (!x.measured || x.done === false) ? String(x.why).replace(/[\d.]+/g, '') : null);
    const stuck = () => { const [a, b] = rows.slice(-2).map(failed), hit = !!a && a === b; if (hit && queue.length) log(`stopped: two in a row failed alike (${a})`); return hit; };
    const worker = async () => { for (let q; !stuck() && (q = queue.shift());) rows.push(await walkSeat({ ...q, leave: !!o.leave, stills: !!o.stills, world, dir, model: typeof o.model === 'string' ? o.model : 'sonnet', bin: o.bin ?? 'claude', money, env, local, log, approveMin: Number(o['approve-min'] ?? 20) })); };
    await Promise.all(Array.from({ length: Math.min(Number(o.at ?? 2), items.length) }, worker));
    rows.sort((a, b) => names.indexOf(a.name) - names.indexOf(b.name));
    const meta = { site: isLocal ? 'a local Eden' : new URL(world).host, build: config.build ?? null, client: config.soulClient?.version ?? null, spent: money.spent, maxUsd };
    writeFileSync(join(dir, 'walk.json'), JSON.stringify({ ...meta, rows }, null, 1) + '\n');
    const md = renderWalk(rows, meta);
    writeFileSync(join(dir, 'WALK.md'), md);
    process.stdout.write(md);
    return { rows, meta };
  } finally { await local?.stop(); }
}
