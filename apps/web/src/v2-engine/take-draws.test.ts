// #6486: the page draws a move from its drawing file (content/draws/<move>.json, `draws.generated.ts`): a pose the page
// has by id, or keys played by interpolation. No page code names a move; these run over every move and drawing file.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { libraryPick } from '../../../../mars/viewer/app/engine-view/clip-library.ts';
import { ACTIVITY_OVERLAYS, CYCLES, FACE_DOWN, LYING, POSE_IDS, RETURNS, activityFrame, type KeyedDrawing } from '../../../../mars/viewer/app/engine-view/activity-poses.ts';
import { drawsOf, moduleOf } from '../../../../tools/entry/draws.mjs';
import { DRAWS } from './draws.generated.ts';
import { recordedHeldSet } from '../../../../mars/viewer/app/engine-view/held-entry.ts';
import { GESTURES, LOOP_HOLD, LOOPS, SEATED_GESTURES, gestureFrom, gestureOf, juggleFrom } from './take-gestures.ts';
import { chunkOf, TICK_US, type Body } from './takes.ts';

const FROM = 2000, t0 = FROM * TICK_US, frame = { rulesVersion: 'test/1', datetime: null };
const dir = (p: string) => new URL(`../../../../${p}`, import.meta.url);
const files = (p: string) => readdirSync(dir(p)).filter((f) => f.endsWith('.json')).map((f) => f.slice(0, -5)).sort();
const moves = files('content/moves'), drawings = files('content/draws');

test('every drawing file is a move\'s, validates, and the generated module is what the files give', async () => {
  const { draws, refused } = await drawsOf();
  assert.deepEqual(refused, []);
  for (const name of drawings) assert.ok(moves.includes(name), `${name} is a move`);
  assert.deepEqual(Object.keys(DRAWS).sort(), drawings, 'one row a drawing file');
  assert.equal(readFileSync(dir('apps/web/src/v2-engine/draws.generated.ts'), 'utf8'), moduleOf(draws), 'run node tools/entry/draws.mjs');
});

test('every move draws its drawing, and a move with none draws nothing: the page names no move', () => {
  const known = new Set([...ACTIVITY_OVERLAYS, ...CYCLES, ...LYING, ...FACE_DOWN]);
  for (const move of moves) {
    const d = DRAWS[move], activity = gestureOf(`eden:${move}@1`);
    // a hold is drawn with the member it reaches; a toss (#5064) from the held thing and the clock: neither is a pose
    if (!d || d.hold || d.toss) { assert.equal(activity, null, `${move} plays no pose`); if (d?.toss) assert.ok(juggleFrom({ name: `eden:${move}@1`, start: 1, ends: [2, 3], target: 'set' })?.juggle, `${move} tosses the held thing`); continue; }
    assert.equal(activity, d.activity, move);
    assert.equal(d.activity, d.pose ?? (d.clip ? `clip:${move}` : `keys:${move}`), `${move}: a keyed or clip-drawn move has its own id space`);
    assert.ok(known.has(activity!), `${move}'s ${activity} is drawn`);
    if (d.pose) assert.ok(POSE_IDS.has(d.pose), `${move}'s pose ${d.pose} is the page's`);
    assert.ok(activityFrame(activity!, 'idle', 1, 'a', { since: 0.5 }), `${move} gives a frame`);
    assert.equal(SEATED_GESTURES.has(activity!), d.seated_ok, `${move} over a seat`);
    assert.equal(LOOPS.has(activity!), d.loop, `${move} loops`);
  }
  assert.equal(Object.keys(GESTURES).length, Object.values(DRAWS).filter((d) => !d.hold && !d.toss).length);
});

// #8129: a move the page does not draw is not an action. Every move has a drawing file, but those drawn on a path of
// their own, which this list names.
const OWN_PATH: Readonly<Record<string, string>> = { consume: 'held-entry.ts: the held thing to the mouth, from the world\'s consume record' };
test('every move in content/moves is drawn: a drawing file, or its own path', () => {
  const undrawn = moves.filter((m) => !DRAWS[m] && !(m in OWN_PATH));
  assert.deepEqual(undrawn, [], `moves the page does not draw: ${undrawn.join(', ')}`);
  for (const m of Object.keys(OWN_PATH)) { assert.ok(moves.includes(m), `${m} is a move`); assert.ok(!DRAWS[m], `${m} is drawn on its own path, not by a drawing file`); }
});

// A drawing made of keys that loops: one hand from rest up to the head and back, over a 2 s move.
const UP: KeyedDrawing = { us: 2_000_000, loop: true, keys: [
  { at_permille: 0, hands: [null, [60, 20, -600]] },
  { at_permille: 500, hands: [null, [300, -40, 220]], look_mrad: -100 },
  { at_permille: 1000, hands: [null, [60, 20, -600]] },
] };

test('keys are played by interpolation, in metres and radians, and a looped drawing repeats over its move\'s length', () => {
  const at = (since: number, d = UP) => activityFrame('anything', 'idle', 0, 'a', { since, keys: d })!;
  assert.deepEqual(at(0).hands, [null, [0.06, 0.02, -0.6]]);
  assert.deepEqual(at(1).hands, [null, [0.3, -0.04, 0.22]]);
  assert.equal(at(1).look, -0.1);
  const mid = at(0.5).hands![1]!;
  assert.ok(mid[2] > -0.6 && mid[2] < 0.22, `on the way up: ${mid}`);
  const near = (a: readonly number[], b: readonly number[]) => a.every((v, i) => Math.abs(v - b[i]) < 1e-9);
  for (const s of [0.3, 1, 1.7]) assert.ok(near(at(s + 2 * 7).hands![1]!, at(s).hands![1]!), `the loop at ${s} s and seven cycles on`);
  const once = { ...UP, loop: false };
  assert.deepEqual(at(9, once).hands, at(2, once).hands, 'a drawing that does not loop holds its last key');
});

test('a move whose drawing loops is drawn for as long as its record runs, and on to the next cycle; one that does not, to its end', () => {
  const drawnFor = (move: string) => {
    const g = gestureFrom({ name: `eden:${move}@1`, start: t0, ends: [t0 + 400_000, t0 + 30_000_000] })!;
    const body: Body = { entity: 'v2_l', soul: 's-l', name: 'Lo', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures: [g] };
    // a take chunk is a second of world time: each time is read from the chunk that holds it
    return (s: number) => sampleTake(chunkOf([body], FROM + Math.floor(s * 20), frame).take as unknown as Take, s % 0.05).entities.v2_l.activity;
  };
  const looped = Object.entries(DRAWS).filter(([, d]) => d.loop && !d.hold), once = Object.entries(DRAWS).filter(([, d]) => !d.loop && !d.hold && !d.toss && !RETURNS.has(d.activity!));
  assert.ok(looped.length && once.length);
  for (const [move, d] of [...looped, ...once]) {
    const at = drawnFor(move);
    for (const s of [0.5, 10, 29]) assert.equal(at(s), d.activity, `${move} at ${s} s`);
    assert.equal(at(30 + LOOP_HOLD / 2e6), d.loop ? d.activity : 'idle', `${move} just past its record's end`);
  }
});

test('#8128: a move drawn by a clip plays that clip as a library pick, in its own body only, from data alone', () => {
  const clipped = Object.entries(DRAWS).filter(([, d]) => d.clip);
  assert.ok(clipped.length >= 2, 'two moves are drawn by clips');
  const ctx = { base: 'idle', seated: false, ground: false, speaking: false, speed: 0 };
  for (const [move, d] of clipped) {
    const activity = gestureOf(`eden:${move}@1`)!, c = d.clip!;
    assert.equal(activity, `clip:${move}`);
    const pick = libraryPick({ ...ctx, activity, ...(c.body === 'seat' ? { base: 'sit', seated: true } : {}) });
    assert.deepEqual(pick, { clip: c.clip, mode: c.mode, ...(c.fit_us ? { fit: c.fit_us / 1e6 } : {}), body: c.body }, move);
    // a standing clip never plays on a seat or the grass: the posture's own clip does
    if (c.body === 'stand') {
      assert.notEqual(libraryPick({ ...ctx, activity, base: 'sit', seated: true })?.clip, c.clip, `${move} seated`);
      assert.notEqual(libraryPick({ ...ctx, activity, base: 'sit-ground', ground: true })?.clip, c.clip, `${move} on the grass`);
    }
  }
});

test('#8134: a band player playing music is drawn with the instrument it sits at, or the one in its hand', () => {
  const g = gestureFrom({ name: 'eden:play_music@1', start: t0, ends: [t0 + 400_000, t0 + 30_000_000] })!;
  const seat = (of: string) => ({ height: 450, lie: false, of, in: 'e_seat' });
  const drawn = (b: Partial<Body>) => {
    const body: Body = { entity: 'v2_p', soul: 's-p', name: 'Pi', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures: [g], ...b };
    const e = sampleTake(chunkOf([body], FROM + 20, frame).take as unknown as Take, 0.5).entities.v2_p as { activity?: string; state?: { instrument?: string } };
    return [e.activity, e.state?.instrument];
  };
  assert.deepEqual(drawn({ samples: [{ at: t0 - 1_000_000, p: [0, 0, 0], seat: seat('eden:drum_kit@3') }] }), ['play-music', 'drums']);
  assert.deepEqual(drawn({ samples: [{ at: t0 - 1_000_000, p: [0, 0, 0], seat: seat('eden:piano@2') }] }), ['play-music', 'piano']);
  assert.deepEqual(drawn({ held: [{ at: t0 - 2_000_000, prop: 'guitar' }] }), ['play-music', 'guitar']);
  assert.deepEqual(drawn({ samples: [{ at: t0 - 1_000_000, p: [0, 0, 0], seat: seat('eden:chair@1') }] }), ['play-music', undefined], 'a chair is no instrument');
  // the piano's keys and the drum kit's sticks are the music pose's own (activity-poses.ts)
  assert.ok(activityFrame('play-music', 'sit', 1, 'a', { instrument: 'piano', since: 2 })!.piano, 'at a piano: the piano pose');
});

test('#8219: a player playing a card at a card table is drawn holding the hand of cards the world put in its hand', () => {
  const g = gestureFrom({ name: 'eden:play_card@1', start: t0, ends: [t0 + 300_000, t0 + 1_500_000] })!;
  const seat = (of: string) => ({ height: 450, lie: false, of, in: 'e_seat' });
  const hand = { id: 'n_hand', kind: 'eden:table_hand@1', parent: 'n_body', slot: 1, pos: [0, 0, 0], rot: [2 ** 30, 0, 0, 0], fields: { 28: 5, 29: true } };
  const drawn = (of: string, entries: object[]) => {
    const body: Body = { entity: 'v2_p', soul: 's-p', name: 'Pi', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0], seat: seat(of) }], gestures: [g],
      heldEntries: [{ observedAt: t0 - 1_000_000, entries }] } as unknown as Body;
    const e = sampleTake(chunkOf([body], FROM + 20, frame).take as unknown as Take, 0.5).entities.v2_p as { activity?: string; state?: { instrument?: string; heldEntries?: unknown } };
    return { activity: e.activity, instrument: e.state?.instrument, held: recordedHeldSet(e.state?.heldEntries)?.entries.map((x) => x.kind) };
  };
  // the cards in its hand are the world's hand of cards, a held thing like any other; the page names no stand-in
  assert.deepEqual(drawn('eden:card_table@2', [hand]), { activity: 'play-game', instrument: undefined, held: ['eden:table_hand@1'] });
  // with nothing in its hands (it put the hand down) the page draws none: the observed empty hand is not replaced
  assert.deepEqual(drawn('eden:card_table@2', []), { activity: 'play-game', instrument: undefined, held: [] });
});

