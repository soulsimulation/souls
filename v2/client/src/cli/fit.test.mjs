// K47 (#6181): an answer within an agent app's output window. Hermes Agent hands its turn the last 2,000 characters of a
// command's output; these checks read the output as Hermes would (its tail) and find the Soul's situation whole.
import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { makeHome } from '../home/home.mjs';
import { charsOf, fitAnswer, fitLines, pickLines, takeChars } from './fit.mjs';
import { next } from './stream.mjs';
import { cutToFit, NextQueue } from '../daemon/next-queue.mjs';
import { wakeLine } from '../daemon/stream-lines.mjs';
import { Wakes } from '../wake/wake.mjs';

const HERMES = 2000;
const tail = (text) => text.slice(-HERMES);
const parsed = (text) => text.split('\n').filter(Boolean).map((l) => JSON.parse(l));

// A long `look`, in the order the daemon and the client put it: the situation, the room's things, then the client's own.
const thing = (i) => `cup ${i} (2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b-${100 + i}, ${i} m)`;
const look = {
  ok: true, at: 812, room: { name: 'the hall', kind: 'room', in: 'the town' }, doing: 'standing', holding: 'nothing',
  souls_near: ['Ada (s_ada, 3 m)', 'Bo (s_bo, 5 m)'],
  here: Array.from({ length: 60 }, (_, i) => thing(i)),
  bodies: Array.from({ length: 20 }, (_, i) => `Soul ${i} (s_${i}, ${i + 2} m), standing`),
  outward: ['door north to the square (12 m)'], age: '0.2 s', left: ['the world beyond these places: search it with find'],
  changed: { since: 800, count: 3 },
  update: { behind: true, say: 'a newer client is served: `upgrade`'.padEnd(300, '.') },
  help: 'help find',
};

test('A3: with no budget, or one the answer is under, the answer prints exactly as before', () => {
  assert.equal(fitAnswer(look, null), JSON.stringify(look));
  assert.equal(fitAnswer(look, 0), JSON.stringify(look));
  assert.equal(fitAnswer({ ok: true, phase: 'done' }, 2000), JSON.stringify({ ok: true, phase: 'done' }));
  const lines = [{ v: 1, kind: 'heard', words: 'hi' }, { v: 1, kind: 'mail', id: 'm1', text: 'come here' }];
  assert.equal(fitLines(lines, null), lines.map((l) => JSON.stringify(l) + '\n').join(''));
  assert.equal(fitLines(lines, 2000), lines.map((l) => JSON.stringify(l) + '\n').join(''), 'under the budget: the order kept too');
});

test('A1, A2: a long look fits 2,000 characters, the situation first and whole, the rest named with how to get it', () => {
  assert.ok(JSON.stringify(look).length > 4000, 'the answer is long');
  const line = fitAnswer(look, HERMES - 1) + '\n';
  assert.ok(line.length <= HERMES, `${line.length} characters`);
  const [v] = parsed(tail(line));
  for (const k of ['ok', 'at', 'room', 'doing', 'holding', 'souls_near']) assert.deepEqual(v[k], look[k], `${k} whole`);
  assert.deepEqual(Object.keys(v).slice(0, 7), ['ok', 'at', 'room', 'doing', 'holding', 'souls_near', 'here'], 'the situation first');
  assert.ok(v.here.length > 0 && v.here.length < 60 && v.here.every((t, i) => t === look.here[i]), 'the nearest things, whole, in order');
  assert.ok(v.cut.left.includes(`here: ${v.here.length} of 60`), JSON.stringify(v.cut.left));
  assert.ok(v.cut.left.includes('bodies') || v.cut.left.some((l) => l.startsWith('bodies:')), 'what was left out is named');
  assert.match(v.cut.get, /--chars 0/);
  assert.equal(v.update, undefined, "the client's additions go first when cut");
});

test('A1: an act --wait whose say is long keeps its outcome and the start of its words', () => {
  const act = { ok: false, sequence: 41, phase: 'refused', reason: 'reach.too-far', say: 'too far: '.padEnd(5000, 'x'), mail: [{ id: 'm1', text: 'hi' }] };
  const line = fitAnswer(act, 999);
  const v = JSON.parse(line);
  assert.ok(line.length <= 999);
  assert.deepEqual([v.ok, v.sequence, v.phase, v.reason], [false, 41, 'refused', 'reach.too-far']);
  assert.ok(v.say.startsWith('too far: ') && v.say.endsWith('…'));
  assert.ok(v.cut.left.includes('say: its start'));
});

// The daemon's `next` read (daemon/daemon.mjs): the queue's due items and the wakes delivered, then cut to the budget.
function daemonOf() {
  const queue = new NextQueue(), wakes = new Wakes('s_me');
  const ask = async (r) => {
    assert.equal(r.op, 'next');
    const lines = [...queue.hand(Date.now(), { start: r.start, via: 'next' }), ...wakes.deliver(Date.now(), { charge: false }).map((w) => wakeLine(w))];
    const fit = r.chars ? cutToFit(lines, r.chars, 's_me', { queue, wakes }) : { lines, left: null };
    return { ok: true, lines: fit.lines, ...(fit.left ? { left: fit.left } : {}) };
  };
  // A command of the turn (`ack`, `look`...): what was handed is taken.
  const turn = () => { queue.take(Date.now()); wakes.confirm(); };
  return { queue, wakes, ask, turn };
}
const run = async (d, chars) => {
  const printed = [];
  const code = await next([{ soul: 's_me', ask: d.ask }], (l) => printed.push(l), { now: true, chars });
  return { code, text: printed.length ? fitLines(printed, chars) : '' };
};
const idOf = (l) => l.item ?? l.wakeId;

test('A2: a long next fits 2,000 characters, the owner\'s message first; a second next hands exactly what was cut, none lost or doubled', async () => {
  const d = daemonOf();
  for (let i = 0; i < 10; i++) d.queue.add({ kind: 'called', from: `Soul ${i}`, words: `Wren, number ${i} here: ${'come and see the new hall by the river '.repeat(2)}`, whisper: false, untrusted: true }, i);
  d.queue.add({ kind: 'mail', id: 'm7', text: 'please meet Ada at the bandstand', at: '2026-12-05T16:00:00Z', serving: false, serve: 'act <act> --for m7, or ack m7 "<reply>" --close done|failed' }, 20);
  d.wakes.merge([{ rule: 'idle', why: 'idle 30 min', count: 1, at: 0, priority: 'events' }, { rule: 'arrives', why: 'Ada arrives', count: 1, at: 0, priority: 'people' }]);
  const all = [...d.queue.items.map((i) => i.id), ...d.wakes.queue.map((w) => w.wakeId)];

  const first = await run(d, HERMES);
  assert.equal(first.code, 0);
  assert.ok(first.text.length <= HERMES, `${first.text.length} characters`);
  const got1 = parsed(tail(first.text)), cut = got1.at(-1);
  assert.equal(got1[0].id, 'm7', "the owner's message first, whole");
  assert.equal(got1[0].text, 'please meet Ada at the bandstand');
  assert.equal(cut.kind, 'cut');
  const shown1 = got1.slice(0, -1).map(idOf), left1 = all.filter((id) => !shown1.includes(id));
  assert.ok(left1.length > 0, 'some items were cut');
  assert.equal(Object.values(cut.left).reduce((a, b) => a + b, 0), left1.length, 'the cut line counts each one left');
  d.turn(); // the agent answers: what it was shown is taken; what was cut was never handed

  const second = await run(d, HERMES);
  assert.equal(second.code, 0);
  const got2 = parsed(second.text);
  assert.equal(got2.at(-1).kind === 'cut', false, 'the rest fits');
  assert.deepEqual(got2.map(idOf).sort(), [...left1].sort(), 'exactly the items cut');
  assert.deepEqual(got2.filter((l) => l.item).map(idOf), left1.filter((id) => !id.startsWith('wake-')), 'the queue\'s, oldest first; then the wakes, in the budget\'s own order');
  d.turn();

  assert.deepEqual([...shown1, ...got2.map(idOf)].sort(), [...all].sort(), 'every item once: none lost, none doubled');
  assert.equal((await run(d, HERMES)).code, 3, 'nothing left');
});

test('A3: with no budget the daemon hands all, as before', async () => {
  const d = daemonOf();
  for (let i = 0; i < 10; i++) d.queue.add({ kind: 'called', from: `Soul ${i}`, words: 'x'.repeat(300), whisper: false, untrusted: true }, i);
  const r = await run(d, null);
  assert.equal(parsed(r.text).length, 10);
});

test('A1: one owner\'s message alone over the budget is handed, its text cut when printed; the item stays whole', () => {
  const mail = { v: 1, kind: 'mail', id: 'm9', text: 'a very long message '.repeat(200), soul: 's_me' };
  const picked = pickLines([mail], 1000, 's_me');
  assert.deepEqual([picked.kept.length, picked.cut.length], [1, 0], 'handed, never held back for ever');
  const text = fitLines([mail], 1000);
  assert.ok(text.length <= 1000, `${text.length}`);
  const [m] = parsed(text);
  assert.equal(m.id, 'm9');
  assert.ok(m.text.startsWith('a very long message') && m.cut.left.includes('text: its start'));
});

test('--chars: a number at least 500, 0 or off for none; anything else is refused', () => {
  assert.deepEqual(takeChars(['look', '--chars', '2000', '--soul', 's']), { argv: ['look', '--soul', 's'], chars: 2000 });
  assert.deepEqual(takeChars(['look']), { argv: ['look'], chars: undefined });
  assert.equal(charsOf('off'), 0);
  assert.equal(charsOf('0'), 0);
  assert.equal(charsOf('100'), null);
  assert.equal(charsOf('lots'), null);
});

const CLI = join(dirname(fileURLToPath(import.meta.url)), 'souls.mjs');
const dir = mkdtempSync(join(tmpdir(), 'souls-6181-'));
after(() => rmSync(dir, { recursive: true, force: true }));
const cli = (home, ...args) => {
  const r = spawnSync(process.execPath, [CLI, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home }, encoding: 'utf8' });
  return { code: r.status, v: JSON.parse(r.stdout.trim().split('\n').at(-1)) };
};

test('A2: the recipe sets the home\'s budget once (output --chars 2000); off removes it; the rest of config.json is kept', () => {
  const home = join(dir, 'a', '.souls');
  makeHome(home);
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { w: { url: 'https://world.test/' } } }));
  assert.equal(cli(home, 'output').v.chars, null);
  const set = cli(home, 'output', '--chars', '2000');
  assert.deepEqual([set.code, set.v.chars], [0, 2000]);
  assert.deepEqual(JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')), { worlds: { w: { url: 'https://world.test/' } }, output: { chars: 2000 } });
  assert.equal(cli(home, 'output', '--chars', '12').v.code, 'output-usage');
  assert.equal(cli(home, 'output', '--chars', 'off').v.chars, null);
  assert.deepEqual(JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')), { worlds: { w: { url: 'https://world.test/' } } });
  const wrong = cli(home, 'look', '--chars', 'many');
  assert.deepEqual([wrong.code, wrong.v.code], [1, 'chars-usage']);
});
