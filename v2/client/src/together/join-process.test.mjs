// #5896: public CLI process and existing daemon socket boundary, using production copy planning.
// The socket fixture records every mutating request; integrated daemon/world proof is separate.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createServer } from 'node:net';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { atSocket, runtimeOf } from '../home/home.mjs';
import { joinPlan, openNear, toJoinLines } from './join.mjs';

const cli = fileURLToPath(new URL('../cli/souls.mjs', import.meta.url));
const root = fileURLToPath(new URL('../../../../../.local/normal-build-process/', import.meta.url));
const id = n => `${'ab'.repeat(16)}-${n}`;
const [ground, body, other, assembly, activity] = [1, 2, 3, 4, 5].map(id);
const readKind = name => JSON.parse(readFileSync(new URL(`../../../../content/kinds/construction/${name}.json`, import.meta.url), 'utf8'));
mkdirSync(root, { recursive: true });

async function fixture(t, { ordinary = null, refused = null, unavailable = null } = {}) {
  const home = mkdtempSync(join(root, 'case-')), seen = [], mutations = [];
  const rt = runtimeOf(home, 's_build');
  const carry = readKind('carry'), plan = readKind('rack_bay');
  carry.state = { member_steps: { default: 'assembly' } };
  const kind = ordinary === 'dance' ? 'example:dance' : carry.kind;
  const rows = new Map([
    [ground, { id: ground, kind: 'eden:ground' }],
    [body, { id: body, kind: 'souls:body', soul: 's_build', parent: ground, pos: [0, 0, 0] }],
    [other, { id: other, kind: 'souls:body', parent: ground, pos: [6e6, 0, 0] }],
    [assembly, { id: assembly, kind: plan.kind, name: 'prepared assembly', parent: ground, pos: [3e6, 0, 0] }],
    [activity, { id: activity, kind: `${kind}_activity`, parent: ordinary ? ground : assembly, pos: [3e6, 0, 0], started: false,
      members: ordinary ? [{ role: ordinary === 'dance' ? 'example:lead' : 'mars:front', body: other }] : [] }],
  ]);
  const kinds = { [carry.kind]: carry, [plan.kind]: plan };
  const roles = ordinary === 'dance' ? [{ role: 'example:lead', most: 1 }, { role: 'example:partner', most: 7 }]
    : [{ role: 'mars:front', most: 1 }, { role: 'mars:back', most: 1 }, { role: 'mars:side', most: 4 }];
  const ctx = { kinds, mine: ['s_build', body], me: body, served: { activities: [{ kind, roles }] },
    entryOf: r => kinds[r?.entry ?? r?.kind], at: k => rows.get(k)?.pos ? { pos: rows.get(k).pos } : null,
    metres: k => rows.get(k)?.pos ? rows.get(k).pos[0] / 1e6 : undefined };
  const records = new Map();
  let sequence = 0;
  const sent = (req, verb) => {
    mutations.push({ req, verb });
    const seq = ++sequence;
    records.set(seq, { polls: 0, req });
    return { ok: true, sequence: seq };
  };
  const respond = req => {
    if (req.op === 'status') return { ok: true, soul: 's_build' };
    if (req.op === 'look') return { ok: true, to_join: toJoinLines(openNear(rows, ctx), [], { nameOf: k => rows.get(k)?.name ?? k }) };
    if (req.op === 'join' && req.step === 'plan') return unavailable ? { ok: false, code: unavailable } : (() => {
      const p = joinPlan(rows, req, ctx); return p.code ? { ok: false, ...p } : { ok: true, ...p };
    })();
    if (req.op === 'act') return sent(req, req.verb ?? req.acts[0].split(':')[0]);
    if (req.op === 'carry') return sent(req, `carry:${req.do}`);
    if (req.op === 'join' && req.step === 'take') return sent(req, 'activity:join');
    if (req.op === 'join' && req.step === 'start') return sent(req, 'activity:start');
    if (req.op === 'receipt') {
      const r = records.get(req.sequence);
      if (!r) return { ok: false, code: 'unknown-receipt' };
      const answers = ++r.polls === 1 ? [{ answer: 'accepted' }]
        : refused ? [{ answer: 'refused', reason: refused, detail: 'world refused' }] : [{ answer: 'receipt', entries: ['world-entry'] }];
      if (r.polls > 1 && !refused && (r.req.verb === 'activity:join' || r.req.step === 'take')) {
        const row = rows.get(activity);
        if (!row.members.some(m => m.body === body)) row.members.push({ role: 'mars:front', body, soul: 's_build' });
      }
      return { ok: true, receipt: { sequence: req.sequence, answers } };
    }
    return { ok: false, code: 'unexpected-request' };
  };
  const server = createServer(socket => {
    let buffer = '';
    socket.on('data', bytes => {
      buffer += bytes;
      if (!buffer.includes('\n')) return;
      const req = JSON.parse(buffer.split('\n')[0]); seen.push(req);
      socket.end(JSON.stringify(respond(req)) + '\n');
    });
  });
  await new Promise(resolve => atSocket(rt.socket, path => server.listen(path, resolve)));
  t.after(async () => { await new Promise(resolve => server.close(resolve)); rmSync(home, { recursive: true, force: true }); });
  return { seen, mutations, records, run: args => new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [cli, ...args, '--soul', 's_build'], {
      cwd: home, env: { PATH: process.env.PATH, BRAIN_MODE: 'fake', SOULS_HOME: home, DATA_DIR: join(home, 'data'), TMPDIR: home },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let out = '', err = '';
    child.stdout.on('data', bytes => { out += bytes; }); child.stderr.on('data', bytes => { err += bytes; });
    child.on('error', reject);
    child.on('exit', () => { try { resolve(JSON.parse(out.trim().split('\n').at(-1))); } catch { reject(new Error(`CLI returned no JSON: ${err}`)); } });
  }) };
}

test('#5896 process: discover an empty build, join once through accepted to receipt, and reject a repeated join', async t => {
  const f = await fixture(t);
  const before = await f.run(['look']);
  assert.match(before.to_join[0], /0 members.*0 of 6 places filled/);
  const answer = await f.run(['join', activity]);
  assert.equal(answer.phase, 'done'); assert.equal(answer.joined, activity);
  assert.equal(answer.receipt.answers.at(-1).answer, 'receipt');
  assert.deepEqual(f.mutations.map(x => x.req), [{ op: 'act', verb: 'activity:join', target: activity, params: { 1: 'souls:any' } }]);
  assert.ok(f.records.get(1).polls >= 3, 'accepted was read before the final receipt');
  assert.equal((await f.run(['join', activity])).code, 'already-member');
  assert.equal(f.mutations.length, 1);
});

test('#5896 process: a world refusal sends one join and no retry or start', async t => {
  const f = await fixture(t, { refused: 'role-taken' });
  const answer = await f.run(['join', activity]);
  assert.equal(answer.ok, false); assert.equal(answer.code, 'role-taken'); assert.equal(answer.joined, false);
  assert.equal(f.mutations.length, 1); assert.equal(f.mutations[0].verb, 'activity:join');
});

test('#5896 process: an unavailable activity sends no intent', async t => {
  const f = await fixture(t, { unavailable: 'activity-full' });
  assert.equal((await f.run(['join', activity])).code, 'activity-full');
  assert.deepEqual(f.mutations, []);
});

for (const ordinary of ['carry', 'dance']) test(`#5896 process: ordinary ${ordinary} keeps its walk, join and start sequence`, async t => {
  const f = await fixture(t, { ordinary });
  assert.equal((await f.run(['join', activity])).ok, true);
  assert.deepEqual(f.mutations.map(x => x.verb), ['walk', 'activity:join', 'activity:start']);
});
