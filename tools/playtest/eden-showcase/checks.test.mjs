// #6217: the showcase's use check (A3) and where check (A2), their pure parts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { placedKinds, verdicts } from './use-check.mjs';
import { accepted, grade, right, sample } from './where-check.mjs';

const plan = (area, ops) => ({ area, batch: { ops } });
const place = (name, kind, title) => ({ op: 'place', name, kind, title });

test('A3: a placed kind passes when find names one and an act of it is done; else it is listed with why', () => {
  const placed = placedKinds([plan('cafe', [place('showcase-cafe-mug', 'test:mug', 'Mug'), place('showcase-cafe-lamp', 'test:lamp', 'Lamp'), { op: 'move', node: 'x' }]),
    plan('library', [place('showcase-library-rug', 'test:rug', 'Rug'), place('showcase-library-ghost', 'test:ghost', 'Ghost')])]);
  assert.deepEqual([...placed.keys()], ['test:mug', 'test:lamp', 'test:rug', 'test:ghost']);
  const catalog = [{ kind: 'test:mug', offers: ['walk', 'take'] }, { kind: 'test:lamp', offers: ['walk', 'switch_on'] }, { kind: 'test:rug', offers: ['walk'] }];
  const rows = [{ kind: 'test:mug', act: 'take', result: 'done', preferred: true },
    { kind: 'test:lamp', act: 'switch_on', result: 'refused', code: 'out-of-reach', notes: ['find "lamp" names no test:lamp'] }];
  const v = Object.fromEntries(verdicts(placed, rows, catalog).map((x) => [x.kind, x]));
  assert.equal(v['test:mug'].verdict, 'pass'); assert.equal(v['test:mug'].own, true);
  assert.deepEqual([v['test:lamp'].verdict, v['test:lamp'].found, v['test:lamp'].why], ['fail', false, 'switch_on: out-of-reach']);
  assert.equal(v['test:rug'].verdict, 'no act');
  assert.deepEqual([v['test:ghost'].verdict, v['test:ghost'].why], ['fail', 'not in the catalog']);
});

test('A2: twenty things across the areas in turn, none whose title another placed thing has', () => {
  const plans = ['a', 'b', 'c'].map((area) => plan(area, Array.from({ length: 10 }, (_, i) => place(`showcase-${area}-${i}`, 'test:x', `${area} thing ${i}`))));
  plans[0].batch.ops.push(place('showcase-a-dup1', 'test:x', 'Twin'), place('showcase-a-dup2', 'test:x', 'twin'));
  const s = sample(plans);
  assert.equal(s.length, 20);
  assert.deepEqual(s.slice(0, 3).map((t) => t.area), ['a', 'b', 'c']);
  assert.ok(!s.some((t) => /twin/i.test(t.title)));
  assert.equal(new Set(s.map((t) => t.name)).size, 20);
});

test('A2: an answer is right when it names one of the thing\'s places, by its name or another name, as whole words', () => {
  const places = [{ name: 'Music Room', other: ['the band room'] }, { name: 'Eden Village Hall' }];
  assert.ok(right('It is in the music room, by the window.', places));
  assert.ok(right("in the Band Room", places));
  assert.ok(right('Eden Village Hall, ground floor', places));
  assert.ok(!right('the musical shop', places));
  assert.ok(!right(null, places));
  const g = grade({ things: [{ title: 'Piano', places: [{ name: 'Music Room', outer: true }] }, { title: 'Drum', places: [{ name: 'Barn', outer: true }] }] }, { Piano: 'music room', Drum: 'the cafe' });
  assert.deepEqual([g.right, g.of, g.pass], [1, 2, false]);
});

test('A2: the outer place is always accepted, a room only when every room of that name in the key is in one building', () => {
  const t = (title, outer, inner) => ({ title, places: [{ name: outer, outer: true }, { name: inner, outer: false, inner: outer }] });
  const ok = accepted([t('Timer', 'Eden Café', 'Cafe'), t('Board', 'Eden Café', 'Cafe'), t('Hearth', 'Workshop 3', 'Barn'), t('Press', 'Village Barn', 'Barn')]);
  assert.deepEqual(ok.map((p) => p.map((x) => x.name)), [['Eden Café', 'Cafe'], ['Eden Café', 'Cafe'], ['Workshop 3'], ['Village Barn']]);
});

test('A3: a kind with no act of its own passes through a kind placed in it or one whose forms name it', async () => {
  const { usedThrough } = await import('./use-check.mjs');
  const placed = placedKinds([plan('library', [place('showcase-library-book', 'test:book', 'Book'), { ...place('showcase-library-line-1', 'test:line', 'Line'), in: 'showcase-library-book' }]),
    plan('garden', [place('showcase-garden-rabbit', 'test:rabbit', 'Rabbit'), place('showcase-garden-feed', 'test:feed', 'Feed'), place('showcase-garden-stone', 'test:stone', 'Stone')])]);
  const entries = new Map([['test:feed', { forms: { feed: { takes: { rabbit: { select: { kind: 'test:rabbit' } } } } } }]]);
  const through = usedThrough(placed, entries);
  assert.deepEqual(Object.fromEntries(through), { 'test:book': ['test:line'], 'test:rabbit': ['test:feed'] });
  const catalog = ['book', 'line', 'rabbit', 'feed', 'stone'].map((k) => ({ kind: `test:${k}`, offers: ['line', 'feed'].includes(k) ? ['walk', 'go'] : ['walk'] }));
  const rows = [{ kind: 'test:line', act: 'go', result: 'done' }, { kind: 'test:feed', act: 'go', result: 'refused', code: 'no_free_hand' }];
  const v = Object.fromEntries(verdicts(placed, rows, catalog, through).map((x) => [x.kind, x]));
  assert.deepEqual([v['test:book'].verdict, v['test:book'].why], ['pass', 'used through test:line: go done']);
  assert.deepEqual([v['test:rabbit'].verdict, v['test:stone'].verdict], ['no act', 'no act']);
});

test('#8541: a form listed no-reach after the plans and not before is a fault, named with the plan to blame', async () => {
  const { blame, line, newUses } = await import('./reach-check.mjs');
  const fact = (uses) => ({ format: 'souls-no-reach/1', body: 'standard', uses });
  const use = (thing, form, why = 'not-reached') => ({ thing, form, point: 'stand', why });
  const before = fact([use('w-1', 'open')]), after = fact([use('w-1', 'open'), use('w-5', 'strike'), use('w-7', 'nudge', 'no-place-to-stand')]);
  const fresh = newUses(before, after);
  assert.deepEqual(fresh.map((u) => `${u.thing} ${u.form}`), ['w-5 strike', 'w-7 nudge']);
  const nodes = [{ id: 'w-2', name: 'int-music-room' }, { id: 'w-3', name: 'Hall', parent: 'w-2' }, { id: 'w-4', name: 'Harp table', parent: 'w-3' },
    { id: 'w-5', name: 'Glass harp', parent: 'w-4' }, { id: 'w-6', name: 'int-cafe' }, { id: 'w-7', name: 'cafe-picture', parent: 'w-6' }];
  const plans = [plan('music', [{ op: 'place', name: 'showcase-music-harp-table', title: 'Harp table', kind: 'test:table', in: 'int-music-room/Hall' },
    { op: 'place', name: 'showcase-music-harp', title: 'Glass harp', kind: 'test:harp', in: 'showcase-music-harp-table' }]),
  plan('cafe', [{ op: 'place', name: 'showcase-cafe-board', title: 'Board', kind: 'test:board', in: 'int-cafe/Cafe' }])].map((p) => ({ ...p, folder: `eden-2026-showcase-${p.area}-20261205` }));
  const f = blame(fresh, nodes, plans);
  assert.deepEqual(f.map((x) => [x.name, x.plans, x.placed]), [['cafe-picture', ['eden-2026-showcase-cafe-20261205'], false], ['Glass harp', ['eden-2026-showcase-music-20261205'], true]]);
  assert.match(line(f[1]), /^eden-2026-showcase-music-20261205: Glass harp strike walks to stand: not-reached$/);
  assert.throws(() => newUses({ format: 'other' }, after), /souls-no-reach\/1/);
});

test('A3: a sweep asked to run with plans stops, with why, when a plan does not apply (#8722)', async () => {
  const { applying, plansNotApplied } = await import('./use-check.mjs');
  const plans = [{ folder: 'cafe', file: 'cafe.json' }, { folder: 'library', file: 'library.json' }];
  const quit = [];
  const god = async (w) => (w === 'describe' ? { nodes: [{ id: 1 }] } : { ok: true });
  god.quit = async () => { quit.push(true); };
  const asked = [];
  const pair = async (o) => { asked.push(o); return god; };
  const ctx = { world: { dir: 'w' }, dir: 'd', log: () => {}, env: { V2_REPLICA_PKG: 'built/pkg' } };
  // the creator's client did not start: no plan applies, and the sweep stops instead of going on without them
  const none = applying(plans, { pair, apply: async () => ({ ok: false, code: 'daemon-not-started' }) });
  await assert.rejects(none(ctx), /a sweep with plans stopped: 2 of 2 plans not applied: cafe: daemon-not-started; library: daemon-not-started/);
  assert.equal(quit.length, 1, 'the creator is stopped');
  // one plan of two missing is not the asked measurement either
  await assert.rejects(applying(plans, { pair, apply: async (_g, f) => (f === 'cafe.json' ? { ok: true } : { ok: false, code: 'edit.refused' }) })(ctx), /1 of 2 plans not applied: library: edit\.refused/);
  // refused ops with no code of the answer's own: its counts are the reason (a plan applied before the one it needs)
  await assert.rejects(applying(plans, { pair, apply: async () => ({ ok: false, counts: { refused: 2, unresolved: 2 } }) })(ctx), /cafe: refused 2, unresolved 2; library: refused 2, unresolved 2/);
  // every plan applied: the sweep goes on, the creator's client given the engine build's replica package
  const all = await applying(plans, { pair, apply: async () => ({ ok: true, counts: { placed: 1 } }) })(ctx);
  assert.deepEqual(all.plans.map((p) => p.ok), [true, true]);
  assert.equal(asked.at(-1).pkg, 'built/pkg');
  assert.equal(plansNotApplied(all.plans), null);
});
