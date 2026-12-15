import test from 'node:test';
import assert from 'node:assert/strict';
import { execSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { TEST_LEGS, WEB_UNIT, legTestFiles, legFiles, testLegs } from './test-legs.mjs';
import { JOBS } from './ci-scope.mjs';

test('each kind\'s legs cover its test files exactly once, one CI job per leg', () => {
  for (const [kind, { legs }] of Object.entries(TEST_LEGS)) {
    const all = legTestFiles(kind), flat = Array.from({ length: legs }, (_, i) => legFiles(kind, i)).flat();
    assert.ok(all.length > legs, kind);
    assert.equal(new Set(flat).size, flat.length, `${kind}: no file in two legs`);
    assert.deepEqual(flat.sort(), all, `${kind}: every file in a leg`);
    assert.deepEqual(JOBS.filter(j => j.kind === kind).map(j => j.shard), Array.from({ length: legs }, (_, i) => i), kind);
  }
  assert.ok(legTestFiles('launcher').includes('tools/world-launcher/soul/card-search.test.mjs'), 'the soul/ files too');
  assert.throws(() => legFiles('launcher', TEST_LEGS.launcher.legs), /Invalid launcher leg/);
});

test('the split balances by measured seconds; unmeasured files weigh one second', () => {
  const legs = testLegs(['a', 'b', 'c', 'd', 'new'], 2, { a: 10, b: 6, c: 3, d: 2 });
  assert.deepEqual(legs.map(l => l.files), [['a', 'new'], ['b', 'c', 'd']]);
  assert.deepEqual(legs.map(l => l.seconds), [11, 11]);
});

test('the web legs split exactly what web-suite.sh runs with no leg: its unit files and its CPU checks (#8363)', () => {
  const suite = readFileSync(new URL('../../tools/test-harness/web-suite.sh', import.meta.url), 'utf8');
  const listing = /done < <\((git ls-files [^|]+)\| LC_ALL=C sort \| \{ grep -E '([^']+)'/.exec(suite);
  assert.ok(listing, 'web-suite.sh lists its files with git ls-files and grep -E');
  const unit = execSync(`${listing[1]}| LC_ALL=C sort | grep -E '${listing[2]}'`, { encoding: 'utf8' }).trim().split('\n');
  const cpu = JSON.parse(readFileSync(new URL('../../tools/test-harness/web-checks.json', import.meta.url), 'utf8')).cpu.map(f => `apps/web/test/${f}`);
  assert.equal(listing[2], WEB_UNIT.source);
  assert.deepEqual(legTestFiles('web'), [...unit, ...cpu].sort());
  assert.ok(cpu.length && unit.length > TEST_LEGS.web.legs);
  // a CPU check goes to the loop and a unit file to node --test: the leg parser tells them apart by this pattern only
  assert.ok(suite.includes('apps/web/test/*.cpu.mjs) checks+=') && unit.every(f => !f.endsWith('.cpu.mjs')));
});
