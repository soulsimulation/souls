// #5917: a profile photo is made to fit before it is sent, and a refusal says what it means.
import { strict as assert } from 'node:assert';
import { existsSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { crc32, deflateSync } from 'node:zlib';
import { fitPhoto, fits, profileRefusal, resizers, sizeOf } from './photo.mjs';

const dir = mkdtempSync(join(tmpdir(), 'souls-5917-'));
after(() => rmSync(dir, { recursive: true, force: true }));

/** A PNG `w`×`h`, filled with noise so it does not compress (about 3 bytes a pixel). */
function png(w, h) {
  const chunk = (type, data) => {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type), data]), crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td));
    return Buffer.concat([len, td, crc]);
  };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
  let seed = 7;
  const rows = Buffer.alloc((w * 3 + 1) * h);
  for (let i = 0; i < rows.length; i++) rows[i] = i % (w * 3 + 1) === 0 ? 0 : (seed = (Math.imul(seed, 1103515245) + 12345) >>> 0) >>> 24;
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', head), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]);
}
/** A JPEG header only: SOI, an APP0, then a baseline frame header of `w`×`h`. */
const jpeg = (w, h) => Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8, h >> 8, h & 255, w >> 8, w & 255, 1, 1, 0x11, 0, 0xff, 0xd9]);

test('A4: sizes are read from PNG and JPEG headers', () => {
  assert.deepEqual(sizeOf(png(20, 10)), [20, 10]);
  assert.deepEqual(sizeOf(jpeg(640, 480)), [640, 480]);
  assert.equal(sizeOf(Buffer.from('GIF89a......')), null);
  assert.equal(fits(png(64, 64)), true);
  assert.equal(fits(jpeg(513, 10)), false);
});

test('A4: a photo that fits is sent as it is; a big one is resized by the first tool that can, and its scratch file is gone', async () => {
  const small = join(dir, 'small.png'); writeFileSync(small, png(32, 32));
  const kept = await fitPhoto(small, dir, { tools: [] });
  assert.equal(kept.resized, null);

  const big = join(dir, 'big.png'); writeFileSync(big, png(600, 300));
  const used = [];
  const broken = { name: 'broken', resize: () => { used.push('broken'); throw new Error('no'); } };
  // A resizer that only fits at a lower quality: the first try is too large in bytes.
  const shrink = { name: 'fake', resize: (file, out, q) => { used.push(q); writeFileSync(out, q > 72 ? png(500, 300) : jpeg(512, 256)); } };
  const fitted = await fitPhoto(big, dir, { tools: [broken, shrink] });
  assert.deepEqual(used, ['broken', 85, 72]);
  assert.deepEqual([fitted.resized.by, fitted.resized.from.side, fitted.resized.to.side], ['fake', [600, 300], [512, 256]]);
  assert.ok(fits(fitted.bytes));
  assert.deepEqual(readdirSync(join(dir, 'tmp')), [], 'the scratch photo is removed');
});

test('A4: with nothing here to shrink it, the refusal names the limits and what to do', async () => {
  const big = join(dir, 'huge.png'); writeFileSync(big, png(700, 700));
  await assert.rejects(fitPhoto(big, dir, { tools: [] }), (e) => e.code === 'profile-photo-too-big' && /256 KiB and 512×512/.test(e.message) && /700×700/.test(e.message));
  const text = join(dir, 'note.png'); writeFileSync(text, 'not a picture');
  await assert.rejects(fitPhoto(text, dir, { tools: [] }), (e) => e.code === 'profile-photo' && /neither PNG nor JPEG/.test(e.message));
  assert.ok(!existsSync(join(dir, 'tmp', `photo-${process.pid}.jpg`)));
});

test('A4: the resizers in order: sips on macOS, then ImageMagick when present, then the browser', () => {
  assert.deepEqual(resizers({ platform: 'darwin', which: () => false }).map((t) => t.name), ['sips', 'browser']);
  assert.deepEqual(resizers({ platform: 'linux', which: (c) => c === 'convert' }).map((t) => t.name), ['convert', 'browser']);
  assert.deepEqual(resizers({ platform: 'win32', which: () => true }).map((t) => t.name), ['magick', 'browser']);
});

test('A3: the directory\'s refusals keep their code and say what they mean', () => {
  assert.match(profileRefusal('body-too-big'), /too big to send/);
  assert.match(profileRefusal('request'), /not a login problem/);
  assert.match(profileRefusal('upload.size'), /over 256 KiB/);
  assert.match(profileRefusal('upload.texture-side'), /over 512 px/);
  assert.match(profileRefusal('picture-held'), /held for review/);
  assert.equal(profileRefusal('description'), null, 'other refusals keep their own words');
});
