// First day (28 Nov): a world creator's agent pairs in the two steps a Soul's does (#5335): `god pair` asks once and
// returns, leaving nothing running; `god start` waits in the foreground for the owner's answer. Against a stand-in
// directory whose next poll answer is set by the test, through the creator's own command.
import assert from 'node:assert/strict';
import { execFile, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { join, dirname } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const GOD = join(here, 'souls-god.mjs');
const root = mkdtempSync(join(here, '../../../../.local/pairing-wait-'));
after(() => rmSync(root, { recursive: true, force: true }));
const GRANT = `creator-${'ab'.repeat(16)}-4`;

/** The command run to its end: its last JSON line, stderr and exit code. */
const god = (home, ...args) => new Promise((ok) => {
  execFile(process.execPath, [GOD, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home } }, (e, stdout, stderr) =>
    ok({ ...JSON.parse(stdout.trim().split('\n').at(-1) || '{}'), status: e?.code ?? 0, stderr }));
});
const running = (home) => spawnSync('ps', ['-Ao', 'command='], { encoding: 'utf8' }).stdout.split('\n').filter((l) => l.includes(home));

/** A directory whose next poll answer is `state.answer` ('pending', 'approved' or a refusal name). */
async function directory() {
  const state = { answer: 'pending', requests: [], polls: 0 };
  const server = createServer((req, res) => {
    let body = '';
    req.on('data', (d) => { body += d; });
    req.on('end', () => {
      res.setHeader('content-type', 'application/json');
      if (req.url === '/v1/pair/request') { state.requests.push(JSON.parse(body)); return res.end(JSON.stringify({ code: `BCDF-GHJ${state.requests.length}`, link: `/pair?code=${state.requests.length}`, interval: 1 })); }
      if (req.url === '/v1/pair/poll') {
        state.polls++;
        // A grant connected on another device (`state.connected`): the directory approves a new device only when its
        // request was forced, and then revokes the other's token (directoryd's a4), as W2 does.
        const forced = state.requests.at(-1)?.force === true;
        if (state.answer === 'approved' && state.connected && !forced) return res.end(JSON.stringify({ refused: 'soul-connected', device: state.connected }));
        if (state.answer === 'approved' && state.connected) { state.revoked = state.connected; state.connected = null; }
        const a = state.answer;
        return res.end(JSON.stringify(a === 'pending' ? { pending: 'authorization_pending' } : a === 'approved' ? { token: `${GRANT}.${'cd'.repeat(32)}`, grant: GRANT } : { refused: a }));
      }
      if (req.url === '/v1/worlds/visitors') return res.end(JSON.stringify({ visitors: [], authorized: req.headers.authorization?.startsWith('Bearer ') }));
      res.statusCode = 404; res.end('{}');
    });
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  after(() => server.close());
  return { state, url: `http://127.0.0.1:${server.address().port}/w1` };
}

test('god pair asks once and returns, nothing running; god start waits for the approval and keeps the creator', async () => {
  const d = await directory(), home = join(root, 'approved', '.souls');
  const asked = await god(home, 'pair', d.url, '--creator', GRANT);
  assert.deepEqual([asked.status, asked.step, asked.code], [0, 'approve', 'BCDF-GHJ1'], JSON.stringify(asked));
  assert.equal(asked.say, 'Waiting for the world owner\'s approval on the page; nothing is running. Give them the link and the code. When they say they have answered, run `node eden.mjs god start`.');
  assert.deepEqual([d.state.requests[0].scope, d.state.requests[0].soul, d.state.polls], ['creator', GRANT, 0], 'it asked as the creator and did not wait');
  assert.equal(statSync(join(home, 'pairing.json')).mode & 0o777, 0o600);
  assert.deepEqual(running(home), [], 'nothing of this home runs after god pair');
  // The same world again within ten minutes: the same request and code.
  const again = await god(home, 'pair', d.url, '--creator', GRANT);
  assert.deepEqual([again.code, again.resumed, d.state.requests.length], ['BCDF-GHJ1', true, 1]);
  // Any other verb while it waits says to run god start.
  const early = await god(home, 'visitors');
  assert.deepEqual([early.status, early.code], [1, 'pairing-waiting']);
  assert.match(early.fix, /node eden\.mjs god start/);
  d.state.answer = 'approved';
  const started = await god(home, 'start', '--within', '30');
  assert.deepEqual([started.status, started.step, started.ok], [0, 'approved', true], JSON.stringify(started));
  assert.equal(started.say, 'Approved: this computer\'s agent is this world\'s creator. `node eden.mjs god status` next.');
  assert.ok(!existsSync(join(home, 'pairing.json')), 'nothing is left waiting');
  assert.match(readFileSync(join(home, 'credentials.json'), 'utf8'), /"c_/);
  const said = await god(home, 'visitors');
  assert.deepEqual([said.ok, said.authorized], [true, true], JSON.stringify(said));
});

test('god start: declined or refused ends with exit 1; no answer within its bound is exit 2 and waits for the same request', async () => {
  const d = await directory(), home = join(root, 'ends', '.souls');
  assert.equal((await god(home, 'pair', d.url, '--creator', GRANT)).status, 0);
  const late = await god(home, 'start', '--within', '2');
  assert.deepEqual([late.status, late.step, late.code], [2, 'waiting', 'BCDF-GHJ1']);
  assert.match(late.say, /No answer yet after 2 s; nothing is running\. Run `node eden\.mjs god start` again: it waits for this same request\./);
  assert.deepEqual(running(home), []);
  d.state.answer = 'declined';
  const declined = await god(home, 'start', '--within', '30');
  assert.deepEqual([declined.status, declined.step, declined.code], [1, 'declined', 'declined']);
  assert.equal(declined.say, 'The world\'s owner declined this request on the page: nothing joined the world and nothing is running. Do not ask again unless they tell you to.');
  assert.ok(!existsSync(join(home, 'pairing.json')) && !existsSync(join(home, 'credentials.json')));
  assert.equal(d.state.requests.length, 1);
  // Another refusal says it, and how to ask again.
  assert.equal((await god(home, 'pair', d.url, '--creator', GRANT)).code, 'BCDF-GHJ2');
  d.state.answer = 'not-the-creator';
  const refused = await god(home, 'start');
  assert.deepEqual([refused.status, refused.step, refused.code], [1, 'refused', 'not-the-creator']);
  assert.match(refused.say, /`node eden\.mjs god pair <world> --creator <grant>` asks again/);
});

test('#5915: a creator grant held on another device: refused naming --force; god pair --force takes it over', async () => {
  const d = await directory(), home = join(root, 'force', '.souls');
  d.state.connected = 'studio laptop';
  d.state.answer = 'approved';
  assert.equal((await god(home, 'pair', d.url, '--creator', GRANT)).status, 0);
  assert.equal(d.state.requests[0].force, false, 'not forced unless asked');
  const refused = await god(home, 'start', '--within', '30');
  assert.deepEqual([refused.status, refused.code, refused.device], [1, 'soul-connected', 'studio laptop'], JSON.stringify(refused));
  assert.match(refused.fix, /--force/);
  assert.equal(d.state.revoked, undefined, 'the other device keeps it');
  // --force (before or after the creator) asks afresh with force, kept in pairing.json, and god start resumes it.
  const asked = await god(home, 'pair', d.url, '--force', '--creator', GRANT);
  assert.deepEqual([asked.status, asked.code], [0, 'BCDF-GHJ2'], JSON.stringify(asked));
  assert.equal(d.state.requests[1].force, true);
  assert.equal(JSON.parse(readFileSync(join(home, 'pairing.json'), 'utf8')).force, true);
  const started = await god(home, 'start', '--within', '30');
  assert.deepEqual([started.status, started.step], [0, 'approved'], JSON.stringify(started));
  assert.equal(d.state.revoked, 'studio laptop', 'the other device\'s token is revoked');
  assert.match(readFileSync(join(home, 'credentials.json'), 'utf8'), /"c_/);
});

test('with no request and no creator, a verb or god start is refused pairing-none, saying to pair first', async () => {
  const home = join(root, 'none', '.souls');
  const none = await god(home, 'visitors');
  assert.deepEqual([none.status, none.code], [1, 'pairing-none']);
  assert.match(none.fix, /pair first/);
  assert.equal((await god(home, 'start')).code, 'pairing-none');
});
