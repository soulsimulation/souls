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
  const lookout = found.found?.find((f) => /lookout-bay|lookout/i.test(f.name ?? '')) ?? found.found?.[0];
  if (!lookout) throw new Error('no lookout in the copy');
  note('object lookout', await seat.cli('object', lookout.id));
  const inside = note('in lookout', await seat.cli('query', JSON.stringify({ in: lookout.id })));
  for (const s of (stairs.found ?? []).slice(0, 2)) note(`object ${s.id}`, await seat.cli('object', s.id));
  // The deck's floor: a raised floor node of the lookout (its places, else its children that are floors).
  const kids = inside.things ?? inside.inside ?? inside.rows ?? [];
  const floor = kids.find((k) => /floor/.test(String(k.kind ?? k.id)) && !/floor-0$/.test(String(k.id))) ?? kids[0] ?? lookout;
  const target = floor.id ?? lookout.id;
  note('look before', await seat.cli('look'));
  const walked = note(`act ${target}`, await seat.cli('act', target, '--wait'));
  note('look after', await seat.cli('look'));
  note('status after', await seat.cli('status'));
  const tried = walked?.receipt?.try;
  if (typeof tried === 'string' && tried.startsWith('act ')) {
    note(tried, await seat.cli(...tried.split(' ').filter(Boolean), '--wait'));
    note(`act ${target} again`, await seat.cli('act', target, '--wait'));
    note('look at the end', await seat.cli('look'));
  }
} catch (e) {
  note('error', { message: String(e?.message ?? e) });
  process.exitCode = 1;
} finally {
  if (seat) await seat.stop();
  if (world) note('stop', await stopWorld(world));
  writeFileSync(join(dir, 'walk-in-place.json'), JSON.stringify(steps, null, 1) + '\n');
}
