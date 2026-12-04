// A profile photo made to fit (#5917). The directory takes a PNG or JPEG of at most 256 KiB and 512 px a side (the
// portrait limits in `crates/directoryd/src/pairing/souls.rs`). A bigger photo is resized and compressed here, on the
// owner's machine, before it is sent: with `sips` on macOS, else ImageMagick, else the headless browser `shoot` uses.
// Each writes only a scratch file under the home, removed when read. With none of them, the refusal says what fits.

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { Refused } from '../home/home.mjs';
import { findPlaywright, globalNodeModules } from '../shoot/shoot.mjs';

export const PHOTO_BYTES = 262_144;
export const PHOTO_SIDE = 512;
export const LIMITS = 'a PNG or JPEG of at most 256 KiB and 512×512 px';
const QUALITIES = [85, 72, 60, 45];

/** `png`, `jpeg` or null, from the file's first bytes. */
export function formatOf(b) {
  if (b.length > 8 && b.readUInt32BE(0) === 0x89504e47) return 'png';
  if (b.length > 3 && b[0] === 0xff && b[1] === 0xd8) return 'jpeg';
  return null;
}

/** `[width, height]` of a PNG or JPEG, or null when the header cannot be read. */
export function sizeOf(b) {
  const format = formatOf(b);
  if (format === 'png') return b.length >= 24 ? [b.readUInt32BE(16), b.readUInt32BE(20)] : null;
  if (format !== 'jpeg') return null;
  // The frame header (SOF0..SOF15, but not DHT, JPG or DAC) carries the size.
  for (let i = 2; i + 9 < b.length;) {
    if (b[i] !== 0xff) return null;
    const marker = b[i + 1];
    if (marker === 0xff) { i += 1; continue; }
    if (marker === 0xd8 || marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) { i += 2; continue; }
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) return [b.readUInt16BE(i + 7), b.readUInt16BE(i + 5)];
    i += 2 + b.readUInt16BE(i + 2);
  }
  return null;
}

/** Whether `b` already fits the directory's limits. */
export const fits = (b) => {
  const side = sizeOf(b);
  return !!formatOf(b) && b.length <= PHOTO_BYTES && !!side && side[0] <= PHOTO_SIDE && side[1] <= PHOTO_SIDE;
};

const has = (cmd) => { try { execFileSync(cmd, ['--version'], { stdio: 'ignore', timeout: 5_000 }); return true; } catch (e) { return e.code !== 'ENOENT' && e.status !== undefined; } };

/** The resizers this machine has, in order: each `(file, out, quality) => void` writes a JPEG of at most 512 px. */
export function resizers({ platform = process.platform, run = execFileSync, which = has } = {}) {
  const list = [];
  if (platform === 'darwin') list.push({ name: 'sips', resize: (file, out, q) => run('sips', ['-Z', String(PHOTO_SIDE), '-s', 'format', 'jpeg', '-s', 'formatOptions', String(q), file, '--out', out], { stdio: 'ignore', timeout: 30_000 }) });
  for (const magick of ['magick', 'convert']) {
    if (platform !== 'win32' || magick === 'magick') {
      if (which(magick)) { list.push({ name: magick, resize: (file, out, q) => run(magick, [file, '-auto-orient', '-resize', `${PHOTO_SIDE}x${PHOTO_SIDE}>`, '-strip', '-quality', String(q), `jpeg:${out}`], { stdio: 'ignore', timeout: 30_000 }) }); break; }
    }
  }
  list.push({ name: 'browser', resize: browserResize });
  return list;
}

/** The headless browser `shoot` uses draws the photo smaller on a canvas and saves it as a JPEG. */
async function browserResize(file, out, q) {
  const pw = findPlaywright([process.env.SOULS_PLAYWRIGHT, globalNodeModules()]);
  if (!pw) throw new Error('no browser');
  const browser = await pw.chromium.launch({ headless: true });
  try {
    const page = await browser.newPage();
    const b = readFileSync(file), data = `data:image/${formatOf(b)};base64,${b.toString('base64')}`;
    const jpeg = await page.evaluate(async ([src, side, quality]) => {
      const img = await createImageBitmap(await (await fetch(src)).blob());
      const k = Math.min(1, side / Math.max(img.width, img.height));
      const c = new OffscreenCanvas(Math.max(1, Math.round(img.width * k)), Math.max(1, Math.round(img.height * k)));
      c.getContext('2d').drawImage(img, 0, 0, c.width, c.height);
      const blob = await c.convertToBlob({ type: 'image/jpeg', quality: quality / 100 });
      return [...new Uint8Array(await blob.arrayBuffer())];
    }, [data, PHOTO_SIDE, q]);
    writeFileSync(out, Buffer.from(jpeg));
  } finally { await browser.close(); }
}

/**
 * The photo at `file`, made to fit: `{bytes, resized}` where `resized` is null for a photo that already fits, else
 * `{from: {bytes, side}, to: {bytes, side}, by}`. Refused `profile-photo` for a file that is not a PNG or JPEG, and
 * `profile-photo-too-big` when no resizer here could make it fit.
 */
export async function fitPhoto(file, home, { tools = resizers() } = {}) {
  const original = readFileSync(file);
  if (!formatOf(original)) throw new Refused('profile-photo', `the photo must be ${LIMITS}; this file is neither PNG nor JPEG`);
  if (fits(original)) return { bytes: original, resized: null };
  const scratch = join(home, 'tmp');
  mkdirSync(scratch, { recursive: true, mode: 0o700 });
  const out = join(scratch, `photo-${process.pid}.jpg`);
  const tried = [];
  try {
    for (const tool of tools) {
      for (const q of QUALITIES) {
        try { await tool.resize(file, out, q); } catch { tried.push(tool.name); break; }
        let made; try { made = readFileSync(out); } catch { tried.push(tool.name); break; }
        if (fits(made)) return { bytes: made, resized: { from: { bytes: original.length, side: sizeOf(original) }, to: { bytes: made.length, side: sizeOf(made) }, by: tool.name, quality: q } };
      }
    }
  } finally { rmSync(out, { force: true }); }
  const side = sizeOf(original);
  throw new Refused('profile-photo-too-big', `the photo is ${Math.ceil(original.length / 1024)} KiB${side ? `, ${side[0]}×${side[1]} px` : ''}; the page takes ${LIMITS}, and nothing on this machine could shrink it (tried ${[...new Set(tried)].join(', ') || 'nothing'}). Make it smaller and try again, or install Playwright: npm i -g playwright && npx playwright install chromium`);
}

/** What a directory refusal of a profile change means, in plain words. */
export function profileRefusal(code) {
  if (code === 'body-too-big') return `the photo is too big to send: the page takes ${LIMITS}`;
  if (code === 'request') return 'the directory could not read the request (an older directory cuts any body over 4 KB, so a photo there fails this way). This is not a login problem: profile uses the Soul\'s own token';
  if (code === 'upload.size') return `the photo is over 256 KiB; the page takes ${LIMITS}`;
  if (['upload.texture-side', 'upload.texture-pixels', 'upload.image-size'].includes(code)) return `the photo is over 512 px a side; the page takes ${LIMITS}`;
  if (['upload.image-format', 'upload.format', 'picture-format', 'picture'].includes(code)) return `the photo must be ${LIMITS}`;
  if (['upload.image-invalid', 'upload.invalid', 'upload.empty'].includes(code)) return 'the photo file is damaged or not a real PNG or JPEG';
  if (code === 'picture-held') return 'the photo was held for review; it is not shown';
  if (code === 'picture-rejected') return 'the photo was refused by the directory\'s check';
  if (code === 'unknown-token') return 'the directory does not know this Soul\'s token any more; adopt or pair it again';
  if (code === 'name-taken') return 'another Soul of this world has that name';
  return null;
}
