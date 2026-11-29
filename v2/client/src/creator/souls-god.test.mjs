// E203 (#5425): souls-god's help gives each construction part's footprint as it rests (a frame lies flat, its top
// along +x; a beam, a 2x4 and a sheet as drawn) and a row that clears it. Each footprint is the part's entry's bounds
// as it rests, and four placed by that row (`place --row 4 --gap g`, the spots opsOf sends) or that grid (`--grid 2x2
// --gap gx,gz`) do not overlap.

import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { opsOf } from './souls-god.mjs';

const HERE = new URL('.', import.meta.url);
const KINDS = new URL('../../../../content/kinds/construction/', HERE);
const PARTS = ['mars:rack_upright', 'mars:rack_upright_12ft', 'mars:deck_beam', 'mars:two_by_four', 'mars:plywood_sheet'];

test('the help gives a row and a grid for each construction part that lay four side by side, as each rests', () => {
  const help = readFileSync(new URL('souls-god.mjs', HERE), 'utf8').split('\n').filter((l) => l.startsWith('//'));
  for (const kind of PARTS) {
    const line = help.find((l) => l.includes(` ${kind} `));
    assert.ok(line, `a help line for ${kind}`);
    const m = /lies along (x|z), ([\d.]+) by ([\d.]+) m\s+--row 4( --along z)? --gap ([\d.]+) \| --grid 2x2 --gap ([\d.]+,[\d.]+)$/.exec(line);
    assert.ok(m, `${kind}: footprint, row and grid in the help: ${line}`);
    const [, along, sx, sz, alongZ, gap, grid] = m;
    // As it rests: a kind raised about its foot (a frame) lies with its height along x and its width along z.
    const e = JSON.parse(readFileSync(new URL(`${kind.slice(5)}.json`, KINDS), 'utf8'));
    const [w, h, d] = e.geometry.bounds_mm;
    const raised = e.points?.foot?.at_mm?.every((v) => v === 0) && h >= w && h >= d;
    const [x, z] = raised ? [h, w] : [w, d];
    assert.deepEqual([Number(sx), Number(sz)], [x, z].map((v) => Math.round(v / 10) / 100), `${kind}: its footprint as it rests`);
    assert.equal(along, x >= z ? 'x' : 'z', `${kind}: lies along its longer side`);
    const box = ([px, , pz]) => [px - x / 2, px + x / 2, pz - z / 2, pz + z / 2];
    for (const [how, words] of [['row', ['--row', '4', '--gap', gap, ...(alongZ ? ['--along', 'z'] : [])]], ['grid', ['--grid', '2x2', '--gap', grid]]]) {
      const spots = opsOf('place', [kind, '--in', 'g', '--at', '0,0,0', ...words]).map((o) => o.at);
      assert.equal(spots.length, 4);
      for (let i = 0; i < 4; i++)
        for (let j = i + 1; j < 4; j++) {
          const [a, b] = [box(spots[i]), box(spots[j])];
          assert.ok(!(a[0] < b[1] && b[0] < a[1] && a[2] < b[3] && b[2] < a[3]), `${kind}: ${how} ${i + 1} and ${j + 1} overlap: ${words.join(' ')}`);
        }
    }
  }
});
