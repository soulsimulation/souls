// #5766: a slide on a screen or board: an entry's text field (a board's `page`, a lecture's `slide`) shown on a text
// face (creator-kinds.ts `textFaces`). The words come from a Soul, so they are untrusted: plain text only, drawn with
// canvas fillText (never HTML), capped in length, control characters dropped; nothing in them is loaded or followed.
// The first line is the title, up to SLIDE_LIMITS.lines more lines below it. An empty field is a dark (or blank) face.

export const SLIDE_LIMITS = Object.freeze({ chars: 600, lines: 5, lineChars: 60 });
export type Slide = { title: string; lines: string[] };

const cut = (s: string) => (s.length > SLIDE_LIMITS.lineChars ? `${s.slice(0, SLIDE_LIMITS.lineChars - 1).trimEnd()}…` : s);

/** A text field's words as a slide: its title and lines, capped; null when there is nothing to show. */
export function slideOf(words: unknown): Slide | null {
  if (typeof words !== 'string') return null;
  // A line ends at a line break or at `|`: a Soul's command line carries one line (`slide=Tides | Twice a day`).
  const lines = words.slice(0, SLIDE_LIMITS.chars).split(/\r\n?|\n|\|/)
    // control and format characters (bidi overrides, zero-width) are dropped; a tab is a space
    .map((l) => l.replace(/\t/g, ' ').replace(/[\u0000-\u001f\u007f-\u009f​-‏‪-‮⁦-⁩﻿]/g, '').replace(/\s+/g, ' ').trim())
    .filter(Boolean);
  if (!lines.length) return null;
  return { title: cut(lines[0]), lines: lines.slice(1, 1 + SLIDE_LIMITS.lines).map(cut) };
}

type Face = { w: number; h: number; bg?: string; ink?: string; off?: string };

/** Draws a slide (or the empty face) on a canvas sized to the face: the title large across the top, a rule under it,
 *  the lines below; each shrinks until it fits the width. */
export function drawSlide(canvas: HTMLCanvasElement, slide: Slide | null, f: Face): void {
  const ch = 512, cw = Math.max(256, Math.min(2048, Math.round(ch * (f.w / Math.max(f.h, 0.05)))));
  canvas.width = cw; canvas.height = ch;
  const g = canvas.getContext('2d');
  if (!g) return;
  g.fillStyle = slide ? f.bg ?? '#f4f1e8' : f.off ?? '#101418';
  g.fillRect(0, 0, cw, ch);
  if (!slide) return;
  const ink = f.ink ?? '#1d2a3a', pad = Math.round(cw * 0.06), room = cw - 2 * pad;
  const fit = (text: string, size: number, weight: string, width = room) => {
    let s = size;
    g.font = `${weight} ${s}px 'Helvetica Neue', Arial, sans-serif`;
    while (s > 14 && g.measureText(text).width > width) { s -= 2; g.font = `${weight} ${s}px 'Helvetica Neue', Arial, sans-serif`; }
    return s;
  };
  g.fillStyle = ink; g.textBaseline = 'alphabetic';
  const many = slide.lines.length;
  const titleSize = fit(slide.title, many ? 76 : 96, '700');
  g.textAlign = many ? 'left' : 'center';
  const titleY = many ? pad + titleSize : ch / 2 + titleSize / 3;
  g.fillText(slide.title, many ? pad : cw / 2, titleY);
  if (!many) return;
  g.fillRect(pad, titleY + 18, room, 5);
  const top = titleY + 36, step = Math.min(66, (ch - pad / 2 - top) / many), size = Math.floor(step * 0.72);
  slide.lines.forEach((l, i) => {
    const y = top + step * (i + 1) - (step - size) / 2;
    g.font = `500 ${size}px 'Helvetica Neue', Arial, sans-serif`;
    g.beginPath(); g.arc(pad + size * 0.25, y - size * 0.33, size * 0.12, 0, Math.PI * 2); g.fill();
    const s = fit(l, size, '500', room - size * 0.7);
    g.fillText(l, pad + size * 0.7, y - (size - s) / 2);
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
