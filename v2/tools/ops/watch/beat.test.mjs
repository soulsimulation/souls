// The watch's beat (#8104): node --test v2/tools/ops/watch/beat.test.mjs
// A real look server on a temporary root and a stand-in for GitHub's API on loopback; the token is made at run time. No
// request leaves this machine.
import assert from 'node:assert/strict';
import { execFile, spawnSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { dispatch, hear, lastSuccess, message, record } from './beat.mjs';
import { serve } from './look.mjs';

const HERE = import.meta.dirname, MIN = 60_000, T0 = Date.UTC(2026, 11, 13, 12);
const secret = () => randomBytes(24).toString('hex');
const scratch = () => mkdtempSync(join(tmpdir(), 'beat-'));
const listen = (t, server) => new Promise((r) => server.listen(0, '127.0.0.1', () => { t.after(() => { server.closeAllConnections(); server.close(); }); r(`http://127.0.0.1:${server.address().port}`); }));
const cli = (args, env = {}) => new Promise((r) => execFile(process.execPath, [join(HERE, 'beat.mjs'), ...args], { env: { PATH: process.env.PATH, ...env } }, (e, stdout, stderr) => r({ code: e?.code ?? 0, out: stdout + stderr })));

/** GitHub's dispatch endpoint: `asked` its accepted requests, `status` what it answers, `onRun(inputs)` what the run does. */
async function github(t, token, onRun = () => {}) {
  const g = { status: 204, asked: [], tries: 0 };
  g.api = await listen(t, createServer((req, res) => {
    let body = '';
    req.on('data', (d) => { body += d; }).on('end', async () => {
      g.tries += 1;
      const good = req.method === 'POST' && req.url === '/repos/o/r/actions/workflows/watch.yml/dispatches' && req.headers.authorization === `Bearer ${token}`;
      const status = good ? g.status : 401;
      if (status === 204) { const b = JSON.parse(body); g.asked.push(b); await onRun(b.inputs); }
      res.writeHead(status).end();
    });
  }));
  return g;
}

async function machine(t) {
  const dir = scratch(), m = { dir, t: T0, token: secret(), lookToken: secret(), tokenFile: join(dir, 'token') };
  writeFileSync(m.tokenFile, `${m.token}\n`);
  m.look = `${await listen(t, serve({ root: dir, token: m.lookToken, now: () => m.t }))}/ops/watch`;
  m.last = `${m.look}?last`;
  m.instances = [{ name: 'm1', url: m.look, token_env: 'LOOK' }];
  return m;
}

test('the look keeps the last success: written only with its token, read by anyone, and it says only the time', async (t) => {
  const m = await machine(t);
  assert.deepEqual(await (await fetch(m.last)).json(), { last_success_ms: null, now_ms: T0 });
  for (const authorization of ['', 'Bearer wrong']) assert.equal((await fetch(m.look, { method: 'POST', headers: { authorization } })).status, 401);
  assert.equal((await fetch(m.look)).status, 401, 'the look itself still needs the token');
  assert.equal(await lastSuccess(m.last), null);
  m.t = T0 + 5 * MIN;
  assert.deepEqual(await record(m.instances, { env: { LOOK: m.lookToken } }), ['success recorded on m1: yes']);
  m.t = T0 + 7 * MIN;
  assert.deepEqual(await (await fetch(m.last)).json(), { last_success_ms: T0 + 5 * MIN, now_ms: m.t });
  const open = await listen(t, serve({ root: m.dir, token: '' }));
  assert.equal((await fetch(`${open}/ops/watch`, { method: 'POST' })).status, 401, 'a look with no token of its own records nothing');
});

test('a success that cannot be recorded is a line, with no address or token in it', async () => {
  const said = await record([{ name: 'm1', url: 'http://127.0.0.1:9/ops/watch', token_env: 'LOOK' }], { env: { LOOK: 'x' }, sleep: async () => {} });
  assert.match(said[0], /^success recorded on m1: no \([A-Za-z_]+\)$/);
});

test('rehearsal of A2: the asking stops for 20 minutes: one alert, one "back", through the same workflow', async (t) => {
  const m = await machine(t), told = [];
  // The stand-in workflow: a `watch` run records its success, a `silent` or `back` run sends its message.
  const g = await github(t, m.token, async ({ mode, since }) => {
    if (mode === 'watch') await record(m.instances, { env: { LOOK: m.lookToken } });
    else told.push({ at: (m.t - T0) / MIN, mode, text: message(mode, Date.parse(since), m.t) });
  });
  const ask = { tokenFile: m.tokenFile, repo: 'o/r', api: g.api };
  const send = async (_text, { mode, since }) => (await dispatch({ ...ask, inputs: { mode, since: new Date(since).toISOString() } })).ok;
  let state = {};
  for (let min = 0; min <= 60; min++) {
    m.t = T0 + min * MIN;
    const stopped = min > 20 && min <= 40;
    if (min % 5 === 0 && !stopped) assert.equal((await dispatch({ ...ask, inputs: { mode: 'watch' } })).ok, true);
    m.t += 30_000;
    state = await hear(JSON.parse(JSON.stringify(state)), await lastSuccess(m.last), send, { now: () => m.t });
  }
  assert.deepEqual(told.map((x) => [x.mode, x.at]), [['silent', 35.5], ['back', 45.5]]);
  assert.match(told[0].text, /^Souls alert: the watch has stopped\n- no good run since 2026-12-13 12:20 UTC \(16 min;/);
  assert.match(told[1].text, /^Souls recovered:\n- the watch runs again \(no good run since 2026-12-13 12:20 UTC, 26 min\)$/);
  assert.deepEqual(state, { since: T0 + 60 * MIN, told: false });
});

test('a message that is not delivered is sent again, each once; an unreadable time is lateness, not health', async () => {
  const sent = [];
  let works = false, state = {};
  const at = async (min, last) => { state = await hear(state, last, async (text) => { if (works) sent.push(text); return works; }, { now: () => T0 + min * MIN }); };
  await at(0, null);                    // never a run yet: the clock starts at the first hearing
  await at(15, null);
  assert.equal(state.told, false);
  await at(16, null);
  assert.deepEqual(state, { since: T0, told: false });
  works = true;
  await at(17, null);
  await at(18, null);
  assert.equal(sent.length, 1);
  works = false;
  await at(20, T0 + 20 * MIN);
  assert.deepEqual(state, { since: T0, told: true });
  works = true;
  await at(21, T0 + 20 * MIN);
  await at(22, T0 + 20 * MIN);
  assert.equal(sent.length, 2);
  assert.match(sent[1], /^Souls recovered/);
});

test('the commands: ask and hear against stand-ins; the token is in no output, accepted or refused', async (t) => {
  const m = await machine(t), g = await github(t, m.token), gh = ['--token-file', m.tokenFile, '--repo', 'o/r', '--api', g.api];
  const quiet = (r) => assert.ok(!r.out.includes(m.token) && !r.out.includes(g.api), r.out);
  let r = await cli(['ask', ...gh]);
  quiet(r);
  assert.equal(r.code, 0);
  assert.equal(r.out, 'asked for a watch run: HTTP 204\n');
  assert.deepEqual(g.asked, [{ ref: 'main', inputs: { mode: 'watch' } }]);
  g.status = 403;
  r = await cli(['ask', ...gh]);
  quiet(r);
  assert.equal(r.code, 1);
  assert.match(r.out, /not accepted: HTTP 403/);
  assert.equal(g.tries, 2, 'a refusal is not asked again');

  const state = join(m.dir, 'beat.json'), long = T0 - 60 * MIN;
  writeFileSync(join(m.dir, 'watch-success.json'), JSON.stringify({ at_unix_ms: long }));
  const hearing = ['hear', '--last', m.last, '--state', state, '--sink', 'workflow', ...gh];
  r = await cli(hearing);
  quiet(r);
  assert.match(r.out, /message not delivered: HTTP 403/);
  assert.deepEqual(JSON.parse(readFileSync(state)), { since: long, told: false });
  g.status = 204;
  for (let i = 0; i < 2; i++) quiet(await cli(hearing));
  assert.deepEqual(g.asked.slice(1), [{ ref: 'main', inputs: { mode: 'silent', since: new Date(long).toISOString() } }]);

  for (const [text, said] of [['two words', /does not hold one token/], [null, /cannot be read \(ENOENT\)/]]) {
    const file = join(m.dir, text ? 'bad' : 'none');
    if (text) writeFileSync(file, text);
    r = await cli(['ask', '--token-file', file, '--repo', 'o/r', '--api', g.api]);
    assert.equal(r.code, 1);
    assert.match(r.out, said);
    assert.ok(!text || !r.out.includes(text));
  }
});

test('tell, the workflow\'s step, sends the one message and refuses a time that is not one', async () => {
  const out = join(scratch(), 'sent.jsonl');
  assert.equal((await cli(['tell', '--mode', 'silent', '--since', '2026-12-13T12:00:00Z', '--sink', `file:${out}`])).code, 0);
  assert.match(JSON.parse(readFileSync(out, 'utf8')).text, /no good run since 2026-12-13 12:00 UTC/);
  for (const args of [['--mode', 'silent', '--since', 'x'], ['--mode', 'watch', '--since', '2026-12-13T12:00:00Z']]) assert.equal((await cli(['tell', ...args, '--sink', `file:${out}`])).code, 2);
});

test('beat.sh from the folder a release installs: install, stop, remove; it refuses an open token file and an old look', async (t) => {
  const m = await machine(t), bin = join(m.dir, 'bin'), units = join(m.dir, 'units'), log = join(m.dir, 'calls'), lib = join(m.dir, 'lib');
  for (const d of [bin, units]) mkdirSync(d);
  assert.equal(spawnSync('bash', [join(HERE, '../install.sh'), 'watch', lib]).status, 0);
  const standin = (failing = '-') => {
    writeFileSync(log, '');
    writeFileSync(join(bin, 'systemctl'), `#!/usr/bin/env bash\necho "$*" >> '${log}'\n[ "$*" != '${failing}' ]\n`);
    writeFileSync(join(bin, 'journalctl'), '#!/usr/bin/env bash\necho "the watch run was not accepted: HTTP 401"\n');
    for (const f of ['systemctl', 'journalctl']) chmodSync(join(bin, f), 0o755);
  };
  // Run without blocking this process: the look the script asks is served from it.
  const beat = (cmd, env = {}) => new Promise((r) => execFile('bash', [join(lib, 'watch/beat.sh'), cmd], { env: { PATH: `${bin}:${process.env.PATH}`, BEAT_UNITS: units, BEAT_LOOK: m.last,
    WATCH_TOKEN_FILE: m.tokenFile, WATCH_WEBHOOK_FILE: join(m.dir, 'webhook'), ...env } }, (e, stdout, stderr) => {
    assert.ok(!(stdout + stderr).includes(m.token));
    r({ code: e?.code ?? 0, out: stdout + stderr });
  }));
  standin();
  chmodSync(m.tokenFile, 0o644);
  assert.match((await beat('install')).out, /refused: beat\.open-file/);
  chmodSync(m.tokenFile, 0o600);
  assert.match((await beat('install', { BEAT_LOOK: 'http://127.0.0.1:9/' })).out, /refused: beat\.look/);
  assert.deepEqual(readdirSync(units), [], 'a refusal lays nothing');

  const good = await beat('install');
  assert.equal(good.code, 0, good.out);
  assert.match(good.out, /through watch\.yml/);
  assert.deepEqual(readdirSync(units).sort(), ['souls-watch-ask.service', 'souls-watch-ask.timer', 'souls-watch-hear.service', 'souls-watch-hear.timer']);
  for (const u of ['ask', 'hear']) {
    const text = readFileSync(join(units, `souls-watch-${u}.service`), 'utf8');
    assert.ok(text.includes(`LoadCredential=token:${m.tokenFile}\n`) && !text.includes('LoadCredential=token:@@') && !text.includes(m.token));
  }
  assert.deepEqual(readFileSync(log, 'utf8').trim().split('\n'), ['daemon-reload', 'start souls-watch-ask.service', 'enable --now souls-watch-ask.timer souls-watch-hear.timer']);

  writeFileSync(join(m.dir, 'webhook'), 'https://discord.invalid/x\n', { mode: 0o600 });
  assert.match((await beat('install')).out, /straight to the Discord channel/);
  assert.match(readFileSync(join(units, 'souls-watch-hear.service.d/10-webhook.conf'), 'utf8'), /^LoadCredential=webhook:.*\nEnvironment=DISCORD_WEBHOOK_FILE=%d\/webhook BEAT_SINK=discord-webhook$/m);

  standin();
  assert.equal((await beat('stop')).code, 0);
  assert.equal(readFileSync(log, 'utf8'), 'stop souls-watch-ask.timer\n', 'the hearing goes on');
  assert.equal((await beat('remove')).code, 0);
  assert.deepEqual(readdirSync(units), []);
  assert.ok(existsSync(m.tokenFile));

  standin('start souls-watch-ask.service');
  const refused = await beat('install');
  assert.equal(refused.code, 3);
  assert.match(refused.out, /HTTP 401[\s\S]*refused: beat\.ask/);
  assert.deepEqual(readdirSync(units), [], 'GitHub refused the first run: nothing stays');
});
