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
