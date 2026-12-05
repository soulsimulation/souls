// K47 (#6181): an answer that fits an agent app's output window. Hermes Agent hands its turn only the last 2,000
// characters of a command's output; with a character budget (`--chars <n>` on a command, or the home's `output --chars
// <n>`, home/output.mjs), `next`, `look` and `act --wait` print their most important part first and fit the whole within
// it, saying what they left out and how to get it. With no budget, nothing here runs and the output is as it was.

/** The least budget taken: room for the answer's first facts and the note of what was left out. */
export const CHARS_LEAST = 500;
/** Parts of an answer that come last when it is cut: what the client adds beside the Soul's situation. */
const LAST = new Set(['update', 'news', 'help', 'client']);
const GET = 'the same command with --chars 0 prints all of it';

/** A budget as words give it: a number of characters at least CHARS_LEAST, 0 or `off` for none; null when it is wrong. */
export function charsOf(word) {
  if (word === 'off' || word === '0') return 0;
  return /^\d+$/.test(String(word ?? '')) && Number(word) >= CHARS_LEAST ? Number(word) : null;
}

/** `--chars <n>` taken out of a command's words: `{ argv, chars }` (chars undefined when not given, null when wrong). */
export function takeChars(argv) {
  const k = argv.indexOf('--chars');
  if (k < 0) return { argv, chars: undefined };
  return { argv: [...argv.slice(0, k), ...argv.slice(k + 2)], chars: charsOf(argv[k + 1]) };
}

const size = (v) => JSON.stringify(v).length;

/** The longest leading part of `value` (an array's first items, a string's start) for which `fits(part)` holds. */
function shrink(value, fits) {
  const whole = Array.isArray(value) ? value.length : typeof value === 'string' ? value.length : 0;
  const part = (n) => (Array.isArray(value) ? value.slice(0, n) : `${value.slice(0, n)}…`);
  let lo = 0, hi = whole - 1;
  while (lo < hi) { const mid = Math.ceil((lo + hi) / 2); if (fits(part(mid))) lo = mid; else hi = mid - 1; }
  return lo > 0 && fits(part(lo)) ? { value: part(lo), shown: lo } : null;
}

/**
 * One JSON answer `v` as the line it prints (without its newline), within `chars` characters when that is a budget.
 * Over it: the answer's parts in their order, the client's additions (`LAST`) after them, each kept whole while it
 * fits; a list or a text that does not keeps its start; what is left out is named in `cut`, with how to get it.
 */
export function fitAnswer(v, chars) {
  const whole = JSON.stringify(v);
  if (!chars || whole.length <= chars || !v || typeof v !== 'object' || Array.isArray(v)) return whole;
  const keys = Object.keys(v), order = [...keys.filter((k) => !LAST.has(k)), ...keys.filter((k) => LAST.has(k))];
  const out = {}, left = [];
  const cut = (more = []) => ({ chars, left: [...left, ...more], get: GET });
  // Each part is tried with every later one counted as left out, so naming them can never push the answer over.
  order.forEach((k, i) => {
    const later = order.slice(i + 1);
    const fits = (x) => size({ ...out, [k]: x, cut: cut(later) }) <= chars;
    if (fits(v[k])) { out[k] = v[k]; return; }
    const label = (shown) => (Array.isArray(v[k]) ? `${k}: ${shown} of ${v[k].length}` : `${k}: its start`);
    const part = Array.isArray(v[k]) || typeof v[k] === 'string'
      ? shrink(v[k], (x) => size({ ...out, [k]: x, cut: cut([label(v[k].length), ...later]) }) <= chars) : null;
    if (part) { out[k] = part.value; left.push(label(part.shown)); } else left.push(k);
  });
  return JSON.stringify({ ...out, cut: cut() });
}

/** `next`'s last line when its daemon left items out: how many of each kind, and that the next `next` hands them. */
export const cutLine = (chars, left) => ({ kind: 'cut', chars, left, get: 'not handed yet: the next `next` hands them, oldest first' });
const ISO = new Date(0).toISOString();
/** A line's characters as `next` prints it (cli/stream.mjs `next`: `v`, the Soul and the client's clock added). */
const printed = ({ n: _n, ...l }, soul) => JSON.stringify({ v: 1, ...l, soul, clientNowUtc: ISO }).length + 1;

/**
 * K47: which of a `next` read's handed lines fit `chars` as printed (the daemon's choice, daemon/next-queue.mjs
 * `cutToFit`): the owner's messages first, then the rest in the order handed (the queue's oldest first), while they
 * fit with room for the `cut` line; the first is kept even alone over it (its text is cut when printed, `fitLines`).
 * Returns `{ kept, cut, left }`: `cut` the lines to hand again, `left` their counts by kind (null when none).
 */
export function pickLines(lines, chars, soul) {
  if (!chars || lines.reduce((s, l) => s + printed(l, soul), 0) <= chars) return { kept: lines, cut: [], left: null };
  const ordered = [...lines.filter((l) => l.kind === 'mail'), ...lines.filter((l) => l.kind !== 'mail')];
  const worst = Object.fromEntries(lines.map((l) => [l.kind, lines.length]));
  let used = printed(cutLine(chars, worst), soul), k = 0;
  for (; k < ordered.length; k++) {
    const s = printed(ordered[k], soul);
    if (k > 0 && used + s > chars) break;
    used += s;
  }
  const cut = ordered.slice(k), left = {};
  for (const l of cut) left[l.kind] = (left[l.kind] ?? 0) + 1;
  return { kept: ordered.slice(0, k), cut, left: cut.length ? left : null };
}

/**
 * `next`'s printed lines (objects) as its text. Its daemon has already handed only what fits `chars` (pickLines), so
 * the text is over only when one line alone is (a very long message): that line keeps its start, cut as an answer is
 * (fitAnswer), and the item itself stays whole in the queue and in `pending`. No line is dropped here.
 */
export function fitLines(lines, chars) {
  const text = (ls) => ls.map((l) => JSON.stringify(l) + '\n').join('');
  const whole = text(lines);
  if (!chars || whole.length <= chars) return whole;
  const sizes = lines.map((l) => JSON.stringify(l).length), k = sizes.indexOf(Math.max(...sizes));
  const room = chars - (whole.length - sizes[k]) - 1;
  const fitted = lines.map((l, i) => (i === k ? fitAnswer(l, room) : JSON.stringify(l)) + '\n').join('');
  if (fitted.length <= chars) return fitted;
  // A daemon that took no budget (an older client's): every line keeps its start, within its share.
  const share = Math.floor(chars / lines.length) - 1;
  return lines.map((l) => fitAnswer(l, share) + '\n').join('');
}
