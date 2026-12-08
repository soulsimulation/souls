// two-machines.sh's checks (#6537): through the one front address (the viewers' origin and the agents' relay of
// machine 1), for the world on each machine: an agent's socket signs in, a creator's call (`kinds`) answers, and a
// viewer reads the stream's head, with the cache headers the world's own machine gave. Then one measure: how long a
// read of the stream's head takes from the world's own origin and through the front, for the world on each machine.
//
//   node two-machines.mjs --pkg <replica pkg> --origin http://<front origin> --relay <host:port> --stats <origin stats file>
//     --world <name>=<its folder>=<its machine's own origin> ...
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const argv = process.argv.slice(2), all = (k) => argv.flatMap((a, i) => (a === `--${k}` ? [argv[i + 1]] : [])), opt = (k) => all(k)[0];
const wire = await import(pathToFileURL(join(opt('pkg'), 'replica.js')).href);
wire.initSync({ module: readFileSync(join(opt('pkg'), 'replica_bg.wasm')) });
const ORIGIN = opt('origin'), RELAY = opt('relay');
const worlds = all('world').map((w) => { const [name, dir, own] = w.split('='); return { name, dir, own }; });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** An agent's socket through the relay: hello, sign-in, the world's outcome. → the outcome frame's first words */
function signIn(name, token) {
  return new Promise((ok, fail) => {
    const ws = new WebSocket(`ws://${RELAY}/w/${name}/v2/ws`);
    ws.binaryType = 'arraybuffer';
    let step = 'hello';
    const timer = setTimeout(() => { ws.close(); fail(Error(`${name}: no sign-in outcome in 10 s (at ${step})`)); }, 10_000);
    ws.onopen = () => ws.send(wire.wireHello());
    ws.onmessage = (m) => {
      if (step === 'hello') { ws.send(wire.wireSignIn(token, new Uint8Array(), undefined)); step = 'outcome'; return; }
      const frame = wire.wireFrame(new Uint8Array(m.data));
      if (frame.split(' ')[0] !== 'outcome') return;
      clearTimeout(timer); ws.close(); ok(frame.split(' ').slice(0, 3).join(' '));
    };
    ws.onerror = () => { clearTimeout(timer); fail(Error(`${name}: the socket failed (at ${step})`)); };
    ws.onclose = (e) => { clearTimeout(timer); fail(Error(`${name}: the socket closed (at ${step}, ${e.code})`)); };
  });
}

const median = (xs) => xs.toSorted((a, b) => a - b)[Math.floor(xs.length / 2)], p95 = (xs) => xs.toSorted((a, b) => a - b)[Math.floor(xs.length * 0.95)];
async function timed(url, n) {
  const ms = [];
  for (let i = 0; i < n; i++) { const t = performance.now(); const r = await fetch(url); await r.arrayBuffer(); assert.equal(r.status, 200); ms.push(performance.now() - t); }
  return ms;
}

const report = [];
for (const w of worlds) {
  const token = readFileSync(join(w.dir, 'souls.tokens'), 'utf8').trim().split('\n')[0];
  // the bootstrap a client pairs from, at the front origin
  const boot = await (await fetch(`${ORIGIN}/w/${w.name}/v1/bootstrap`)).json();
  assert.equal(boot.world, w.name); assert.equal(boot.gateway, `/w/${w.name}/v2/ws`);
  // an agent's socket signs in
  const outcome = await signIn(w.name, token);
  // a creator's call: the world's kinds text, by a token of the world
  const kinds = await fetch(`http://${RELAY}/w/${w.name}/v2/kinds`, { headers: { authorization: `Bearer ${token}` } });
  const text = await kinds.text();
  assert.equal(kinds.status, 200, `${w.name}: kinds ${kinds.status} ${text}`); assert.ok(text.length > 0);
  assert.equal((await fetch(`http://${RELAY}/w/${w.name}/v2/kinds`)).status, 401, 'no token: the gateway refuses, through the relay');
  // a viewer reads the stream's head (the front door takes `/s` off before the origin)
  const head = `${boot.stream.slice(2)}pointer`;
  const front = await fetch(`${ORIGIN}${head}`), bytes = new Uint8Array(await front.arrayBuffer());
  const own = await fetch(`${w.own}${head}`); await own.arrayBuffer();
  assert.equal(front.status, 200, `${w.name}: the stream's head ${front.status}`); assert.ok(bytes.length > 0);
  for (const h of ['cache-control', 'content-type']) assert.equal(front.headers.get(h), own.headers.get(h), `${w.name}: ${h} as its own machine gives it`);
  assert.match(front.headers.get('etag'), /^"[0-9a-f]{64}"$/);
  // the world's history, by its route's path
  const live = await fetch(`${ORIGIN}${boot.history.slice(2)}live`); await live.arrayBuffer();
  const ownLive = await fetch(`${w.own}${boot.history.slice(2)}live`); await ownLive.arrayBuffer();
  assert.equal(live.status, ownLive.status, `${w.name}: its history's head as its own machine answers it`);
  console.log(`ok   ${w.name}: bootstrap; socket signed in (${outcome}); kinds ${text.length} bytes; stream head ${bytes.length} bytes, ${front.headers.get('cache-control')}; history head ${live.status}`);
  report.push({ w, head });
}

// The measure: 300 reads of the stream's head, one after another, at the world's own origin and through the front.
for (const { w, head } of report) {
  await timed(`${ORIGIN}${head}`, 20);
  const own = await timed(`${w.own}${head}`, 300), front = await timed(`${ORIGIN}${head}`, 300);
  console.log(`time ${w.name}: stream head, 300 reads: own origin median ${median(own).toFixed(2)} ms p95 ${p95(own).toFixed(2)} ms; through the front median ${median(front).toFixed(2)} ms p95 ${p95(front).toFixed(2)} ms`);
}
await sleep(1200);
const stats = JSON.parse(readFileSync(opt('stats'), 'utf8')).processes[0];
console.log(`gauge the front origin: passed to another machine ${stats.passed}, failed ${stats.passFailed}; from its own disk: pointer ${stats.pointer}`);
assert.ok(stats.passed > 300 && stats.passFailed === 0 && stats.pointer > 300);
console.log('two-machines: ok');
