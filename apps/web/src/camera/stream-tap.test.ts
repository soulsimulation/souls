// #5366: Broadcast has one path; `?camera=old` keeps the old Follow only, and the stream is always handed to the camera.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const at = (search: string) => { (globalThis as { location?: unknown }).location = { search }; };
type Listener = (e: MessageEvent) => void;
const reader = () => { const ls: Listener[] = []; return { addEventListener: (_: 'message', f: Listener) => { ls.push(f); }, send: (data: unknown) => { for (const f of ls) f({ data } as MessageEvent); } }; };

test('?camera=old changes Follow only; ?broadcast=old is no flag', async () => {
  const tap = await import('./stream-tap.ts');
  assert.equal('newBroadcast' in tap, false);
  at('?broadcast=old');
  assert.equal(tap.newCamera(), true);
  at('?camera=old');
  assert.equal(tap.newCamera(), false);
  delete (globalThis as { location?: unknown }).location;
});

test('with ?camera=old and the camera log, the stream reaches both takers, kept messages first', async () => {
  at('?camera=old&camera-log=1');
  const { watchCameraStream, takeCameraStream } = await import('./stream-tap.ts');
  const r = watchCameraStream(reader());
  r.send({ t: 'snapshot', s: 1 }); r.send({ t: 'tick' }); r.send({ t: 'part', p: 2 });
  const a: [string, boolean][] = [], b: [string, boolean][] = [];
  takeCameraStream((m, fresh) => a.push([m.t, fresh]));
  r.send({ t: 'part', p: 3 });
  takeCameraStream((m, fresh) => b.push([m.t, fresh]));
  r.send({ t: 'part', p: 4 });
  assert.deepEqual(a, [['snapshot', true], ['part', false], ['part', false], ['part', false]]);
  assert.deepEqual(b, [['snapshot', true], ['part', false], ['part', false], ['part', false]], 'the second taker is given what came before it');
  delete (globalThis as { location?: unknown }).location;
});
