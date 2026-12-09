// directory-remote.sh's checks (#6539): for a world on machine 2, through the directory at machine 1's listed address,
// an owner's message reaches its Soul's socket and its creator signs in (the session exchange); a connection to that
// address from an address the machines list does not name is refused, one from a listed machine is answered.
//
//   node directory-remote.mjs --pkg <replica pkg> --gateway <host:port> --directory <host:port> --loopback <host:port>
//     --token <a Soul's token> --stranger <an unlisted address> --machine2 <machine 2's address>
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { request } from 'node:http';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const argv = process.argv.slice(2), opt = (k) => argv[argv.indexOf(`--${k}`) + 1];
const wire = await import(pathToFileURL(join(opt('pkg'), 'replica.js')).href);
wire.initSync({ module: readFileSync(join(opt('pkg'), 'replica_bg.wasm')) });
const GATEWAY = opt('gateway'), DIRECTORY = opt('directory'), LOOPBACK = opt('loopback'), TOKEN = opt('token');

/** A GET of the directory at its listed address from `from` (a local address the connection is bound to). */
function from(local, path) {
  const [host, port] = DIRECTORY.split(':');
  return new Promise((ok, fail) => {
    const r = request({ host, port: Number(port), path, localAddress: local }, (res) => {
      let body = '';
      res.on('data', (d) => (body += d)).on('end', () => ok({ status: res.statusCode, body }));
    });
    r.on('error', fail).end();
  });
}

// A1: the Soul on machine 2 signs in at its gateway; an owner's message put in the directory reaches its socket.
const words = `a word from the owner ${Date.now()}`;
const heard = await new Promise((ok, fail) => {
  const ws = new WebSocket(`ws://${GATEWAY}/v2/ws`);
  ws.binaryType = 'arraybuffer';
  let step = 'hello';
  const timer = setTimeout(() => { ws.close(); fail(Error(`no message on the Soul's socket in 15 s (at ${step})`)); }, 15_000);
  ws.onopen = () => ws.send(wire.wireHello());
  ws.onmessage = async (m) => {
    if (step === 'hello') { ws.send(wire.wireSignIn(TOKEN, new Uint8Array(), undefined)); step = 'outcome'; return; }
    if (step === 'outcome' && typeof m.data !== 'string' && wire.wireFrame(new Uint8Array(m.data)).startsWith('outcome')) {
      step = 'mail';
      const put = await fetch(`http://${LOOPBACK}/v1/mailbox/put`, { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: TOKEN.split('.')[0], text: words }) });
      assert.equal(put.status, 200, `the owner's message is put: ${put.status} ${await put.text()}`);
      return;
    }
    if (typeof m.data === 'string' && m.data.includes(words)) { clearTimeout(timer); ws.close(); ok(m.data); }
  };
  ws.onerror = () => { clearTimeout(timer); fail(Error(`the Soul's socket failed (at ${step})`)); };
});
console.log(`ok   the owner's message reached the Soul on machine 2: ${heard.slice(0, 80)}`);

// A1: the creator signs in: the page's session exchanged at machine 2's gateway, which asks the directory on machine 1.
const ex = await fetch(`http://${GATEWAY}/v2/creator-token`, { method: 'POST', headers: { authorization: 'Bearer test:Ada' } });
const got = await ex.json();
assert.equal(ex.status, 200, `the creator's session exchange: ${ex.status} ${JSON.stringify(got)}`);
assert.match(got.grant, /^creator-/); assert.ok(got.token);
const other = await fetch(`http://${GATEWAY}/v2/creator-token`, { method: 'POST', headers: { authorization: 'Bearer test:Bob' } });
assert.equal(other.status, 403, 'another person is not the creator');
console.log(`ok   the creator signed in through machine 2's gateway (${got.grant.slice(0, 16)}…); another person refused`);

// A2: at the listed address, an unlisted source is refused by name; a listed machine is answered.
const stranger = await from(opt('stranger'), '/v1/account/now');
assert.equal(stranger.status, 403); assert.deepEqual(JSON.parse(stranger.body), { refused: 'not-a-listed-machine' });
const listed = await from(opt('machine2'), '/v1/worlds');
assert.equal(listed.status, 404, `a listed machine is answered, the gateways' paths alone: ${listed.status} ${listed.body}`);
assert.deepEqual(JSON.parse(listed.body), { refused: 'not-on-this-address' });
console.log(`ok   from ${opt('stranger')} (not listed): 403 not-a-listed-machine; from ${opt('machine2')} (machine 2): a path not a gateway's, 404 not-on-this-address`);
