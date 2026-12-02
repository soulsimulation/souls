import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { prepareActor, stopActorCommands } from './actor.mjs';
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

test('actor commands have no imposed lifetime, including presence hold', () => {
  const out = outputFolder(join(ROOT, '.local/away', `actor-lifetime-${process.pid}`));
  try {
    const client = join(out, 'client.mjs'), skill = join(out, 'skill.md'), probe = join(out, 'probe.mjs');
    writeFileSync(client, 'console.log("held");'); writeFileSync(skill, 'fixture');
    // Inspect the actual child launch without making the suite wait two minutes.
    writeFileSync(probe, `import cp from 'node:child_process'; import { syncBuiltinESMExports } from 'node:module';
for (const name of ['spawn', 'spawnSync']) { const original = cp[name]; cp[name] = (...args) => {
  if (args[2]?.timeout > 0) throw Error('Actor imposed a command lifetime'); return original(...args);
}; } syncBuiltinESMExports();`);
    const actor = prepareActor({ folder: join(out, 'actor'), home: out, client, skill, pkg: out, bridgeBin: out });
    assert.equal(execFileSync(process.execPath, ['--import', probe, join(actor.folder, 'eden.mjs'), 'presence', 'hold'], { encoding: 'utf8' }).trim(), 'held');
  } finally { rmSync(out, { recursive: true, force: true }); }
});

for (const ending of ['signal', 'session-stop']) test(`presence lives until explicit ${ending}, releases and leaves no command child`, async () => {
  const out = outputFolder(join(ROOT, '.local/away', `actor-cleanup-${ending}-${process.pid}`));
  let wrapper, childPid;
  const until = async predicate => { const end = Date.now() + 3000; while (!predicate() && Date.now() < end) await new Promise(ok => setTimeout(ok, 20)); assert.ok(predicate()); };
  try {
    const client = join(out, 'client.mjs'), skill = join(out, 'skill.md'), ready = join(out, 'ready'), released = join(out, 'released'), commandScope = join(out, 'commands');
    writeFileSync(skill, 'fixture');
    writeFileSync(client, `import { writeFileSync } from 'node:fs';
writeFileSync(${JSON.stringify(ready)}, String(process.pid)); console.log('holding');
const timer = setInterval(() => {}, 1000);
for (const signal of ['SIGTERM', 'SIGINT']) process.once(signal, () => { writeFileSync(${JSON.stringify(released)}, signal); clearInterval(timer); });`);
    const actor = prepareActor({ folder: join(out, 'actor'), home: out, client, skill, pkg: out, bridgeBin: out, commandScope });
    wrapper = spawn(process.execPath, [join(actor.folder, 'eden.mjs'), 'presence', 'hold'], { stdio: ['ignore', 'pipe', 'pipe'] });
    const closed = new Promise(ok => wrapper.once('close', ok));
    let output = ''; wrapper.stdout.on('data', b => { output += b; }); wrapper.stderr.resume();
    await until(() => existsSync(ready)); childPid = Number(readFileSync(ready, 'utf8'));
    assert.doesNotThrow(() => process.kill(childPid, 0));
    if (ending === 'signal') wrapper.kill('SIGTERM');
    else await stopActorCommands(commandScope);
    await until(() => existsSync(released));
    await closed;
    assert.match(output, /holding/);
    assert.throws(() => process.kill(childPid, 0), { code: 'ESRCH' });
    const row = JSON.parse(readFileSync(join(actor.folder, 'commands.jsonl'), 'utf8').trim());
    assert.equal(row.exit, 0); assert.deepEqual(row.args, ['presence', 'hold']);
    if (ending === 'session-stop') assert.throws(() => execFileSync(process.execPath, [join(actor.folder, 'eden.mjs'), 'presence', 'hold'], { stdio: 'pipe' }));
  } finally {
    if (wrapper?.exitCode === null) wrapper.kill('SIGKILL');
    if (childPid) { try { process.kill(childPid, 'SIGKILL'); } catch {} }
    rmSync(out, { recursive: true, force: true });
  }
});

test('actor preparation checks both served pins before creating an actor', () => {
  const out = outputFolder(join(ROOT, '.local/away', `actor-pins-${process.pid}`));
  try {
    const client = join(out, 'client.mjs'), skill = join(out, 'skill.md');
    writeFileSync(client, 'client fixture'); writeFileSync(skill, 'skill fixture');
    const sha = file => createHash('sha256').update(readFileSync(file)).digest('hex');
    const args = { folder: join(out, 'actor'), home: out, client, skill, pkg: out, bridgeBin: out, servedHashes: { servedClient: sha(client), servedSkill: sha(skill) } };
    for (const file of [client, skill]) {
      const original = readFileSync(file);
      writeFileSync(file, 'changed');
      assert.throws(() => prepareActor(args), /served/);
      assert.equal(existsSync(args.folder), false);
      writeFileSync(file, original);
    }
    assert.equal(prepareActor(args).folder, args.folder);
  } finally { rmSync(out, { recursive: true, force: true }); }
});
