import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, readFileSync, realpathSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { prepareInboxBin } from './inbox-bin.mjs';
import { outputFolder, ROOT } from './run.mjs';
const sha = file => createHash('sha256').update(readFileSync(file)).digest('hex');
const programs = ['worldd', 'gatewayd', 'directoryd', 'testworld', 'assets-check', 'register-world'];

function nativeFixture(out) {
  const bin = join(out, 'native bin'), hashes = {};
  mkdirSync(bin);
  for (const name of programs) {
    const file = join(bin, name);
    writeFileSync(file, name === 'gatewayd' ? `#!${process.execPath}\nconsole.log(JSON.stringify({pid:process.pid,args:process.argv.slice(2)}));\nif(process.argv.includes('--hold'))setInterval(()=>{},1000);else process.exit(process.argv.includes('--fail')?7:0);\n` : name);
    chmodSync(file, 0o700); hashes[name] = sha(file);
  }
  return { revision: 'a'.repeat(40), bin, hashes };
}

test('inbox is opt-in and the historical baseline refuses it before output access', () => {
  const fixture = { bin: 'unchanged-native-bin', revision: '2c4724fa623c66bab1fec3be06980fb4dfb80a7f' };
  const off = prepareInboxBin({ fixture, out: 'must-not-be-created' });
  assert.equal(off.bin, fixture.bin); assert.equal(off.keptInbox.requested, false);
  assert.throws(() => prepareInboxBin({ fixture, out: 'must-not-be-created', enabled: true }), /baseline/);
});

test('shim keeps native pins, exact arguments and exit status, with one private inbox option', () => {
  const out = outputFolder(join(ROOT, '.local/away', `inbox-bin-${process.pid}`));
  try {
    const fixture = nativeFixture(out), before = structuredClone(fixture), run = join(out, 'run'), original = readFileSync(join(fixture.bin, 'gatewayd'));
    const runtime = prepareInboxBin({ fixture, out: run, enabled: true });
    assert.deepEqual(fixture, before); assert.equal(runtime.keptInbox.nativeGatewayHash, fixture.hashes.gatewayd);
    assert.equal(runtime.keptInbox.wrapperHash, sha(join(runtime.bin, 'gatewayd')));
    for (const name of programs.filter(name => name !== 'gatewayd')) assert.equal(realpathSync(join(runtime.bin, name)), realpathSync(join(fixture.bin, name)));
    const args = ['--world', "world with spaces/'quote.sock", '--mailbox-key', 'fixture-key-file'];
    const row = JSON.parse(execFileSync(join(runtime.bin, 'gatewayd'), args, { encoding: 'utf8' }));
    assert.deepEqual(row.args, [...args, '--inbox-dir', join(run, 'private', 'gateway-inbox')]);
    assert.equal(statSync(join(run, 'private', 'gateway-inbox')).mode & 0o777, 0o700);
    for (const duplicate of [['--inbox-dir', 'other'], ['--inbox-dir=other']]) assert.throws(() => execFileSync(join(runtime.bin, 'gatewayd'), duplicate, { stdio: 'pipe' }));
    assert.throws(() => execFileSync(join(runtime.bin, 'gatewayd'), ['--fail'], { stdio: 'pipe' }), error => error.status === 7);
    assert.throws(() => prepareInboxBin({ fixture, out: run, enabled: true }), /fresh/);
    writeFileSync(join(fixture.bin, 'gatewayd'), 'changed native');
    assert.throws(() => execFileSync(join(runtime.bin, 'gatewayd'), [], { stdio: 'pipe' }));
    const replacement = join(out, 'replacement'); writeFileSync(replacement, original, { mode: 0o700 });
    rmSync(join(fixture.bin, 'gatewayd')); symlinkSync(replacement, join(fixture.bin, 'gatewayd'));
    assert.throws(() => execFileSync(join(runtime.bin, 'gatewayd'), [], { stdio: 'pipe' }));
  } finally { rmSync(out, { recursive: true, force: true }); }
});

test('runtime store and dangling journal symlinks refuse without writing outside private storage', () => {
  const out = outputFolder(join(ROOT, '.local/away', `inbox-bin-runtime-${process.pid}`));
  try {
    const fixture = nativeFixture(out), run = join(out, 'run'), outside = join(out, 'outside');
    mkdirSync(outside);
    const runtime = prepareInboxBin({ fixture, out: run, enabled: true });
    const journal = join(run, 'private', 'gateway-launches.jsonl'), redirected = join(outside, 'must-not-create');
    symlinkSync(redirected, journal);
    assert.throws(() => execFileSync(join(runtime.bin, 'gatewayd'), [], { stdio: 'pipe' }));
    assert.equal(existsSync(redirected), false); rmSync(journal);
    rmSync(join(run, 'private', 'gateway-inbox'), { recursive: true }); symlinkSync(outside, join(run, 'private', 'gateway-inbox'));
    assert.throws(() => execFileSync(join(runtime.bin, 'gatewayd'), [], { stdio: 'pipe' }));
  } finally { rmSync(out, { recursive: true, force: true }); }
});

test('shim rejects native hash mismatches and escaping output symlinks', () => {
  const out = outputFolder(join(ROOT, '.local/away', `inbox-bin-path-${process.pid}`));
  try {
    const fixture = nativeFixture(out);
    assert.throws(() => prepareInboxBin({ fixture: { ...fixture, hashes: { ...fixture.hashes, gatewayd: '0'.repeat(64) } }, out: join(out, 'bad-hash'), enabled: true }), /artifact/);
    const outside = join(out, 'outside'); mkdirSync(outside);
    symlinkSync(outside, join(out, 'escape'));
    assert.throws(() => prepareInboxBin({ fixture, out: join(out, 'escape', 'run'), enabled: true }), /symlink|containment/);
    assert.equal(existsSync(join(outside, 'run')), false);
  } finally { rmSync(out, { recursive: true, force: true }); }
});

test('gateway replaces the shim process and receives signals without a wrapper child', async () => {
  const out = outputFolder(join(ROOT, '.local/away', `inbox-bin-signal-${process.pid}`));
  let child;
  try {
    const runtime = prepareInboxBin({ fixture: nativeFixture(out), out: join(out, 'run'), enabled: true });
    child = spawn(join(runtime.bin, 'gatewayd'), ['--hold'], { stdio: ['ignore', 'pipe', 'pipe'] });
    child.stderr.resume();
    const row = await new Promise((resolve, reject) => { let text = ''; child.once('error', reject); child.stdout.on('data', data => { text += data; if (text.includes('\n')) resolve(JSON.parse(text.split('\n')[0])); }); });
    assert.equal(row.pid, child.pid);
    const closed = new Promise(resolve => child.once('close', (code, signal) => resolve({ code, signal })));
    child.kill('SIGTERM'); assert.deepEqual(await closed, { code: null, signal: 'SIGTERM' });
  } finally { if (child?.exitCode === null && child?.signalCode === null) child.kill('SIGKILL'); rmSync(out, { recursive: true, force: true }); }
});
