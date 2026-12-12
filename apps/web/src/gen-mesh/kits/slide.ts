// #5766: a slide on a screen or board: an entry's text field (a board's `page`, a lecture's `slide`) shown on a text
// face (creator-kinds.ts `textFaces`). The words come from a Soul, so they are untrusted: plain text only, drawn with
// canvas fillText (never HTML), capped in length, control characters dropped; nothing in them is loaded or followed.
// The first line is the title, up to SLIDE_LIMITS.lines more lines below it, each a bullet. An empty field is a dark
// (or blank) face. #7902: a line longer than the face wraps at a word (its rows under its bullet), the body's lines
// share one size, and what does not fit at the smallest size ends in an ellipsis (`laySlide`).

export const SLIDE_LIMITS = Object.freeze({ chars: 600, lines: 5, lineChars: 200, rows: 8, titleRows: 3, smallest: 14 });
export type Slide = { title: string; lines: string[] };

const cut = (s: string) => (s.length > SLIDE_LIMITS.lineChars ? `${s.slice(0, SLIDE_LIMITS.lineChars - 1).trimEnd()}…` : s);

/** A text field's words as a slide: its title and lines, capped; null when there is nothing to show. */
export function slideOf(words: unknown): Slide | null {
  if (typeof words !== 'string') return null;
  // A line ends at a line break or at `|`: a Soul's command line carries one line (`slide=Tides | Twice a day`).
  const lines = words.slice(0, SLIDE_LIMITS.chars).split(/\r\n?|\n|\|/)
    // control and format characters (bidi overrides, zero-width) are dropped; a tab is a space
    .map((l) => l.replace(/\t/g, ' ').replace(/[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2066-\u2069\ufeff]/g, '').replace(/\s+/g, ' ').trim())
    .filter(Boolean);
  if (!lines.length) return null;
  return { title: cut(lines[0]), lines: lines.slice(1, 1 + SLIDE_LIMITS.lines).map(cut) };
}

/** How wide `text` is drawn at `px` in `weight` (the canvas's `measureText`; a stand-in in tests). */
export type Measure = (text: string, px: number, weight: string) => number;
/** A drawn row: its words, and whether it starts a line (its bullet) or carries one on. */
export type Row = { text: string; starts: boolean };
/** Where a slide's words go on a face `w` × `h` px: the title's rows at its size, the body's rows at one size, a row
 *  `step` apart; `indent` is how far a body row's words stand right of the bullet's column. */
export type Laid = { pad: number; title: { size: number; rows: string[] }; body: { size: number; step: number; indent: number; top: number; rows: Row[] } };

const FONT = (weight: string, px: number) => `${weight} ${px}px 'Helvetica Neue', Arial, sans-serif`;

/** `text` broken into rows no wider than `width` at `px`, at its words; a word wider than a row alone is broken
 *  between its characters. */
export function wrap(text: string, width: number, px: number, weight: string, measure: Measure): string[] {
  const rows: string[] = [];
  let row = '';
  for (const word of text.split(' ').filter(Boolean)) {
    const next = row ? `${row} ${word}` : word;
    if (measure(next, px, weight) <= width) { row = next; continue; }
    if (row) rows.push(row);
    row = word;
    while (measure(row, px, weight) > width && row.length > 1) {
      let k = row.length - 1;
      while (k > 1 && measure(row.slice(0, k), px, weight) > width) k--;
      rows.push(row.slice(0, k));
      row = row.slice(k);
    }
  }
  if (row) rows.push(row);
  return rows;
}

/** The last row ended with an ellipsis, as many characters dropped as it needs to stay within `width`. */
function ellipsis(text: string, width: number, px: number, weight: string, measure: Measure): string {
  let t = text.trimEnd();
  while (t && measure(`${t}…`, px, weight) > width) t = t.slice(0, -1).trimEnd();
  return `${t}…`;
}

/** The largest size from `largest` down to the smallest, in steps of 2 px, at which `lines` wrapped fit `rowsMost` rows
 *  of `lead` × size each within `height`; at the smallest size, the rows that fit, the last ended with an ellipsis.
 *  `width(px)` is a row's room at that size. */
function fitLines(lines: string[], o: { largest: number; height: number; rowsMost: number; lead: number; weight: string; width: (px: number) => number; measure: Measure }): { size: number; rows: Row[] } {
  const rowsAt = (px: number) => lines.flatMap((l) => wrap(l, o.width(px), px, o.weight, o.measure).map((text, i) => ({ text, starts: i === 0 })));
  const smallest = Math.min(SLIDE_LIMITS.smallest, o.largest);
  for (let px = o.largest; px > smallest; px -= 2) {
    const rows = rowsAt(px);
    if (rows.length <= o.rowsMost && rows.length * px * o.lead <= o.height) return { size: px, rows };
  }
  const rows = rowsAt(smallest), most = Math.max(1, Math.min(o.rowsMost, Math.floor(o.height / (smallest * o.lead))));
  if (rows.length <= most) return { size: smallest, rows };
  const kept = rows.slice(0, most), last = kept[most - 1];
  kept[most - 1] = { ...last, text: ellipsis(last.text, o.width(smallest), smallest, o.weight, o.measure) };
  return { size: smallest, rows: kept };
}

/** Where a slide's words go on a canvas `w` × `h` px (#7902): the title wraps, as large as fits (96 px alone, 76 px over
 *  lines), in at most SLIDE_LIMITS.titleRows rows over lines, or SLIDE_LIMITS.rows and the whole face alone; the body's lines share one size (at most 48 px), each wrapped at
 *  its words under its bullet, in at most SLIDE_LIMITS.rows rows; what does not fit at the smallest size ends in an
 *  ellipsis. */
export function laySlide(slide: Slide, w: number, h: number, measure: Measure): Laid {
  const pad = Math.round(w * 0.06), room = w - 2 * pad, many = slide.lines.length > 0;
  const titleLead = 1.15, bodyLead = 1 / 0.72;
  // alone, the title has the whole face: as many rows as the body would (#7902: a one-sentence event reads from afar)
  const title = fitLines([slide.title], { largest: many ? 76 : 96, height: many ? h * 0.34 : h - 2 * pad, rowsMost: many ? SLIDE_LIMITS.titleRows : SLIDE_LIMITS.rows,
    lead: titleLead, weight: '700', width: () => room, measure });
  const titleRows = title.rows.map((r) => r.text);
  const top = many ? pad + titleRows.length * title.size * titleLead + 36 : h;
  const height = Math.max(0, h - pad / 2 - top);
  const body = many
    ? fitLines(slide.lines, { largest: 48, height, rowsMost: SLIDE_LIMITS.rows, lead: bodyLead, weight: '500', width: (px) => room - px * 0.7, measure })
    : { size: 0, rows: [] };
  const step = body.rows.length ? Math.min(66, height / body.rows.length, body.size * bodyLead) : 0;
  return { pad, title: { size: title.size, rows: titleRows }, body: { size: body.size, step, indent: body.size * 0.7, top, rows: body.rows } };
}

type Face = { w: number; h: number; bg?: string; ink?: string; off?: string };

/** Draws a slide (or the empty face) on a canvas sized to the face as `laySlide` lays it: the title large across the
 *  top (centred when it is alone), a rule under it, the body's rows below, a bullet at each line's first. */
export function drawSlide(canvas: HTMLCanvasElement, slide: Slide | null, f: Face): void {
  const ch = 512, cw = Math.max(256, Math.min(2048, Math.round(ch * (f.w / Math.max(f.h, 0.05)))));
  canvas.width = cw; canvas.height = ch;
  const g = canvas.getContext('2d');
  if (!g) return;
  g.fillStyle = slide ? f.bg ?? '#f4f1e8' : f.off ?? '#101418';
  g.fillRect(0, 0, cw, ch);
  if (!slide) return;
  const measure: Measure = (text, px, weight) => { g.font = FONT(weight, px); return g.measureText(text).width; };
  const laid = laySlide(slide, cw, ch, measure), { pad, title, body } = laid, many = slide.lines.length > 0;
  g.fillStyle = f.ink ?? '#1d2a3a'; g.textBaseline = 'alphabetic';
  g.font = FONT('700', title.size);
  g.textAlign = many ? 'left' : 'center';
  const titleStep = title.size * 1.15;
  // alone, the title's rows stand in the middle of the face; over lines, from the top
  const first = many ? pad + title.size : (ch - title.rows.length * titleStep) / 2 + title.size * 0.85;
  title.rows.forEach((r, i) => g.fillText(r, many ? pad : cw / 2, first + i * titleStep));
  if (!many) return;
  g.textAlign = 'left';
  g.fillRect(pad, body.top - 18, cw - 2 * pad, 5);
  g.font = FONT('500', body.size);
  body.rows.forEach((r, i) => {
    const y = body.top + body.step * (i + 1) - (body.step - body.size) / 2;
    if (r.starts) { g.beginPath(); g.arc(pad + body.size * 0.25, y - body.size * 0.33, body.size * 0.12, 0, Math.PI * 2); g.fill(); }
    g.fillText(r.text, pad + body.indent, y);
  });
}

// The words each thing's text faces show, and the faces drawn, by thing and field. A slide is not the thing's state (no
// def or rebuild follows it): CreatorKinds hands the words here and each face draws them again on its own canvas.
type Shown = { redraw: (slide: Slide | null) => void; dispose: () => void };
const words = new Map<string, string | null>();
const shown = new Map<string, Shown>();
const at = (entity: string, field: string) => `${entity}\u0000${field}`;

/** The words a thing's text field shows now (null: empty), as CreatorKinds last handed them. */
export const wordsOf = (entity: string, field: string): string | null => words.get(at(entity, field)) ?? null;

/** A thing's text field as its node holds it (`texts[n]`, #5766): its words, null while they are unknown (the part's
 *  text file did not bring them: what was shown stays), or undefined when the field is empty. Its faces draw them. */
export function showText(entity: string, field: string, held: string | null | undefined): void {
  if (held !== null) showWords(entity, field, held ?? null);
}

/** A thing's text field's words changed (or were first read; null: empty): its faces draw them. */
export function showWords(entity: string, field: string, w: string | null): void {
  const k = at(entity, field);
  if (words.has(k) && words.get(k) === w) return;
  words.set(k, w);
  for (const [key, s] of shown) if (key.startsWith(`${k}\u0000`)) s.redraw(slideOf(w));
}

/** A face drawn for a thing's field (its `index`th): replaces the one that thing's last build drew there, which lets
 *  go of its picture. It draws the field's words now. */
export function faceShows(entity: string, field: string, index: number, s: Shown): void {
  const key = `${at(entity, field)}\u0000${index}`;
  const old = shown.get(key);
  if (old && old !== s) old.dispose();
  shown.set(key, s);
  s.redraw(slideOf(wordsOf(entity, field)));
}

/** A thing left the world (the stream no longer holds it): its words go, and its faces let go of their pictures. */
export function forgetText(entity: string): void {
  const prefix = `${entity}\u0000`;
  for (const k of [...words.keys()]) if (k.startsWith(prefix)) words.delete(k);
  for (const [k, s] of [...shown]) if (k.startsWith(prefix)) { shown.delete(k); s.dispose(); }
}

/** The page left the world (or changed to another): every thing's words and faces go. */
export function forgetAllText(): void {
  for (const s of shown.values()) s.dispose();
  shown.clear(); words.clear();
}

/** How many words and faces are kept (for tests: nothing outlives its thing or its world). */
export const textHeld = (): { words: number; faces: number } => ({ words: words.size, faces: shown.size });
