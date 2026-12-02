import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { execFileSync } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { prepareActor } from './actor.mjs';
import { outputFolder, ROOT } from './run.mjs';

test('fresh actor client calls retain immutable complete authority, without inherited actor tags', () => {
  const out = outputFolder(join(ROOT, '.local/away', `actor-regression-${process.pid}`));
  try {
    const client = join(out, 'client.mjs'), skill = join(out, 'served-skill.md');
    writeFileSync(client, `console.log(JSON.stringify(Object.fromEntries(Object.entries(process.env).filter(([k])=>k.startsWith('SOULS_')))));`);
    writeFileSync(skill, 'Served skill fixture');
    const authority = { SOULS_AWAY_TURN_ID: 'original-turn', SOULS_AWAY_GENERATION: 'original-generation', SOULS_AWAY_EXTRA: 'kept' };
    const call = folder => JSON.parse(execFileSync(process.execPath, [join(folder, 'eden.mjs'), 'pending'], { env: { PATH: process.env.PATH, SOULS_AWAY_TURN_ID: 'other-turn', SOULS_AWAY_UNRELATED: 'must-not-leak' }, encoding: 'utf8' }));
    const args = { home: 'fixture-home', client, skill, pkg: 'fixture-replica', bridgeBin: 'fixture-bridge' };
    const wake = prepareActor({ ...args, folder: join(out, 'wake'), authority });
    const first = call(wake.folder);
    assert.deepEqual(Object.fromEntries(Object.entries(first).filter(([k])=>k.startsWith('SOULS_AWAY_'))), authority);
    assert.deepEqual(call(wake.folder), first);
    const owner = prepareActor({ ...args, folder: join(out, 'owner') });
    assert.equal(Object.keys(call(owner.folder)).filter(k=>k.startsWith('SOULS_AWAY_')).length, 0);
    assert.throws(()=>prepareActor({ ...args, folder: join(out, 'bad'), authority: { SOULS_AWAY_TURN_ID: 'incomplete' } }));
  } finally { rmSync(out, { recursive: true, force: true }); }
});
