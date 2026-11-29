// The scorer finds the scene's subject whatever look letter the page gave its body (#5340: walk-u-turn-lm's Little
// Martian body is drawn as `v2_<hex>_0_c`, so its log scored no subject at all).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { bodyKey, scoreLog } from './score.mjs';

const FRAME = ['t', 'dt', 'tick', 'ex', 'ey', 'ez', 'lx', 'ly', 'lz', 'fov', 'aspect', 'mode', 'user', 'shot', 'reason', 'high', 'cut', 'cost', 'sky', 'blocked', 'n'];
const SUBJECT = ['id', 'px', 'py', 'pz', 'fx', 'fz', 'hx', 'hy', 'hd', 'tx', 'ty', 'td', 'bx', 'by', 'hh', 'th', 'riding', 'indoors'];
const HEX = 'e58f0640e07bc421002342edc8e22488';
const scene = { id: 'walk-u-turn-lm', shape: 'landscape', camera: { mode: 'follow', subject: 'a' } };

/** A followed Soul walking along +x under a camera 6 m behind and 3 m up, one frame each 50 ms. */
function log(pageId) {
  const rows = [];
  for (let i = 0; i < 40; i++) {
    const x = i * 0.1;
    rows.push([i * 50, 50, i, x - 6, 3, 0, x, 1, 0, 45, 1.778, 1, 0, 0, 0, 0, 0, 0.3, 0, 0, 1,
      0, x, 0, 0, 1, 0, 0, 0.3, 6, 0, 0.1, 6, 0, -0.2, 0, 0, 0, 0]);
  }
  return { format: 'camera-reel-log/1', frame: FRAME, subject: SUBJECT, shots: ['follow'], reasons: [''], bodies: [pageId], every: 5, dropped: 0, rows, scene: scene.id, variant: 'old', bodies_by_seat: { a: `${HEX}-0` } };
}

test('the page\'s body id with or without a look letter maps to the Soul client\'s id', () => {
  for (const id of [`v2_${HEX}_0`, `v2_${HEX}_0_a`, `v2_${HEX}_0_b`, `v2_${HEX}_0_c`]) assert.equal(bodyKey(id), `${HEX}-0`, id);
  assert.equal(bodyKey(`${HEX}-0`), `${HEX}-0`);
});

test('a followed Soul drawn with look c (a Little Martian) is the subject of every frame, like look b', () => {
  for (const letter of ['b', 'c']) {
    const card = scoreLog(log(`v2_${HEX}_0_${letter}`), scene);
    assert.equal(card.left['no-subject'], 0, letter);
    assert.equal(card.valid, card.frames, letter);
    assert.ok(Number.isFinite(card.measures.overhead.value), letter);
  }
});
