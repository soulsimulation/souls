import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { isAbsolute, join, relative } from 'node:path';
import { prepareActor, stopActorCommands } from './actor.mjs';
import { outputFolder, ROOT } from './run.mjs';

test('relative actor folder journals the actual client result from the actor working directory', () => {
  const out = outputFolder(join(ROOT, '.local/away', `actor-relative-${process.pid}`));
  try {
    const client = join(out, 'client.mjs'), skill = join(out, 'skill.md');
    writeFileSync(skill, 'fixture');
    for (const scope of ['explicit', 'default']) {
      const folder = join(out, scope), applied = join(out, scope + '-applied');
      writeFileSync(client, `import { writeFileSync } from 'node:fs'; writeFileSync(${JSON.stringify(applied)}, 'applied'); console.log(JSON.stringify({ ok: true, args: process.argv.slice(2) }));`);
      const authority = { SOULS_AWAY_TURN_ID: 'fixture-turn', SOULS_AWAY_GENERATION: 'fixture-generation' };
      const actor = prepareActor({ folder: relative(process.cwd(), folder), home: out, client, skill, pkg: out, bridgeBin: out, authority,
        ...(scope === 'explicit' ? { commandScope: join(out, 'shared-commands') } : {}) });
      const args = ['act', 'fixture:wave'];
      const actual = spawnSync(process.execPath, ['eden.mjs', ...args], { cwd: folder, encoding: 'utf8' });
      // The explicit-scope failure originally happened AFTER a successful client
      // action/response. Check those before the wrapper exit and journal.
      assert.equal(readFileSync(applied, 'utf8'), 'applied');
      assert.deepEqual(JSON.parse(actual.stdout), { ok: true, args });
      assert.equal(actual.status, 0, actual.stderr);
      const row = JSON.parse(readFileSync(join(folder, 'commands.jsonl'), 'utf8').trim());
      assert.deepEqual(row.args, args); assert.deepEqual(row.authority, authority);
      assert.deepEqual(JSON.parse(row.out), { ok: true, args }); assert.equal(row.exit, 0); assert.equal(row.err, '');
      assert.equal(actor.folder, folder); assert.equal(isAbsolute(actor.commandScope), true);
    }
  } finally { rmSync(out, { recursive: true, force: true }); }
});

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
  let wrapper, childPid, passed = false;
  const until = async predicate => { const end = Date.now() + 3000; while (!predicate() && Date.now() < end) await new Promise(ok => setTimeout(ok, 20)); assert.ok(predicate()); };
  try {
    const client = join(out, 'client.mjs'), skill = join(out, 'skill.md'), ready = join(out, 'ready'), released = join(out, 'released'), commandScope = join(out, 'commands');
    writeFileSync(skill, 'fixture');
    writeFileSync(client, `import { renameSync, writeFileSync } from 'node:fs';
const timer = setInterval(() => {}, 1000);
for (const signal of ['SIGTERM', 'SIGINT']) process.once(signal, () => { writeFileSync(${JSON.stringify(released)}, signal); clearInterval(timer); });
writeFileSync(${JSON.stringify(ready + '.tmp')}, JSON.stringify({ pid: process.pid, parentPid: process.ppid, startedAt: Date.now(), handlersInstalled: true }));
renameSync(${JSON.stringify(ready + '.tmp')}, ${JSON.stringify(ready)}); console.log('holding');`);
    const actor = prepareActor({ folder: join(out, 'actor'), home: out, client, skill, pkg: out, bridgeBin: out, commandScope });
    wrapper = spawn(process.execPath, [join(actor.folder, 'eden.mjs'), 'presence', 'hold'], { stdio: ['ignore', 'pipe', 'pipe'] });
    const closed = new Promise(ok => wrapper.once('close', ok));
    let output = ''; wrapper.stdout.on('data', b => { output += b; }); wrapper.stderr.resume();
    await until(() => existsSync(ready));
    const readyData = JSON.parse(readFileSync(ready, 'utf8'));
    assert.equal(readyData.handlersInstalled, true);
    assert.equal(readyData.parentPid, wrapper.pid);
    assert.ok(Number.isSafeInteger(readyData.pid) && readyData.pid > 0, 'ready must carry a complete positive daemon PID');
    childPid = readyData.pid;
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
    passed = true;
  } catch (error) {
    let probe = null, processStatus = null;
    if (Number.isSafeInteger(childPid) && childPid > 0) {
      try { process.kill(childPid, 0); probe = { present: true }; } catch (e) { probe = { present: e.code === 'ESRCH' ? false : null, code: e.code }; }
      const status = spawnSync('ps', ['-p', String(childPid), '-o', 'pid=,ppid=,stat=,lstart=,comm='], { encoding: 'utf8' });
      processStatus = { exit: status.status, out: status.stdout, err: status.stderr };
    }
    writeFileSync(join(out, 'failure.json'), JSON.stringify({ ending, childPid, wrapperPid: wrapper?.pid,
      wrapperExit: wrapper?.exitCode, wrapperSignal: wrapper?.signalCode, probe, processStatus,
      reason: String(error.stack) }, null, 2), { mode: 0o600 });
    throw error;
  } finally {
    if (wrapper?.exitCode === null) wrapper.kill('SIGKILL');
    if (childPid) { try { process.kill(childPid, 'SIGKILL'); } catch {} }
    if (passed) rmSync(out, { recursive: true, force: true });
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

test('the bridge answers to both claude and codex, so no installed job can reach a real agent binary', async () => {
  const { installBridge } = await import('./actor.mjs');
  const out = outputFolder(join(ROOT, '.local/away', `actor-shims-${process.pid}`));
  try {
    const bin = installBridge({ folder: join(out, 'bin'), home: join(out, 'home'), queue: join(out, 'queue'), model: 'claude-sonnet' });
    const claude = readFileSync(join(bin, 'claude'), 'utf8'), codex = readFileSync(join(bin, 'codex'), 'utf8');
    assert.equal(claude, codex); assert.ok(claude.includes(join(bin, 'bridge.mjs')));
    for (const name of ['claude', 'codex']) assert.equal(spawnSync('test', ['-x', join(bin, name)]).status, 0);
    assert.equal(JSON.parse(readFileSync(join(bin, 'bridge.json'), 'utf8')).model, 'claude-sonnet');
  } finally { rmSync(out, { recursive: true, force: true }); }
});
