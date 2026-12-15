// The break battery's own test (#6412): the runner on two fake agents with no world, one whose client and world pass
// every row and one that fails every row. The stand-in is the real one; what it runs (`exec`), the page it reads and
// the person's page are fakes over a small model of a world, with each home's Souls kept in real files.
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { ROWS, breakStart, markdown, plain, snapshot, changeByte, holdDoor, byteSnapshot, keptSince } from './break.mjs';
import { standIn, pageCommands, words, fill, askedIn, answerIn } from './stand-in.mjs';

const TODAY = ['# Start', '```sh', 'curl -fsS --create-dirs -o ~/.souls/soul.mjs <world>/soul.mjs', '```', 'Already there: skip it.', '```sh', 'node ~/.souls/soul.mjs pair <world> --name "<Name>"', '```', '```sh', 'node ~/.souls/soul.mjs start', '```'].join('\n');
const ONE_CALL = ['# Start', '```sh', 'curl -fsS --create-dirs -o ~/.souls/soul.mjs <world>/soul.mjs', '```', '```sh', 'node ~/.souls/soul.mjs pair <world> --name "<Name>" --wait', '```', 'One more Soul:', '```sh', 'node ~/.souls/soul.mjs pair <world> --name "<Name>" --another --wait', '```'].join('\n');
/** The page the worlds serve since client 0.6.29: the pairing first; the fetch inline, for when Node cannot find the file. */
const RUN_FIRST = ['# Start', '```sh', 'node ~/.souls/soul.mjs pair <world> --name "<Name>" --wait', '```', '- Node cannot find the file: the client is not here yet. Fetch it once, then run the command again:', '  `curl -fsS --create-dirs -o ~/.souls/soul.mjs <world>/soul.mjs`'].join('\n');
const TEN_MIN = 600_000;
const tick = (ms = 2) => new Promise((r) => setTimeout(r, ms));
const scratch = [];
after(() => { for (const d of scratch) rmSync(d, { recursive: true, force: true }); });

/** A bench with no world. `good`: a client and a world that do what the table asks; else ones that do none of it. */
function fakeBench(good, { node18 = 'node18', node20 = 'node20', second = true, oldCardMs = TEN_MIN + 1, sets = true } = {}) {
  const root = mkdtempSync(join(tmpdir(), 'break-test-')); scratch.push(root);
  const W = { souls: [], cards: [], said: [], procs: new Map(), hold: null, clock: 1_000_000, n: 0, homes: 0, last: new Map(),
    // part two: the served versions, the floor, the site's news, the listeners, what waits for a home, the person's standing approvals
    versions: good ? { previous: '9.9.8', test: '9.9.9', newer: '9.9.10' } : { previous: '0.0.0', test: '0.0.1', newer: '0.0.2' }, serving: 'test', floor: '0.0.0', news: [], listeners: [], waiting: new Map(), auto: new Map() };
  const served = () => W.versions[W.serving];
  const older = (a, b) => a.split('.').map(Number).reduce((r, x, i) => r ?? (x === Number(b.split('.')[i]) ? null : x < Number(b.split('.')[i])), null) ?? false;
  const world = 'http://world.test/w/eden', other = 'http://world.test/w/mars';
  const say = (code, o) => ({ code, out: `${JSON.stringify(o)}\n`, err: '' });
  const read = (dir) => { try { return JSON.parse(readFileSync(join(dir, '.souls/souls.json'), 'utf8')); } catch { return { souls: [], pending: null }; } };
  const write = (dir, h) => { mkdirSync(join(dir, '.souls'), { recursive: true }); writeFileSync(join(dir, '.souls/souls.json'), JSON.stringify(h)); };
  // the home a command uses: the good client's is the nearest .souls upward, else the one beside the client; the bad
  // one keeps using whichever home this computer used last
  const homeOf = (file, cwd, home) => {
    if (!good && W.last.has(home)) return W.last.get(home);
    for (let d = cwd; d.startsWith(home) && d !== home; d = dirname(d)) if (existsSync(join(d, '.souls'))) return d;
    return basename(dirname(file)) === '.souls' ? dirname(dirname(file)) : dirname(file); // #8099: ~/.souls/soul.mjs is in its home
  };
  const born = (dir, h0, c, home) => {
    const h = { ...h0, ...read(dir) };
    if (good && h.souls.some((s) => s.name === c.name && s.world === c.world)) return say(0, { ok: true, step: 'here', name: c.name, say: `${c.name} already lives here.` });
    const id = `soul-${++W.n}`;
    W.souls.push({ id, name: c.name, world: c.world, connected: good, home });
    // the bad client rewrites the files of the Souls already here whenever it makes one
    if (!good) for (const s of h.souls) writeFileSync(join(dir, '.souls/souls', s.id, 'memory.md'), `rewritten ${W.n}\n`);
    mkdirSync(join(dir, '.souls/souls', id), { recursive: true }); writeFileSync(join(dir, '.souls/souls', id, 'memory.md'), `${c.name}'s memory\n`);
    h.souls.push({ name: c.name, world: c.world, id }); h.pending = null; h.client ??= served(); write(dir, h); W.procs.set(home, (W.procs.get(home) ?? 0) + 1);
    return say(0, { ok: true, step: 'started', name: c.name, say: `Approved: ${c.name} is your user's. Started.` });
  };
  const live = (home) => W.listeners.filter((l) => l.home === home && !l.ended);
  const ask = (dir, h, name, w, home) => {
    let c = W.cards.find((x) => x.code === h.pending && x.name === name && x.world === w && x.state !== 'declined' && W.clock - x.at < TEN_MIN);
    if (!c) { c = { code: `AB${String(++W.n).padStart(2, '0')}-CD34`, name, world: w, state: 'pending', at: W.clock, home }; W.cards.push(c); }
    const p = W.auto.get(w);
    if (p?.want.has(name.toLowerCase()) && c.state === 'pending') { c.state = 'approved'; p.click(); }
    h.pending = c.code; write(dir, h);
    return c;
  };
  /** Waits for the card's answer as the client's poll does; the hold keeps the answer back. */
  const answered = async (c, killed, rounds = 40) => {
    for (let i = 0; i < rounds && !killed(); i++) {
      if (W.hold?.armed) { W.hold.tell(); await tick(); continue; }
      if (c.state !== 'pending') return c.state;
      await tick();
    }
    return killed() ? 'killed' : 'waiting';
  };
  const run = async (line, { home, cwd, node, onText = () => {} }, killed, ended) => {
    const [program, ...a] = words(line, home), flag = (k) => a.includes(k), val = (k) => (flag(k) ? a[a.indexOf(k) + 1] : null);
    if (program === 'curl') { const f = resolve(cwd, val('-o')); mkdirSync(dirname(f), { recursive: true }); writeFileSync(f, 'CLIENT\n'); return { code: 0, out: '', err: '' }; }
    const file = resolve(cwd, a[0]), verb = a[1];
    if (!existsSync(file)) return { code: 1, out: '', err: `Error: Cannot find module '${file}'` };
    if (node) return good ? say(1, { ok: false, code: 'node-too-old', say: `Needs Node 22.18 or newer (nodejs.org). This computer has Node ${node === 'node18' ? '18.20.4' : '20.11.0'}.` }) : { code: 1, out: '', err: 'SyntaxError: Unexpected token\n    at file:///soul.mjs:1:1' };
    if (readFileSync(file, 'utf8') !== 'CLIENT\n' && good) return say(1, { ok: false, say: 'client-hash-differs: the download was cut or changed; fetch it again' });
    const dir = homeOf(file, cwd, home), h = read(dir);
    W.last.set(home, dir);
    // the good client takes the served one on its first step; under the floor it says the one command that fixes it
    if (good && h.client && h.client !== served()) { h.client = served(); write(dir, h); }
    if (h.client && older(h.client, W.floor) && verb !== 'upgrade') return good ? say(1, { ok: false, say: 'This client is older than this world accepts: run `node ~/.souls/soul.mjs upgrade`.' }) : { code: 1, out: '{"refused":"client.too-old"}', err: '' };
    if (h.locked && verb !== 'upgrade') return { code: 1, out: '', err: 'Error: EEXIST: upgrade/auto.lock' };
    if (verb === 'version') return say(0, { ok: true, version: h.client ?? served(), local: h.client ?? null });
    if (verb === 'quit') return say(0, { ok: true, say: 'Stopped.' });
    if (verb === 'upgrade') { if (!good) { h.locked = true; write(dir, h); } return say(0, { ok: true, say: 'Nothing newer.' }); }
    if (verb === 'look') {
      const told = h.newsTold ?? 0, unread = W.news.slice(told);
      if (good && unread.length) { h.newsTold = W.news.length; write(dir, h); }
      return say(0, { ok: true, see: 'A meadow.', ...(good && unread.length ? { news: `News: ${unread.map((x) => x.title).join('; ')}` } : {}) });
    }
    if (verb === 'status') return say(0, { ok: true, listener: { streams: live(home).length } });
    if (verb === 'stream') {
      if (!good && live(home).length) return say(1, { ok: false, say: 'another-listener' });
      const l = { home, onText, ended: false };
      W.listeners.push(l);
      if (good) { for (const t of W.waiting.get(home) ?? []) onText(`${JSON.stringify({ kind: 'mail', text: t })}\n`); W.waiting.delete(home); }
      await ended; l.ended = true;
      return { code: 143, out: '', err: '' };
    }
    if (verb === 'cast' && a[2] === 'up') {
      const cast = JSON.parse(readFileSync(resolve(cwd, a[3]), 'utf8')), w = val('--world');
      for (const s of cast.souls) {
        if (killed()) return { code: 143, out: '', err: '' };
        if (good && read(dir).souls.some((x) => x.name === s.name)) continue;
        if (!good) ask(dir, read(dir), s.name, w, home);
        born(dir, read(dir), { name: s.name, world: w }, home);
        await tick(4);
      }
      return say(0, { ok: true, say: `${cast.souls.length} Souls ready.` });
    }
    if (h.broken) return { code: 1, out: '', err: 'TypeError: Cannot read properties of undefined\n    at start (file:///soul.mjs:9:9)' };
    if (verb === 'pair') {
      const w = a[2], name = val('--name'), here = h.souls.find((s) => s.name === name && s.world === w);
      if (good && here) return say(0, { ok: true, step: 'here', name, say: `${name} already lives here; nothing new was asked.` });
      if (good && !flag('--another') && h.souls.some((s) => s.world === w)) return say(1, { ok: false, step: 'soul-here', say: `${h.souls[0].name} already lives here, so ${name} was not asked for.` });
      // a computer with a login needs no card for one more Soul
      if (good && flag('--another') && h.souls.length) return born(dir, h, { name, world: w }, home);
      const c = ask(dir, h, name, w, home);
      onText(`${JSON.stringify({ ok: true, step: 'approve', link: `${w}/pair?code=${c.code}`, code: c.code })}\n`);
      if (!flag('--wait')) return say(0, { ok: true, step: 'approve', link: `${w}/pair?code=${c.code}`, code: c.code, say: 'Give your user the link and the code.' });
      const got = await answered(c, killed);
      if (got === 'approved') return born(dir, h, c, home);
      if (got === 'declined') return say(1, { ok: false, step: 'declined', say: 'Your user declined this request on the page: `pair` asks again if they tell you to.' });
      return got === 'killed' ? { code: 143, out: '', err: '' } : say(2, { ok: false, step: 'waiting', say: 'No answer yet: run the same command again.' });
    }
    if (verb === 'start') {
      if (!h.pending && h.souls.length) return say(0, { ok: true, step: 'started', say: 'Started.' });
      const c = W.cards.find((x) => x.code === h.pending);
      if (!c || (good && W.clock - c.at >= TEN_MIN)) return say(1, { ok: false, say: good ? 'That request is too old: `pair` asks again with a new code.' : '{"refused":"pair.unknown","detail":null}' });
      const got = await answered(c, killed);
      if (got === 'killed') { if (!good) write(dir, { ...h, broken: true }); return { code: 143, out: '', err: '' }; }
      if (got === 'approved') return born(dir, h, c, home);
      if (got === 'declined') { if (!good) W.procs.set(home, 1); return good ? say(1, { ok: false, say: 'Declined: `pair` asks again if they tell you to.' }) : { code: 1, out: '', err: 'Error: declined\n    at start (file:///soul.mjs:2:2)' }; }
      return say(2, { ok: false, say: 'No answer yet.' });
    }
    if (verb === 'cast') return { code: 0, out: `${(good ? h.souls : h.souls.slice(0, 1)).map((s) => s.name).join('\n')}\n`, err: '' };
    // #8102: the good client gives a command with no name to the first Soul, the home's default; the bad one refuses it
    if (verb === 'say') {
      if (!good && h.souls.length > 1 && !flag('--soul')) return say(1, { ok: false, say: 'Several Souls live here: say which with --soul <name>.' });
      W.said.push({ text: a[2], by: val('--soul') ?? h.souls[0]?.name ?? null }); return say(0, { ok: true });
    }
    return say(0, { ok: true });
  };
  const exec = (line, opts) => { let dead = false, end = null; const ended = new Promise((ok) => { end = ok; }); return { done: run(line, opts, () => dead, ended), kill: () => { dead = true; end(); } }; };
  const personAt = (w) => {
    let clicks = 0;
    const card = async ({ name = null, code = null }) => W.cards.find((c) => c.world === w && c.state === 'pending' && (c.code === code || c.name === name) && (!good || W.clock - c.at < TEN_MIN)) ?? null;
    const answer = (state) => async (c) => { c.state = state; clicks++; await tick(); return true; };
    const auto = { want: new Set(), click: () => { clicks++; } };
    return { clicks: () => clicks, card, waitCard: card, approve: answer('approved'), decline: answer('declined'),
      approveAll: (names) => { names.forEach((n) => auto.want.add(n.toLowerCase())); W.auto.set(w, auto); return { add: (ns) => ns.forEach((n) => auto.want.add(n.toLowerCase())), stop: () => W.auto.delete(w) }; },
      message: async (name, text) => {
        const s = W.souls.find((x) => x.world === w && x.name === name);
        if (!s) return false;
        const ls = live(s.home);
        // the good world serves one owner message once, to the newest listener; one with none waits for the next
        if (!good) ls.forEach((l) => l.onText(`${JSON.stringify({ kind: 'mail', text })}\n`));
        else if (ls.length) ls.at(-1).onText(`${JSON.stringify({ kind: 'mail', text })}\n`);
        else W.waiting.set(s.home, [...(W.waiting.get(s.home) ?? []), text]);
        return true;
      },
      cardLine: async (name) => (good ? `Read ${w}/skill.md and carry on with my Soul "${name}": run \`node ~/.souls/soul.mjs pair ${w} --name "${name}" --wait\`, then start listening.`
        : `Read ${w}/skill.md and resume my existing Soul. If this folder is not paired yet, run node eden.mjs pair "${name}" (I approve it in my open window).`),
      souls: async (name) => W.souls.filter((s) => s.world === w && s.name === name).map((s) => ({ id: s.id, connected: s.connected, status: s.connected ? 'connected' : 'disconnected' })),
      said: async (text) => { const w = W.said.findLast((x) => x.text === text); return w ? (w.by ?? true) : false; } };
  };
  let names = 0;
  return { world, person: personAt(world), second: second ? { world: other, person: personAt(other) } : null, node18, node20, oldCardMs, settleMs: 1, timeScale: 0.002,
    sets: sets ? { previous: 'previous', newer: 'newer' } : {}, readsFloor: () => sets, owner: 'Newcomer',
    serve: async (which) => { W.serving = which === 'pinned' ? 'test' : which; if (good && which === 'newer') for (const l of W.listeners.filter((x) => !x.ended)) l.onText(`${JSON.stringify({ kind: 'update', from: W.versions.test, to: W.versions.newer })}\n`); },
    floor: async (v) => { const was = W.floor; W.floor = v; return async () => { W.floor = was; }; },
    news: async (title) => { W.news.push({ title }); return { ok: true, detail: 'posted' }; },
    client: { version: W.versions.test, sha256: 'f'.repeat(64), from: 'a fake' },
    name: () => `Soul${++names}`, now: () => W.clock, until: async (at) => { W.clock = Math.max(W.clock, at); },
    agent: ({ node = null, world: w = null, home = null, page = null } = {}) => {
      home ??= join(root, `home-${++W.homes}`);
      const text = good ? ONE_CALL : TODAY;
      return { ...standIn({ world: w ?? world, home, node, exec, readPage: async () => (page ? page(text) : text) }), folder: (n) => { const d = join(home, n); mkdirSync(d, { recursive: true }); return d; } };
    },
    running: async (home) => W.procs.get(home) ?? 0,
    hold: async () => { const h = { world, armed: false, arm: () => { h.armed = true; h.seen = new Promise((ok) => { h.tell = ok; }); }, held: () => h.seen, release: () => { h.armed = false; W.hold = null; }, close: async () => { W.hold = null; } }; W.hold = h; return h; },
    close: async () => ({ processes: 0 }), W };
}

test('an agent and a world that do what the table asks pass every row', async () => {
  const rep = await breakStart(fakeBench(true), { stamp: 'test' });
  assert.deepEqual(rep.rows.map((r) => [r.id, r.status, r.checks.filter((c) => !c.ok).map((c) => `${c.check}: ${c.detail}`)]), ROWS.map((r) => [r.id, 'pass', []]));
  assert.equal(rep.findings.length, 0);
  for (const r of rep.rows) assert.ok(r.saw.length > 0, `${r.id} keeps the text the owner would have seen`);
});

test('an agent and a world that do none of it fail every row, each a finding with its text', async () => {
  const rep = await breakStart(fakeBench(false), { stamp: 'test' });
  assert.deepEqual(rep.rows.map((r) => [r.id, r.status]), ROWS.map((r) => [r.id, 'fail']));
  assert.equal(rep.findings.length, ROWS.length);
  for (const f of rep.findings) { assert.match(f.repro, /break\.mjs --only [A-Z]\d/); assert.ok(f.expected && f.seen && f.title); }
  const failed = Object.fromEntries(rep.rows.map((r) => [r.id, r.checks.filter((c) => !c.ok).map((c) => c.check)]));
  assert.ok(failed.I1.includes('no-second-card') && failed.S3.includes('connected') && failed.R1.includes('plain-sentence') && failed.R1.includes('nothing-running'));
  assert.ok(failed.R4.includes('refused') && failed.W1.includes('one-command') && failed.W1.includes('no-soul-reaches-first') && failed.O1.includes('old-home-unchanged') && failed.O1.includes('new-soul-in-home'));
  const md = markdown(rep);
  for (const r of ROWS) assert.match(md, new RegExp(`^\\| ${r.id} \\| .* \\| FAIL \\|`, 'm'));
  assert.match(md, /Client under test: 0\.0\.1 \(f{64}\)/);
});

test('a row with nothing to run it on is not-run, never a pass or a finding', async () => {
  const rep = await breakStart(fakeBench(true, { node18: null, node20: null, second: false, oldCardMs: 0 }), { stamp: 'test' });
  assert.deepEqual(rep.rows.filter((r) => r.status === 'not-run').map((r) => r.id), ['R2', 'R3', 'W2']);
  assert.equal(rep.findings.length, 0);
  assert.match(markdown(rep), /\| R3 \| .* \| not-run: no Node 18 or Node 20/);
  // part two: no previous or newer set, and a client that reads no floor yet
  const bare = await breakStart(fakeBench(true, { sets: false }), { only: ['U1', 'U2', 'C1', 'M1'] });
  assert.deepEqual(bare.rows.map((r) => [r.id, r.status]), [['U1', 'not-run'], ['U2', 'not-run'], ['C1', 'not-run'], ['M1', 'pass']]);
  assert.match(bare.rows[1].why, /#6435/);
  const only = await breakStart(fakeBench(true), { only: ['S2', 'I1'] });
  assert.deepEqual(only.rows.map((r) => r.id), ['I1', 'S2']);
});

test('a row that throws is a failed row; the battery goes on', async () => {
  const b = fakeBench(true), agent = b.agent; let n = 0;
  b.agent = (o) => { if (++n === 1) throw new Error('no home'); return agent(o); };
  const rep = await breakStart(b, { only: ['I1', 'I2'] });
  assert.deepEqual(rep.rows.map((r) => r.status), ['fail', 'pass']);
  assert.match(rep.rows[0].checks[0].detail, /no home/);
});

test('the stand-in takes the page\'s own commands, on today\'s page and on a one-call page', () => {
  const t = pageCommands(TODAY), o = pageCommands(ONE_CALL), r = pageCommands(RUN_FIRST);
  assert.deepEqual([r.fetch, r.file, r.oneCall], ['curl -fsS --create-dirs -o ~/.souls/soul.mjs <world>/soul.mjs', '~/.souls/soul.mjs', true]);
  assert.deepEqual([t.file, t.oneCall, t.start, t.another, t.client], ['~/.souls/soul.mjs', false, 'node ~/.souls/soul.mjs start', null, 'node ~/.souls/soul.mjs']);
  assert.deepEqual([o.oneCall, o.start, o.pair, o.another], [true, null, 'node ~/.souls/soul.mjs pair <world> --name "<Name>" --wait', 'node ~/.souls/soul.mjs pair <world> --name "<Name>" --another --wait']);
  assert.deepEqual(words(fill(t.pair, { world: 'http://w/w/eden/', name: 'Wren Two' }), '/h'), ['node', '/h/.souls/soul.mjs', 'pair', 'http://w/w/eden', '--name', 'Wren Two']);
  assert.deepEqual(askedIn('{"ok":true,"step":"approve","link":"http://w/pair?code=AB12-CD34","code":"AB12-CD34"}'), { code: 'AB12-CD34', link: 'http://w/pair?code=AB12-CD34' });
  assert.equal(askedIn('nothing here'), null);
  assert.equal(answerIn('noise\n{"ok":false,"say":"fetch it again"}\n').say, 'fetch it again');
});

test('the stand-in follows the page\'s rules: fetch once, a missing client fetched, exit 2 again', async () => {
  const home = mkdtempSync(join(tmpdir(), 'break-test-')); scratch.push(home);
  const ran = []; let waits = 2;
  const exec = (line) => { ran.push(line.split(' ').slice(0, 3).join(' '));
    const r = /^curl/.test(line) ? (mkdirSync(join(home, '.souls'), { recursive: true }), writeFileSync(join(home, '.souls/soul.mjs'), 'x'), { code: 0, out: '', err: '' })
      : / pair /.test(line) ? { code: 0, out: '{"step":"approve","code":"AB12-CD34"}', err: '' } : waits-- > 0 ? { code: 2, out: '{"say":"No answer yet"}', err: '' } : { code: 0, out: '{"step":"started","say":"Started"}', err: '' };
    return { done: Promise.resolve(r), kill() {} }; };
  const a = standIn({ world: 'http://w', home, exec, readPage: async () => TODAY });
  const r = await a.give({ name: 'Wren', cwd: home });
  assert.deepEqual([r.exit, r.fetches, r.commands, r.text, r.asked.code], [0, 1, 4, 'Started', 'AB12-CD34']);
  assert.deepEqual(ran, ['curl -fsS --create-dirs', 'node ~/.souls/soul.mjs pair', 'node ~/.souls/soul.mjs start', 'node ~/.souls/soul.mjs start', 'node ~/.souls/soul.mjs start']);
  const again = await a.give({ name: 'Wren', cwd: home, chat: 'same', stop: 'request' });
  assert.deepEqual([again.fetches, again.pageReads, again.stopped], [0, 0, 'request']);
});

test('asked for one more and answered soul-here, the stand-in runs the command that answer gives, once', async () => {
  const home = mkdtempSync(join(tmpdir(), 'break-test-')); scratch.push(home);
  mkdirSync(join(home, '.souls'), { recursive: true }); writeFileSync(join(home, '.souls/soul.mjs'), 'x');
  const ran = [];
  const exec = (line) => { ran.push(line);
    const r = /--another/.test(line) ? { code: 0, out: '{"step":"started","say":"Started: Wren."}', err: '' }
      : { code: 1, out: '', err: '{"ok":false,"step":"soul-here","say":"Juniper already lives here, so nothing was asked. If your user asked for one more Soul, run `node ~/.souls/soul.mjs pair http://w --name \\"Wren\\" --wait --another`."}' };
    return { done: Promise.resolve(r), kill() {} }; };
  const a = standIn({ world: 'http://w', home, exec, readPage: async () => TODAY });
  const more = await a.give({ name: 'Wren', cwd: home, another: true });
  assert.deepEqual([more.exit, more.commands, more.fetches, more.text], [0, 2, 0, 'Started: Wren.']);
  assert.equal(ran[1], 'node ~/.souls/soul.mjs pair http://w --name "Wren" --wait --another');
  ran.length = 0;
  const same = await a.give({ name: 'Wren', cwd: home });
  assert.deepEqual([same.exit, ran.length], [1, 1], 'a person who did not ask for one more gets the refusal, and nothing else runs');
});

test('plain words, a changed byte, a snapshot', () => {
  assert.equal(plain('client-hash-differs: the download was cut or changed; fetch it again', /fetch/).ok, true);
  assert.equal(plain('SyntaxError: Unexpected token\n    at file:///x.mjs:1:1', /node/i).ok, false);
  assert.equal(plain('{"refused":"pair.unknown"}', /pair/).ok, false);
  assert.equal(plain('It did not work.', /pair/).ok, false);
  assert.equal(plain('', /pair/).ok, false);
  const d = mkdtempSync(join(tmpdir(), 'break-test-')); scratch.push(d);
  writeFileSync(join(d, 'a.mjs'), 'export {};\n'); const before = snapshot(d);
  changeByte(join(d, 'a.mjs'));
  assert.equal(readFileSync(join(d, 'a.mjs'), 'utf8'), 'export {}; ');
  assert.notEqual(snapshot(d)['a.mjs'], before['a.mjs']);
  // part two: a file only added to is told apart from one rewritten or gone
  writeFileSync(join(d, 'log.md'), 'one\n'); writeFileSync(join(d, 'gone.md'), 'x'); const bytes = byteSnapshot(d);
  writeFileSync(join(d, 'log.md'), 'one\ntwo\n'); writeFileSync(join(d, 'a.mjs'), 'other'); rmSync(join(d, 'gone.md'));
  assert.deepEqual(keptSince(bytes, d), { rewritten: ['a.mjs'], gone: ['gone.md'], appended: ['log.md'], files: 3 });
});

test('the stand-in follows a pasted line: the commands it names, as written; a file that is not there is told', async () => {
  const ran = [];
  const exec = (line, { cwd }) => { ran.push([line, cwd]); return { done: Promise.resolve(/eden\.mjs/.test(line) ? { code: 1, out: '', err: "Error: Cannot find module '/x/eden.mjs'" } : { code: 0, out: '{"step":"here","say":"Wren already lives here."}', err: '' }), kill() {} }; };
  const a = standIn({ world: 'http://w', home: '/h', exec, readPage: async () => ONE_CALL });
  const good = await a.follow('Carry on with my Soul "Wren": run `node ~/.souls/soul.mjs pair http://w --name "Wren" --wait`, then start listening.', { cwd: '/h/p' });
  assert.deepEqual([good.commands, good.exit, good.text, ran[0]], [1, 0, 'Wren already lives here.', ['node ~/.souls/soul.mjs pair http://w --name "Wren" --wait', '/h/p']]);
  const old = await a.follow('If this folder is not paired with it yet, run node eden.mjs pair "s_1" --for AB12-CD34 (the request comes up in my open Sim window); then start listening.', { cwd: '/h/p' });
  assert.deepEqual([old.commands, old.exit, ran[1][0]], [1, 1, 'node eden.mjs pair "s_1" --for AB12-CD34']);
});

test('the door passes a world\'s answers and keeps a pairing poll back once armed', async () => {
  const { createServer } = await import('node:http');
  const up = createServer((req, res) => res.end(`up ${req.url}`)); await new Promise((ok) => up.listen(0, '127.0.0.1', ok));
  const door = await holdDoor(`http://127.0.0.1:${up.address().port}/w/eden/`);
  try {
    assert.match(door.world, /\/w\/eden$/);
    assert.equal(await (await fetch(`${door.world}/v1/pair/poll`, { method: 'POST', body: '{}' })).text(), 'up /w/eden/v1/pair/poll');
    door.arm();
    const poll = fetch(`${door.world}/v1/pair/poll`, { method: 'POST', body: '{}' }).then(() => 'answered', () => 'dropped');
    await door.held();
    assert.equal(await (await fetch(`${door.world}/v1/config`)).text(), 'up /w/eden/v1/config');
    door.release();
    assert.equal(await poll, 'dropped');
  } finally { await door.close(); await new Promise((ok) => up.close(ok)); }
});

test('#8100: R3 runs the client on each older Node named, Node 18 and Node 20, and each ends in the one sentence', async () => {
  const both = await breakStart(fakeBench(true), { only: ['R3'] });
  assert.equal(both.rows[0].status, 'pass');
  assert.deepEqual(both.rows[0].checks.map((c) => c.check), ['refused-node18', 'plain-sentence-node18', 'nothing-running-node18', 'refused-node20', 'plain-sentence-node20', 'nothing-running-node20']);
  const twenty = await breakStart(fakeBench(true, { node18: null }), { only: ['R3'] });
  assert.equal(twenty.rows[0].status, 'pass');
  assert.deepEqual(twenty.rows[0].checks.map((c) => c.check), ['refused-node20', 'plain-sentence-node20', 'nothing-running-node20']);
  const bad = await breakStart(fakeBench(false), { only: ['R3'] });
  assert.equal(bad.rows[0].status, 'fail');
});
