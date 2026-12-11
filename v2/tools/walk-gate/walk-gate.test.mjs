// The walk gate on the new engine (#7805, walk.mjs): every committed template against its baseline (the gate step
// V3-walk, and the nightly's walk-gate step), and faults planted in committed facts, each failing it by its place.
//   node --test v2/tools/walk-gate/walk-gate.test.mjs        (needs cargo and the workspace's packages)
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ROOT, build, compare, describe, factsOf, readBaseline, templates, walk } from './walk.mjs';

const dir = mkdtempSync(join(tmpdir(), 'walk-gate-'));
test.after(() => rmSync(dir, { recursive: true, force: true }));
let bin;
const command = () => (bin ??= build());

/** `facts` with `edit` applied to its things, walked against the same facts as they are. */
function planted(name, facts, edit) {
  const text = readFileSync(facts, 'utf8'), f = JSON.parse(text);
  edit(new Map(f.things.map((t) => [t.name, t])));
  const out = join(dir, `${name}.planted.json`);
  writeFileSync(out, JSON.stringify(f));
  const base = walk(command(), name, facts).report, cand = walk(command(), name, out).report;
  const c = compare(base, cand);
  console.log(describe(`${name} (planted)`, c));
  return c;
}
const worse = (c, place, metric) => c.regressions.find((r) => r.place === place && r.metric === metric);

test('a bench walled off on a roof, and a bench lifted out of reach, fail the gate by their place', () => {
  const pond = join(ROOT, 'worlds/templates/pond-village/facts.json');
  const c = planted('pond-village', pond, (things) => {
    // A bench from the bank set on a cottage's roof, which no stair reaches: sealed off from the entry.
    const bench = things.get('bank-bench'), house = things.get('eden-house-4');
    bench.parent = house.id;
    bench.pose = [3000, 5620, 2000, 0];
    bench.world = [house.world[0] + 3000, 5620, house.world[2] + 2000, 0];
    // A bench on the plaza lifted 3 m off the ground: no body reaches its seats from the ground. A seat's height is its
    // kind's (SEATDEF), so its places are judged as they were; the gate names it by its float.
    const high = things.get('plaza-bench-1');
    high.pose[1] += 3000;
    high.world[1] += 3000;
  });
  assert.equal(c.ok, false);
  // On the roof: its sitting form has no place to stand, and no body class takes either of its seats.
  assert.ok(worse(c, 'eden-house-4', 'noRoom')?.added.some((i) => i.startsWith('bank-bench ')), describe('pond-village', c));
  assert.equal(worse(c, 'eden-house-4', 'unusable')?.added.filter((i) => i.startsWith('bank-bench ')).length, 2, describe('pond-village', c));
  assert.ok(worse(c, 'plaza-bench-1', 'float')?.added.some((i) => i.startsWith('plaza-bench-1 ')), describe('pond-village', c));
});

test('a place enclosed by four solid walls fails as unreachable with its name', () => {
  const pond = join(ROOT, 'worlds/templates/pond-village/facts.json');
  const c = planted('pond-village', pond, (things) => {
    // A closed 5 m square around the bench: room to stand inside, but no doorway from the entry.
    things.get('bank-bench').solids.push(
      [-2500, 0, 150, 2650, 0, 0, 3000, 1, 0],
      [2500, 0, 150, 2650, 0, 0, 3000, 1, 0],
      [0, -2500, 2650, 150, 0, 0, 3000, 1, 0],
      [0, 2500, 2650, 150, 0, 0, 3000, 1, 0],
    );
  });
  assert.equal(c.ok, false, describe('pond-village', c));
  assert.ok(worse(c, 'bank-bench', 'unreachable')?.added.some((i) => i.startsWith('bank-bench ')), describe('pond-village', c));
});

test('a seat above standing reach fails as unusable with its place named, without floating the thing', () => {
  const pond = join(ROOT, 'worlds/templates/pond-village/facts.json');
  const kinds = join(dir, 'high-seat-kinds');
  cpSync(join(ROOT, 'content/kinds'), kinds, { recursive: true });
  const entryFile = join(kinds, 'seating/bench.json');
  const entry = JSON.parse(readFileSync(entryFile, 'utf8'));
  // SEATDEF reads the kind's seat height. Keep the thing and its stand points on the ground.
  for (const slot of Object.values(entry.slots)) slot.at_mm[1] = 6000;
  writeFileSync(entryFile, JSON.stringify(entry));
  const base = walk(command(), 'pond-village', pond).report;
  const cand = JSON.parse(execFileSync(command(), [pond, '--name', 'pond-village', '--kinds', kinds], { encoding: 'utf8' }));
  const c = compare(base, cand);
  console.log(describe('pond-village (high seat)', c));
  assert.equal(c.ok, false, describe('pond-village', c));
  assert.equal(worse(c, 'bank-bench', 'unusable')?.added.filter((i) => i.includes('place-out-of-reach')).length, 2, describe('pond-village', c));
  assert.equal(worse(c, 'bank-bench', 'float'), undefined);
});

test('racks first, never racks only: the gate judges an assembly that is not a rack (a shade site)', () => {
  const camp = templates().find((t) => t.name === 'mars-camp');
  const facts = factsOf(camp, dir);
  const raised = planted('mars-camp', facts, (things) => {
    const site = things.get('shade-site');
    site.pose[1] += 2000;
    site.world[1] += 2000;
  });
  assert.ok(worse(raised, 'shade-site', 'float')?.added.some((i) => i.startsWith('shade-site ')), describe('mars-camp', raised));
  const away = planted('mars-camp', facts, (things) => {
    // Set out past the world's ground: no walk to it can end.
    const site = things.get('shade-site');
    site.pose[0] = site.world[0] = 900_000;
  });
  assert.ok(worse(away, 'shade-site', 'goalless')?.added.length, describe('mars-camp', away));
});

for (const t of templates()) {
  test(`walk ${t.name}: no place less walkable than baseline/${t.name}.json`, { timeout: 900_000 }, () => {
    const { report } = walk(command(), t.name, factsOf(t, dir), t.entry);
    const c = compare(readBaseline(t.name), report);
    console.log(describe(t.name, c));
    assert.ok(c.ok, `less walkable than the baseline (a deliberate change updates v2/tools/walk-gate/baseline, with one line saying why):\n${describe(t.name, c)}`);
  });
}
