import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { checkPhaseOne, kindBounds, phaseOne, PHASE_ONE_CEILING } from './vite.config.ts';

// #8653: 145 kinds declare the one point a hand holds them by; the page's copy dropped it, so a hand went to a thing's foot
// and the thing was drawn its grip's height inside the table it was taken from or put on.
test('#8653: a kind\'s grip goes with its looks, with where a body stands, and no other point does', async () => {
  const plugin = kindBounds(), emitted = new Map<string, string>(), read: string[] = [];
  const context = { addWatchFile(f: string) { read.push(f); }, emitFile(a: { name: string; source: string }) { emitted.set(a.name, a.source); return a.name; } };
  (plugin.configResolved as (c: { command: string }) => void)({ command: 'build' });
  (plugin.transform as (this: typeof context, code: string, id: string) => unknown).call(context, '', '/src/v2-engine/source/kind-bounds.ts');
  type Points = Record<string, { role?: string }>;
  const looks = JSON.parse(emitted.get('kind-looks.json')!) as Record<string, { points?: Points }>;
  const kept = (p: Points | undefined) => Object.fromEntries(Object.entries(p ?? {}).filter(([, x]) => x.role === 'grip' || x.role === 'stand'));
  let grips = 0;
  for (const f of read) { const e = JSON.parse(readFileSync(f, 'utf8')) as { kind: string; points?: Points }; if (!looks[e.kind]) continue;
    assert.deepEqual(looks[e.kind].points ?? {}, kept(e.points), e.kind); grips += Object.values(e.points ?? {}).filter((x) => x.role === 'grip').length; }
  assert.ok(grips > 100, `${grips} grips`);
});

test('physical entries with roles retain their shape, state and declared slot posture; activities stay object-free', async () => {
  const plugin = kindBounds(), emitted = new Map<string, string>();
  const context = { addWatchFile() {}, emitFile(a: { name: string; source: string }) { emitted.set(a.name, a.source); return a.name; } };
  const resolved = plugin.configResolved as (c: {command: string}) => void;
  resolved({command: 'build'});
  const transform = plugin.transform as (this: typeof context, code: string, id: string) => {code: string};
  const out = transform.call(context, '', '/src/v2-engine/source/kind-bounds.ts').code;
  const table = (name: string) => JSON.parse(out.match(new RegExp(`export const ${name} = (.*);`))![1]);
  assert.deepEqual(table('KIND_BOUNDS')['eden:hall_lecture'], [1600, 1200, 1600]);
  assert.deepEqual(table('KIND_BOUNDS')['eden:screen_lecture'], [4200, 3400, 7000], '#5766: the screen lecture, its screen 3.2 m behind');
  assert.equal(table('KIND_BOUNDS')['eden:lecture'], undefined, 'a logical lecture has no physical bounds');
  assert.deepEqual(table('KIND_SLOTS')['eden:hall_lecture'], [{row: [1, 0, 0, -520, 0, 1], posture: 'stand'}]);
  assert.equal(table('KIND_SLOTS')['eden:chair'][0].posture, 'sit');
  const looks = JSON.parse(emitted.get('kind-looks.json')!);
  // #5508: what says a kind is a building plan goes with its size and its looks, and no other kind's places do
  const plans = table('KIND_PLANS'), KINDS = ['mars:deck_bay', 'mars:deck_row_2', 'mars:deck_row_3', 'mars:rack_bay', 'mars:shade_site'];
  assert.deepEqual(Object.keys(plans).sort(), KINDS);
  assert.deepEqual(plans['mars:shade_site'], {bent_a: {}, bent_b: {}, rail_l: {joins: [{to: 'bent_a'}, {to: 'bent_b'}]}});
  assert.deepEqual(Object.keys(looks).filter(k => looks[k].slots).sort(), KINDS);
  for (const k of KINDS) assert.deepEqual(looks[k].slots, plans[k]);
  assert.ok(looks['eden:hall_lecture'].looks.shape.shapes.length);
  assert.equal(looks['eden:lecture'], undefined);
  assert.equal(JSON.parse(emitted.get('kind-state.json')!)['eden:hall_lecture'].phase[0], 28);
});

test('#6514: the first phase is the early entry and its static imports; past the ceiling the build fails naming the largest modules', () => {
  const chunk = (fileName: string, bytes: number, imports: string[], modules: Record<string, number>) =>
    ({ fileName, name: fileName.replace(/-.*/, ''), code: 'x'.repeat(bytes), imports, modules: Object.fromEntries(Object.entries(modules).map(([id, n]) => [id, { renderedLength: n }])) });
  const chunks = [
    chunk('early-a.js', 100, ['vendor-b.js', 'layer-c.js'], { '/src/early-entry.ts': 120 }),
    chunk('vendor-b.js', 5_000, [], { '/node_modules/three/build/three.core.js': 4_000, '/node_modules/zod/index.js': 2_000 }),
    chunk('layer-c.js', 900, ['vendor-b.js'], { '/src/WorldEntityLayer.ts': 1_500 }),
    chunk('main-d.js', 70_000, ['vendor-b.js'], { '/src/Shell.tsx': 90_000 }),   // phase two: not counted
  ];
  const p = phaseOne(chunks, 'early-a.js');
  assert.deepEqual(p.files.map((f) => f.file), ['early-a.js', 'vendor-b.js', 'layer-c.js']);
  assert.equal(p.total, 6_000, 'the total is the sum of the first phase files raw bytes');
  assert.deepEqual(p.modules.map((m) => m.id.split('/').pop()), ['three.core.js', 'index.js', 'WorldEntityLayer.ts', 'early-entry.ts']);
  assert.doesNotThrow(() => checkPhaseOne(p, 6_000));
  assert.throws(() => checkPhaseOne(p, 5_999), (e: Error) => /6000 raw bytes, over the ceiling of 5999/.test(e.message) && /three\/build\/three\.core\.js 4000 \(vendor-b\.js\); node_modules\/zod\/index\.js 2000/.test(e.message));
  assert.ok(PHASE_ONE_CEILING % 51_200 === 0, 'the ceiling is a whole number of 50 KB');
});
