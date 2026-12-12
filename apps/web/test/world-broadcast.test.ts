import test from 'node:test';
import assert from 'node:assert/strict';
import { WorldBroadcast, followWeight, STAGE_WAIT } from '../src/WorldBroadcast.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';
import { fakeStage, loaded } from './broadcast-stage-fake.ts';
import { MIN_CUT } from '../src/WorldDirector.ts';

const scene = { bounds: [-22,-22,22,22] as [number,number,number,number], levels: [], surfaces: [], obstacles: [], links: [] };
const frame: Record<string, SampledEntity> = {
  a: { p: [0,0,0], yaw: 0, pitch: 0, roll: 0, activity: 'presenting', state: {} },
  b: { p: [3,0,0], yaw: Math.PI, pitch: 0, roll: 0, activity: 'listen', state: {} },
};
const records = { a: { kind: 'human' }, b: { kind: 'human' } } as Record<string, Entity>;
const eden = () => ({ soulEntity: () => null, eden: true, daylight: .8 });
const never = { load: () => new Promise<never>(() => {}) };

test('Broadcast films Souls with the planner and never mutates takes; a seek starts afresh', async () => {
  const loader = fakeStage(), camera = new WorldBroadcast(loader), before = JSON.stringify([frame,records,scene]);
  await loaded();
  const first = camera.sample(frame,records,scene,100,.05,16/9,0,1/60);
  assert.ok(first && 'planned' in first, 'the planner films the Soul');
  assert.ok(first.shot?.includes(':soul:'));
  for (let i=1; i<20; i++) assert.ok(camera.sample(frame,records,scene,100+i/3,.05,16/9,i/60,1/60)?.pose);
  assert.equal(JSON.stringify([frame,records,scene]),before);
  const rewind = camera.sample(frame,records,scene,80,.05,16/9,1,1/60);
  assert.deepEqual(rewind?.pose, first.pose, 'historical seek resets');
});

test('A2: with no planner loaded and Souls present, Broadcast shows a town view, then holds it; never null', () => {
  const camera = new WorldBroadcast(never); camera.hints = eden;
  const shots = Array.from({ length: 240 }, (_, i) => camera.sample(frame,records,scene,100+i/3,.05,16/9,i/60,1/60));
  assert.ok(shots.every(s => s?.pose), 'a view every frame');
  assert.match(shots[0]!.shot!, /^tour:/, 'with nothing on screen yet, the opening town view');
  assert.ok(shots.slice(1).some(s => s!.shot!.endsWith(':hold')), 'then the view on screen holds');
  for (let i = 1; i < shots.length; i++) if (shots[i]!.shot!.endsWith(':hold')) assert.deepEqual(shots[i]!.pose, shots[i - 1]!.pose, 'a hold is the pose already shown');
});

test('A2: a choice nothing films for STAGE_WAIT s is rejected, and the next is drawn', async () => {
  const loader = fakeStage({ answer: null, calls: 0 }), camera = new WorldBroadcast(loader); camera.hints = eden;
  await loaded();
  const picker = (camera as unknown as { picker: { reject(key: string, now: number): void } }).picker, rejected: [string, number][] = [];
  const reject = picker.reject.bind(picker); picker.reject = (key, now) => { rejected.push([key, now]); reject(key, now); };
  let key: string | undefined;
  for (let i = 0; i < 60 * (STAGE_WAIT + 1); i++) {
    const s = camera.sample(frame,records,scene,100+i/3,.05,16/9,i/60,1/60);
    assert.ok(s?.pose, `frame ${i}: a view`);
    key ??= (camera as unknown as { choice: { key: string } | null }).choice?.key;
  }
  assert.ok(loader.stage.calls > 0, 'the planner was asked');
  assert.ok(rejected.length >= 1, 'the choice was rejected');
  assert.equal(rejected[0][0], key);
  assert.ok(rejected[0][1] >= STAGE_WAIT && rejected[0][1] < STAGE_WAIT + .1, `after ${STAGE_WAIT} s (${rejected[0][1]})`);
});

test('#7069: a town view\'s own cut to its next move is on the one cut clock: the director cuts no sooner than MIN_CUT after it', async () => {
  // (nobody doing anything: the director shows town views, and the tour cuts to a new move every 14 s or so)
  const idle = { a: { ...frame.a, activity: 'idle' } }, camera = new WorldBroadcast(fakeStage()); camera.hints = eden;
  await loaded();
  // (the town views here show no Soul: #7964 would leave each after its establishing beat; this is the cut clock's test)
  (camera as unknown as { watchEmpty(): void }).watchEmpty = () => {};
  const inner = camera as unknown as { picker: { noteCut(now: number): void }; framing: { path: string; cut: boolean } | null; choice: { key: string } | null };
  const notes: number[] = [], noteCut = inner.picker.noteCut.bind(inner.picker); inner.picker.noteCut = now => { notes.push(now); noteCut(now); };
  const own: number[] = [], changes: number[] = [];
  let key: string | null = null;
  for (let i = 0; i < 1800; i++) {
    const t = i / 10; camera.sample(idle,{ a: records.a },scene,100+t*3,.05,16/9,t,1/10);
    const k = inner.choice?.key ?? null;
    if (inner.framing?.path === 'view' && inner.framing.cut && k === key) own.push(t);
    if (key !== null && k !== key) changes.push(t);
    key = k;
  }
  assert.ok(own.length >= 3, 'the tour cut on its own: ' + own.join());
  for (const t of own) assert.ok(notes.includes(t), `the view's cut at ${t} s is on the clock: ${notes.join()}`);
  for (const t of changes) { const before = Math.max(...own.filter(x => x < t)); assert.ok(!(t - before < MIN_CUT - 1e-9), `a change of view at ${t} s, ${(t - before).toFixed(1)} s after the view's own cut`); }
});

test('#7069: a choice the planner refuses just after cutting to it is held, not left, until MIN_CUT after that cut', async () => {
  // (the reel: a beat cut, then the planner answered `spent` and the director cut away 0.2 to 1.2 s later)
  const loader = fakeStage(), camera = new WorldBroadcast(loader); camera.hints = eden;
  await loaded();
  const inner = camera as unknown as { picker: { noteCut(now: number): void }; choice: { key: string; kind: string } | null };
  let cutAt = NaN, refusedAt = NaN, leftAt = NaN, key: string | null = null;
  const noteCut = inner.picker.noteCut.bind(inner.picker);
  inner.picker.noteCut = now => { if (Number.isNaN(cutAt) && inner.choice?.kind === 'subjects') { cutAt = now; key = inner.choice.key; } noteCut(now); };
  let last: unknown = null;
  for (let i = 0; i < 600 && Number.isNaN(leftAt); i++) {
    const t = i / 10;
    if (!Number.isNaN(cutAt) && Number.isNaN(refusedAt) && t >= cutAt + .5) { loader.stage.answer = 'reject'; refusedAt = t; }
    const s = camera.sample(frame,records,scene,100+t*3,.05,16/9,t,1/10);
    assert.ok(s?.pose, `${t} s: a view`);
    if (!Number.isNaN(refusedAt) && inner.choice?.key !== key) leftAt = t;
    else if (!Number.isNaN(refusedAt) && t > refusedAt) assert.deepEqual(s.pose, last, `${t} s: the refused choice holds the view on screen`);
    last = s.pose;
  }
  assert.ok(Number.isFinite(cutAt), 'the planner cut to a Soul');
  assert.ok(Number.isFinite(leftAt), 'the refused choice was left');
  assert.ok(leftAt - cutAt >= MIN_CUT - 1e-9, `left ${(leftAt - cutAt).toFixed(2)} s after the cut on screen`);
});

test('A3: the planner failing to load twice is reported once, and Broadcast goes on with views', async () => {
  const g = globalThis as unknown as { __soulsBroadcastLog?: { ev: string; key: string }[] };
  g.__soulsBroadcastLog = [];
  const warn = console.warn, warned: unknown[] = []; console.warn = (...a: unknown[]) => { warned.push(a); };
  let tries = 0;
  try {
    const camera = new WorldBroadcast({ load: async () => { tries++; throw new Error('chunk gone'); }, retryMs: 0 }); camera.hints = eden;
    for (let k = 0; k < 5; k++) await loaded();
    assert.equal(tries, 2, 'tried twice');
    assert.equal(g.__soulsBroadcastLog.filter(x => x.ev === 'stage-failed').length, 1, 'logged once');
    assert.equal(warned.length, 1, 'one console warning');
    for (let i = 0; i < 120; i++) assert.ok(camera.sample(frame,records,scene,100+i/3,.05,16/9,i/60,1/60)?.pose, `frame ${i}: a view`);
    assert.equal(g.__soulsBroadcastLog.filter(x => x.ev === 'stage-failed').length, 1, 'still once');
  } finally { console.warn = warn; }
});

test('Broadcast waits for real scene and actors; follow response is frame-rate independent', () => {
  const camera = new WorldBroadcast(never);
  assert.equal(camera.sample(frame,records,null,0,.05,1,0,1/60),null);
  assert.equal(camera.sample({},records,scene,0,.05,1,0,1/60),null);
  const response = (fps: number) => { let x=0; for(let i=0;i<fps;i++)x+=(1-x)*followWeight(1/fps); return x; };
  assert.ok(Math.abs(response(30)-response(120))<1e-12);
  assert.equal(followWeight(0),0);
});

test('#6506 A5: a rundown record is stamped with its frame\'s time, the clock cuts are decided on, whatever the frame\'s work took', async () => {
  const g = globalThis as unknown as { __soulsRundown?: { t0: number; t1: number }[] };
  g.__soulsRundown = [];
  const camera = new WorldBroadcast(fakeStage()); camera.hints = eden;
  await loaded();
  const real = Date.now; let wall = 1_000_000_000_000;
  Date.now = () => wall;
  try {
    for (let i = 0; i < 400; i++) { wall += 50 + (i % 7) * 9; camera.sample(frame,records,scene,100+i/3,.05,16/9,i/20,1/20); }
  } finally { Date.now = real; }
  const list = g.__soulsRundown!;
  assert.ok(list.length >= 1);
  // (frames 1/20 s apart on Broadcast's clock, the epoch's clock running unevenly faster: each record opens and closes
  // on a frame; stamped by the epoch's clock, the last frame was 3.6 s later than 19.95 s on)
  for (const r of list) for (const t of [r.t0, r.t1]) { const f = (t - list[0].t0) * 20; assert.ok(Math.abs(f - Math.round(f)) < 1e-6, `${t - list[0].t0} s is a whole number of frames`); }
  assert.ok(Math.abs(list.at(-1)!.t1 - list[0].t0 - 399 / 20) < 1e-6, `the last frame ${list.at(-1)!.t1 - list[0].t0} s on`);
});
