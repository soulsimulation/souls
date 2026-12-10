import assert from 'node:assert/strict';
import { test } from 'node:test';
import { WorldDirector, HOLD_LIMIT, MIN_CUT, RETURN, type DirectorInput, type DirectorChoice, type Landmark } from '../src/WorldDirector.ts';
import { stories, type Story, type StoryActivity } from '../src/camera/broadcast-interest.ts';

// #7667, #7704: while Souls together (tier 1) are live on screen, neither the ride's share of the air, a scheduled town
// view (#6511) nor the floor's turn-away (#6506) cuts in: each waits for their end or HOLD_LIMIT, then has its turn. Before, both cut in about 6 s into a live
// event and the camera came back to the same Souls (an early return).
const L: Landmark[] = [{ id: 'commons', label: 'Commons', p: [35, 20, 35], target: [8, 1, 0] }, { id: 'market', label: 'Market', p: [83, 12, 42], target: [70, 1, 29] }, { id: 'farm', label: 'Farm', p: [-40, 15, 10], target: [-30, 1, 0] }];
const body = (id: string, x: number, z: number, activity = 'idle') => ({ id, p: [x, 0, z], activity });
/** Pairs doing something together in turn, 40 s each, a new one every 30 s (so one is nearly always live). */
const EVENTS = Array.from({ length: 14 }, (_, i) => ({ id: `e${i}`, from: i * 30, to: i * 30 + 40, members: [['a', 'b'], ['c', 'd'], ['e', 'f']][i % 3] }));
const at: Record<string, [number, number]> = { a: [70, 30], b: [71, 30], c: [-30, 0], d: [-29, 1], e: [10, 60], f: [11, 61] };
type Scene = (t: number) => { input: Omit<DirectorInput, 'stories'>; activities: StoryActivity[] };
function scene(ride: boolean): Scene {
  return (t) => {
    const on = EVENTS.filter((e) => e.from <= t && t < e.to), busy = new Set(on.flatMap((e) => e.members));
    const bodies: DirectorInput['bodies'] = Object.entries(at).map(([id, [x, z]]) => body(id, x, z, busy.has(id) ? 'dance' : 'idle'));
    if (ride) bodies.push({ ...body('r', 10 * Math.cos(t / 30), 10 * Math.sin(t / 30), 'ride'), riding: true });
    return { input: { bodies, speaking: new Map(), now: t, landmarks: L }, activities: on.map((e) => ({ id: e.id, started: true, members: e.members.map((m) => ({ body: m })) })) };
  };
}
function film(d: WorldDirector, s: Scene, to: number) {
  let before: Story[] | null = null; const out: { t: number; c: DirectorChoice | null }[] = [];
  for (let t = 0; t < to; t += 0.25) {
    const { input, activities } = s(t);
    before = stories({ activities, bodies: input.bodies, speaking: input.speaking, now: t, before });
    out.push({ t, c: d.choose({ ...input, stories: before }) });
  }
  return out;
}
const souls = (c: DirectorChoice | null) => (c?.kind === 'subjects' ? c.members : []);
/** Each cut while their event was still on and they had been on screen under HOLD_LIMIT,
 *  after which the camera came back to them (a return of the same Souls, as the reel's scorer counts one). */
function cutsIn(shot: { t: number; c: DirectorChoice | null }[], into: (c: DirectorChoice) => boolean) {
  const bad: string[] = []; let since = 0;
  for (let i = 1; i < shot.length; i++) {
    const was = shot[i - 1].c, now = shot[i].c;
    if (was?.key !== now?.key) {
      const event = was?.kind === 'subjects' && was.tier === 1 ? EVENTS.find((e) => was.key === `activity:${e.id}`) : undefined;
      const next = shot.slice(i).find((x) => x.c?.key !== now?.key)?.c ?? null;
      if (now && into(now) && event && shot[i].t < event.to && shot[i].t - since < HOLD_LIMIT && souls(next).join() === souls(was).join()) bad.push(`${now.key}@${shot[i].t} into ${was!.key} (on ${shot[i].t - since} s), back to ${next!.key}`);
      since = shot[i].t;
    }
  }
  return bad;
}

test('#7667: a scheduled town view does not cut into Souls together live on screen before HOLD_LIMIT; it waits, then has its turn', () => {
  for (const seed of [1, 5, 9]) {
    const shot = film(new WorldDirector(seed, { cast: true, stories: true }), scene(false), 400).filter((x) => x.t >= 10);
    assert.deepEqual(cutsIn(shot, (c) => c.kind === 'landmark'), [], `seed ${seed}`);
    assert.ok(shot.some((x) => x.c?.kind === 'landmark'), `seed ${seed}: views still have their turn`);
  }
});

test('#7667: the ride does not cut into Souls together live on screen before HOLD_LIMIT; it waits, then has its turn', () => {
  for (const seed of [1, 5, 9]) {
    const shot = film(new WorldDirector(seed, { cast: true, stories: true }), scene(true), 400).filter((x) => x.t >= 10);
    assert.deepEqual(cutsIn(shot, (c) => c.kind === 'subjects' && c.focus === 'r'), [], `seed ${seed}`);
    assert.ok(shot.some((x) => x.c?.kind === 'subjects' && x.c.focus === 'r'), `seed ${seed}: the ride still has its turn`);
  }
});

test('#7704: the floor\'s turn-away does not cut into Souls together live on screen before HOLD_LIMIT; it waits, then turns away', () => {
  for (const seed of [1, 5, 9]) {
    const shot = film(new WorldDirector(seed, { cast: true, stories: true }), scene(false), 400).filter((x) => x.t >= 10);
    // (a lone Soul: only the floor's turn away from Souls together leads there in this scene)
    assert.deepEqual(cutsIn(shot, (c) => c.kind === 'subjects' && c.key.startsWith('soul:')), [], `seed ${seed}`);
    assert.ok(shot.some((x) => x.c?.kind === 'subjects' && x.c.key.startsWith('soul:')), `seed ${seed}: the floor still turns away`);
  }
});

test('#7719: a new key over the same Souls (an activity that becomes a dance) does not restart their time on screen: the turn away comes at HOLD_LIMIT from when they took it', () => {
  // a and b take something up together for 40 s of every minute, and dance from its 20th second: the director's key for
  // them changes from the activity to the dance while the same two Souls stay on screen
  const L2: Landmark[] = L;
  for (const seed of [1, 2, 3]) {
    const d = new WorldDirector(seed, { cast: true, stories: true });
    let before: Story[] | null = null; const shot: { t: number; c: DirectorChoice | null }[] = [];
    for (let t = 0; t < 200; t += 0.25) {
      const dance = t % 60 >= 20;
      const input = { bodies: [body('a', 0, 0, dance ? 'dance' : 'idle'), body('b', 1, 0, dance ? 'dance' : 'idle'), body('r', 40, -5, 'read'), body('p', 30, 40, 'paint'), body('w', 10 + t * 0.5, -20, 'walk')], speaking: new Map(), now: t, landmarks: L2 };
      before = stories({ activities: t % 60 < 40 ? [{ id: 'x' + Math.floor(t / 60), started: true, members: [{ body: 'a' }, { body: 'b' }] }] : [], bodies: input.bodies, speaking: input.speaking, now: t, before });
      shot.push({ t, c: d.choose({ ...input, stories: before }) });
    }
    // runs of shots of a and b, whatever their key; each is left by HOLD_LIMIT (and the cut's MIN_CUT) at the latest
    const runs: string[] = []; let from: number | null = null;
    for (const x of shot) {
      const ab = x.c?.kind === 'subjects' && x.c.members.some((id) => id === 'a' || id === 'b');
      if (ab && from === null) from = x.t;
      if (!ab && from !== null) { runs.push(`${from}-${x.t}`); from = null; }
    }
    const long = runs.filter((r) => { const [a, b] = r.split('-').map(Number); return b - a > HOLD_LIMIT + MIN_CUT + 0.5; });
    assert.deepEqual(long, [], `seed ${seed}: ${runs.join(' ')}`);
  }
});

/** #7724: a scene filmed as the page does: each shot is remembered, with its Souls, when the next one begins. */
function filmed(seed: number, scene: (t: number) => { dance: boolean; acts: StoryActivity[] }, to: number) {
  const d = new WorldDirector(seed, { cast: true, stories: true });
  let before: Story[] | null = null, on: { key: string; souls: string[]; t0: number } | null = null;
  const shots: { key: string; souls: string[]; t0: number; t1: number }[] = [];
  for (let t = 0; t < to; t += 0.25) {
    const { dance, acts } = scene(t);
    const input = { bodies: [body('a', 0, 0, dance ? 'dance' : 'idle'), body('b', 1, 0, dance ? 'dance' : 'idle'), body('r', 40, -5, 'read'), body('p', 30, 40, 'paint'), body('w', 10 + t * 0.5, -20, 'walk')], speaking: new Map(), now: t, landmarks: L };
    before = stories({ activities: acts, bodies: input.bodies, speaking: input.speaking, now: t, before });
    const c = d.choose({ ...input, stories: before }), key = c?.key ?? 'none';
    if (on?.key !== key) {
      if (on) { shots.push({ ...on, t1: t }); d.remember({ key: on.key, souls: on.souls, t0: on.t0, t1: t, scale: on.key.startsWith('landmark:') ? 'A' : 'M', move: 'still', view: null, place: null, tier: null }); }
      on = { key, souls: c?.kind === 'subjects' ? [...c.members] : [], t0: t };
    }
  }
  if (on) shots.push({ ...on, t1: to });
  return shots;
}
const ab = (x: { souls: string[] }) => x.souls.includes('a') || x.souls.includes('b');

test('#7724: Souls just shown and left do not come back as a new key over the same event before bound 1; a new activity of theirs brings them back', () => {
  for (const seed of [1, 2, 3]) {
    // one activity of a and b all along, that turns into a dance at 40 s: the dance is the same event, not a new one
    const same = filmed(seed, (t) => ({ dance: t >= 40, acts: [{ id: 'x', started: true, members: [{ body: 'a' }, { body: 'b' }] }] }), 240);
    const backs: string[] = [];
    for (let i = 1; i < same.length; i++) if (ab(same[i]) && !ab(same[i - 1])) {
      const left = same.slice(0, i).findLast(ab);
      if (left && same[i].t0 - left.t1 < RETURN - 1e-9) backs.push(`${same[i].key}@${same[i].t0} (left ${left.t1})`);
    }
    assert.deepEqual(backs, [], `seed ${seed}: ${same.map((x) => `${x.key}@${x.t0}`).join(' ')}`);
    // their first activity ends at 50 s and they begin another at 90 s: a new event, shown though they were left lately
    const fresh = filmed(seed, (t) => ({ dance: false, acts: t < 50 ? [{ id: 'x', started: true, members: [{ body: 'a' }, { body: 'b' }] }] : t >= 90 ? [{ id: 'y', started: true, members: [{ body: 'a' }, { body: 'b' }] }] : [] }), 140);
    const y = fresh.find((x) => x.key === 'activity:y'), last = fresh.filter((x) => ab(x) && x.t1 <= 90).at(-1);
    assert.ok(y && last && y.t0 - last.t1 < RETURN, `seed ${seed}: the new activity is shown: ${fresh.map((x) => `${x.key}@${x.t0}`).join(' ')}`);
  }
});
