import test from 'node:test';
import assert from 'node:assert/strict';
import { WorldBroadcast, followWeight, STAGE_WAIT } from '../src/WorldBroadcast.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';
import { fakeStage, loaded } from './broadcast-stage-fake.ts';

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
