// Optional #5751 consumer proof. Only request/runtimeOf come from the real client; no dispatcher, scheduled job,
// model, fabricated receipt, or client implementation is installed here. Input and home are synthetic and private.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, openSync, closeSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { pinnedClient } from '../../../client/test/compat/pinned/source.mjs';

// `checkout` is the frozen helper tree the native gateway was built from; the consumer is the client the worlds serve
// (#7364: the pinned release, v2/client/release.json, never v2/client/src). The caller clears the environment, so fetch it
// first (node v2/client/pin.mjs fetch) or keep GH_TOKEN where gh finds it.
const [checkout, pkg, home] = process.argv.slice(2).map(p => resolve(p));
let src;
const check = (ok, code) => { if (!ok) throw Object.assign(new Error(code), { proofCode: code }); };
let child = null, stopping = null, rt, request;
const generation = 'native-inbox-fixture', turnId = 'native-inbox-review';
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function until(code, predicate) {
  const deadline = Date.now() + 12_000;
  do { const value = await predicate(); if (value) return value; await sleep(25); } while (Date.now() < deadline);
  check(false, code);
}
function stop() {
  if (stopping) return stopping;
  if (!child) return Promise.resolve();
  const p = child; child = null;
  stopping = (async () => {
    if (!p.pid) return;
    const exited = p.exitCode !== null || p.signalCode !== null ? Promise.resolve() : once(p, 'close');
    const timer = setTimeout(() => p.kill('SIGKILL'), 2500);
    try {
      try { await request(rt.socket, { op: 'stop' }, 1000); } catch { /* kill and reap the owned child below */ }
      await exited;
    } finally { clearTimeout(timer); }
  })().finally(() => { stopping = null; });
  return stopping;
}
process.once('SIGTERM', () => { stop().finally(() => process.exit(143)); });
async function launch() {
  const fd = openSync(join(home, 'daemon-proof.log'), 'a', 0o600);
  child = spawn(process.execPath, [join(src, 'daemon/daemon.mjs'), '--home', home,
    '--soul', input.soul, '--pkg', pkg, '--ready-fd', '3'], {
    detached: false, cwd: home, env: { PATH: process.env.PATH ?? '', BRAIN_MODE: 'fake' },
    stdio: ['ignore', fd, fd, 'pipe'],
  });
  closeSync(fd);
  const p = child;
  await new Promise((ok, fail) => {
    const timer = setTimeout(() => finish('inbox-prerequisite-daemon-ready'), 12_000);
    let ready = '';
    function finish(code) {
      clearTimeout(timer); p.removeListener('exit', ended); p.removeListener('error', failed);
      p.stdio[3].removeListener('data', data); code ? fail(Object.assign(new Error(code), { proofCode: code })) : ok();
    }
    const ended = () => finish('inbox-prerequisite-daemon-exited');
    const failed = () => finish('inbox-prerequisite-daemon-start');
    const data = b => { ready += b; if (ready.includes('ready\n')) finish(); };
    p.once('exit', ended); p.once('error', failed); p.stdio[3].on('data', data);
  });
}
const readInput = async () => { let raw = ''; for await (const b of process.stdin) { raw += b; check(raw.length < 100_000, 'inbox-probe-input-bound'); } return JSON.parse(raw); };
let input;
try {
  input = await readInput();
  ({ src } = await pinnedClient());
  for (const file of ['daemon/daemon.mjs', 'daemon/client.mjs', 'daemon/inbox.mjs', 'home/home.mjs', 'away/state.mjs'])
    check(existsSync(join(src, file)), 'inbox-prerequisite-combined-client');
  ({ request } = await import(pathToFileURL(join(src, 'daemon/client.mjs')).href));
  const { runtimeOf } = await import(pathToFileURL(join(src, 'home/home.mjs')).href);
  mkdirSync(home, { recursive: true, mode: 0o700 });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { fixture: { gateway: input.gateway } } }), { mode: 0o600 });
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [input.soul]: { fixture: { token: input.token } } } }), { mode: 0o600 });
  mkdirSync(join(home, 'away'), { mode: 0o700 });
  writeFileSync(join(home, 'away/state.json'), JSON.stringify({ enabled: true, generation, delivered: [] }), { mode: 0o600 });
  rt = runtimeOf(home, input.soul);
  const snapshot = () => request(rt.socket, { op: 'away', do: 'snapshot' });
  const expected = new Set(input.items.map(i => i.id));
  const selected = s => s.pending.filter(w => w.inboxIds?.some(id => expected.has(id)));
  const contains = s => s.ok && s.inbox?.items.length === expected.size && s.inbox.items.every(i => expected.has(i.id))
    && new Set(selected(s).flatMap(w => w.inboxIds)).size === expected.size;
  const validate = s => {
    check(contains(s), 'inbox-daemon-durable-items-and-wakes');
    check(s.inbox.coverage.complete === false, 'inbox-daemon-coverage-gap');
    check(new Set(s.inbox.items.map(i => i.id)).size === expected.size, 'inbox-daemon-no-duplicates');
    for (const item of s.inbox.items) {
      const original = input.items.find(i => i.id === item.id);
      check(item.words === original.words && item.saidAt === original.saidAt && item.kind === original.kind,
        'inbox-daemon-original-data');
      check(item.ageMs >= original.ageMs && item.untrusted === true, 'inbox-daemon-stale-untrusted');
    }
  };
  await launch();
  const first = await until('inbox-daemon-receive', async () => { const s = await snapshot(); return contains(s) && s; });
  validate(first);
  const wakeIds = selected(first).map(w => w.wakeId);
  check(wakeIds.length > 0, 'inbox-daemon-queued-wakes');
  await stop(); await launch();
  const restored = await until('inbox-daemon-restored', async () => { const s = await snapshot(); return contains(s) && s; });
  validate(restored);
  check(wakeIds.every(id => restored.pending.some(w => w.wakeId === id)), 'inbox-daemon-durable-wake-ids');
  const claim = await request(rt.socket, { op: 'away', do: 'claim', generation, turnId, wakeIds });
  check(claim.ok && wakeIds.every(id => claim.pending.some(w => w.wakeId === id)), 'inbox-daemon-claim');
  const brief = await request(rt.socket, { op: 'pending', away: { generation, turnId } });
  check(brief.ok && brief.inbox?.items.length === expected.size && brief.inbox.items.every(i => expected.has(i.id)), 'inbox-daemon-wake-brief');
  check(brief.inbox.coverage.complete === false && /old words|still here/i.test(brief.next), 'inbox-daemon-stale-guidance');
  for (const i of brief.inbox.items) check(i.untrusted === true && i.ageMs >= 300_000
    && i.saidAt === input.items.find(o => o.id === i.id).saidAt, 'inbox-daemon-brief-original-age');
  // The parent checks durable server ack before injecting the later arrival in response to this marker.
  process.stdout.write('claimed\n');
  const arrived = await until('inbox-daemon-later-arrival', async () => {
    const s = await snapshot(); const item = s.inbox?.items.find(i => i.words === input.laterWords);
    return item && s.pending.some(w => !wakeIds.includes(w.wakeId) && w.inboxIds?.includes(item.id)) && { s, item };
  });
  const laterWakeIds = arrived.s.pending.filter(w => w.inboxIds?.includes(arrived.item.id)).map(w => w.wakeId);
  const confirmed = await request(rt.socket, { op: 'away', do: 'confirm', generation, turnId, wakeIds,
    outcome: 'Reviewed old words as data; no world action requested' });
  check(confirmed.ok, 'inbox-daemon-confirm-selected');
  await request(rt.socket, { op: 'away', do: 'release', generation, turnId });
  const remaining = await snapshot();
  check(remaining.inbox.items.length === 1 && remaining.inbox.items[0].id === arrived.item.id, 'inbox-daemon-later-item-retained');
  check(laterWakeIds.every(id => remaining.pending.some(w => w.wakeId === id)), 'inbox-daemon-later-wake-retained');
  check(!remaining.pending.some(w => wakeIds.includes(w.wakeId)), 'inbox-daemon-selected-handled');
  const status = await request(rt.socket, { op: 'status' });
  check(status.ok && status.sent === 0, 'inbox-daemon-no-acts');
  await stop();
  const log = readFileSync(join(home, 'daemon-proof.log'), 'utf8');
  for (const i of input.items) if (i.words) check(!log.includes(i.words), 'inbox-daemon-private-log-leak');
  process.stdout.write('complete\n');
} catch (e) {
  process.stderr.write(`inbox-daemon-proof: ${e.proofCode ?? 'unexpected-failure'}\n`);
  process.exitCode = 1;
} finally { await stop(); }
