#!/usr/bin/env node
// A walk to a raised place, on a local fake-mind world (#5940's item 4: a walk to a deck's place said `done` while the
// Soul stayed under it). The Mars College camp template holds the lookout bay: a deck at 2 m and a stair flight up
// to it (worlds/templates/mars-camp.json, `lookout-bay`, `lookout-stair`). One test Soul joins, finds the lookout and
// its floor, walks to the floor from the ground and reports the walk's receipt and where it stands; then, when the
// receipt names a way up (`try`), it takes it and walks to the floor again. Every step is the Soul's own client command.
//
//   node tools/playtest/walk-in-place/walk-in-place.mjs [--dir .local/walk-in-place/<run>]
//
// Prints one JSON line per step; the transcript is `<dir>/walk-in-place.json`. The world and the daemon are stopped
// before it ends.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { startWorld, stopWorld } from '../arena/new-engine/world.mjs';
import { pairSeat } from '../arena/new-engine/seat.mjs';

const TEMPLATE = 'worlds/templates/mars-camp.json';
const arg = (name) => { const k = process.argv.indexOf(name); return k > 0 ? process.argv[k + 1] : undefined; };
const dir = resolve(arg('--dir') ?? join(REPO_ROOT, '.local/walk-in-place', new Date().toISOString().replace(/[:.]/g, '-')));
mkdirSync(dir, { recursive: true });

const steps = [];
const note = (step, answer) => { const line = { step, answer }; steps.push(line); console.log(JSON.stringify(line)); return answer; };

let world = null, seat = null;
try {
  world = await startWorld({ template: TEMPLATE, dir: join(dir, 'world') });
  note('world', { page: 'local', boot_ms: world.bootMs });
  seat = await pairSeat({ world, dir, label: 'ada' });
  note('join', await seat.join());
  const found = note('find lookout', await seat.cli('find', 'lookout'));
  const stairs = note('find stair', await seat.cli('find', 'stair'));
  // The lookout's deck (`core/deck`, imported as `eden:deck`), and what it holds: its floor nodes.
  const lookout = found.found?.find((f) => /:deck$/.test(f.kind ?? ''));
  if (!lookout) throw new Error('no lookout deck in the copy');
  note('object lookout', await seat.cli('object', lookout.id));
  const floorsOf = (answer) => (answer.answers?.[0]?.inside ?? []).filter((k) => /:floor$/.test(String(k.kind ?? '')));
  const deckFloors = floorsOf(note('place lookout', await seat.cli('query', JSON.stringify([{ place: lookout.id, depth: 2 }]))));
  const stairFloors = [];
  for (const s of (stairs.found ?? []).filter((f) => /lookout/.test(f.name ?? ''))) {
    note(`object ${s.id}`, await seat.cli('object', s.id));
    stairFloors.push(...floorsOf(note(`place ${s.id}`, await seat.cli('query', JSON.stringify([{ place: s.id, depth: 2 }])))));
  }
  const walk = async (id, label = `act ${id}`) => {
    const r = note(label, await seat.cli('act', id, '--wait'));
    note(`look after ${label}`, await seat.cli('look'));
    return r;
  };
  // From the ground: the deck, then its floor. Each receipt says whether the Soul is in it (`in_place`), and its way
  // up (`try`: acts, in order) or why none.
  note('look before', await seat.cli('look'));
  await walk(lookout.id);
  const floor = deckFloors[0]?.id ?? lookout.id;
  const walked = await walk(floor);
  // The way the receipt names, then the floor again; with none named, the stair's floors from the top down, then the floor.
  const named = [...String(walked?.receipt?.try ?? '').matchAll(/act (\S+)/g)].map((m) => m[1]).filter((id) => id !== floor);
  for (const id of named.length ? named : stairFloors.map((f) => f.id).reverse()) await walk(id, `act ${id} (${named.length ? 'the receipt\'s way up' : 'a stair floor'})`);
  await walk(floor, `act ${floor} again`);
} catch (e) {
  note('error', { message: String(e?.message ?? e) });
  process.exitCode = 1;
} finally {
  if (seat) await seat.stop();
  if (world) note('stop', await stopWorld(world));
  writeFileSync(join(dir, 'walk-in-place.json'), JSON.stringify(steps, null, 1) + '\n');
}
