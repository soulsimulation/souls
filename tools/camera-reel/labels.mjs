// The camera reel's labels (#5342 follow-up): takes are recorded raw, and the variant's name and the scene's timecode
// are burned in only where clips are put together (a side-by-side, a sheet). ffmpeg here may have no fonts (no
// drawtext, #1645), so Chromium draws the name chips and one strip of glyphs (0–9 : .) once, and ffmpeg crops the
// timecode's digits out of that strip for each frame by its time.
import { join } from 'node:path';
import { REPO_ROOT } from '../lib/paths.mjs';
import { resolvePlaywright } from '../playtest/lib/platform.mjs';

/** One glyph cell of the timecode strip, px. */
export const GLYPH = { w: 11, h: 22 };
const GLYPHS = '0123456789:.';

async function chromium() {
  const pw = resolvePlaywright({ serverRoot: REPO_ROOT });
  if (!pw) throw Error('Playwright not found: run `pnpm install --frozen-lockfile`');
  return pw.chromium;
}

const esc = (t) => String(t).replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);
const FONT = 'font:600 16px/1 ui-monospace,Menlo,Consolas,monospace;color:#fff';

/** Draws one chip per text (`<dir>/chip-<i>.png`) and the glyph strip (`<dir>/glyphs.png`). → {chips: [file], glyphs} */
export async function renderLabels(texts, dir) {
  const browser = await (await chromium()).launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 800, height: 60 } });
    const chips = [];
    for (const [i, text] of texts.entries()) {
      await page.setContent(`<style>html,body{margin:0;background:transparent}b{${FONT};display:inline-block;padding:6px 10px;border-radius:6px;background:rgba(0,0,0,.6)}</style><b>${esc(text)}</b>`);
      const file = join(dir, `chip-${i}.png`);
      await page.locator('b').screenshot({ path: file, omitBackground: true });
      chips.push(file);
    }
    await page.setContent(`<style>html,body{margin:0;background:transparent}body{display:flex}i{${FONT};font-style:normal;width:${GLYPH.w}px;height:${GLYPH.h}px;display:flex;align-items:center;justify-content:center}</style>${[...GLYPHS].map((g) => `<i>${g}</i>`).join('')}`);
    const glyphs = join(dir, 'glyphs.png');
    await page.screenshot({ path: glyphs, omitBackground: true, clip: { x: 0, y: 0, width: GLYPHS.length * GLYPH.w, height: GLYPH.h } });
    return { chips, glyphs };
  } finally { await browser.close(); }
}

/** ffmpeg inputs for a still image looped at 25 fps (its `t` then runs with the clip's). */
export const stillInput = (file) => ['-loop', '1', '-framerate', '25', '-i', file];

/** Filter graph lines that put chips on `src` (each `{input, x, y}`) and the timecode m:ss.d (from the glyph strip at
 *  input `glyphs`, looped, its `t` the clip's, plus `offset` seconds) at the bottom left. Chips are single images: they
 *  hold their one frame. Ends in `[out]`. */
export function labelGraph(src, { chips = [], glyphs, offset = 0, out = 'out', tag = 'l' }) {
  const lines = [], { w, h } = GLYPH;
  let cur = src;
  chips.forEach((c, i) => { lines.push(`${cur}[${c.input}:v]overlay=x=${c.x}:y=${c.y}[${tag}c${i}]`); cur = `[${tag}c${i}]`; });
  // m : s s . d — the digit index for each place (a constant for ':' and '.')
  const T = offset ? `(t+${offset})` : 't';
  const places = [`floor(${T}/60)`, 10, `floor(mod(${T},60)/10)`, `floor(mod(${T},10))`, 11, `floor(mod(${T}*10,10))`];
  const x0 = 12, pad = 6;
  lines.push(`${cur}drawbox=x=${x0 - pad}:y=ih-${h + 12 + pad}:w=${places.length * w + 2 * pad}:h=${h + 2 * pad}:color=black@0.6:t=fill[${tag}b]`);
  cur = `[${tag}b]`;
  lines.push(`[${glyphs}:v]split=${places.length}${places.map((_, i) => `[${tag}g${i}]`).join('')}`);
  places.forEach((p, i) => {
    const nx = i === places.length - 1 ? `[${out}]` : `[${tag}t${i}]`;
    lines.push(`[${tag}g${i}]crop=w=${w}:h=${h}:x='${typeof p === 'number' ? p : `mod(${p},10)`}*${w}':y=0[${tag}d${i}]`,
      `${cur}[${tag}d${i}]overlay=x=${x0 + i * w}:y=H-${h + 12}:shortest=1${nx}`);
    cur = nx;
  });
  return lines;
}
