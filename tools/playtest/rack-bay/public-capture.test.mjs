import assert from 'node:assert/strict';
import test from 'node:test';
import {observePlayer} from './public-capture.mjs';

test('public capture reads the exact player snapshot without issuing commands or altering bytes', () => {
  class Player {
    snapshot() { return new Uint8Array([1, 2, 3]); }
    play(bytes) { return bytes.length; }
  }
  const capture = observePlayer(Player);
  assert.throws(() => capture.read(), /not observed/);
  const player = new Player();
  assert.equal(player.play(new Uint8Array([8, 9])), 2);
  assert.deepEqual(capture.read(), new Uint8Array([1, 2, 3]));
  capture.close();
});

test('incremental public capture retains baseline, parts and handoff in order exactly once', async () => {
  const {observePublicStream} = await import('./public-capture.mjs');
  class Player {
    static fromBaseline() { return new Player(); }
    play() { return 'played'; }
    playDeferred() { return 'deferred'; }
    cross() {}
    verify() {}
  }
  const capture = observePublicStream(Player);
  const player = Player.fromBaseline(new Uint8Array([1]), new Uint8Array([2]));
  assert.equal(player.play(new Uint8Array([3])), 'played');
  player.cross('04', '05'); player.playDeferred(new Uint8Array([6])); player.verify();
  assert.deepEqual(capture.drain(), [
    {op: 'baseline', header: '01', baseline: '02'}, {op: 'part', bytes: '03', deferred: false},
    {op: 'cross', generation: '04', digest: '05'}, {op: 'part', bytes: '06', deferred: true}, {op: 'verify'},
  ]);
  assert.deepEqual(capture.drain(), []);
  capture.close();
});
