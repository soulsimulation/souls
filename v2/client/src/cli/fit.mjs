// K47 (#6181): an answer that fits an agent app's output window. Hermes Agent hands its turn only the last 2,000
// characters of a command's output; with a character budget (`--chars <n>` on a command, or the home's `output --chars
// <n>`, home/output.mjs), `next`, `look` and `act --wait` print their most important part first and fit the whole within
// it, saying what they left out and how to get it. With no budget, nothing here runs and the output is as it was.

/** The least budget taken: room for the answer's first facts and the note of what was left out. */
export const CHARS_LEAST = 500;
/** Parts of an answer that come last when it is cut: what the client adds beside the Soul's situation. */
const LAST = new Set(['update', 'news', 'help', 'client']);
/** `next`'s lines by what matters first: the owner's messages, then what calls this Soul, then the rest. */
const RANK = { mail: 0, called: 1, invite: 2, plan: 3, wake: 3, 'act-end': 4, error: 5, stopped: 5, daemon: 6, update: 7 };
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

/**
 * `next`'s lines (objects), as the text it prints, within `chars` characters when that is a budget: the owner's
 * messages first, then what calls this Soul, then the rest, each line whole while it fits; a last `cut` line counts
 * what was left out by kind and says where it still waits. The first line is cut itself if it alone is over.
 */
export function fitLines(lines, chars, { v = 1, soul } = {}) {
  const text = (ls) => ls.map((l) => JSON.stringify(l) + '\n').join('');
  if (!chars || text(lines).length <= chars) return text(lines);
  const ranked = lines.map((l, i) => ({ l, i })).sort((a, b) => (RANK[a.l.kind] ?? 8) - (RANK[b.l.kind] ?? 8) || a.i - b.i).map((x) => x.l);
  const note = (kept) => {
    const left = {};
    for (const l of lines) if (!kept.includes(l)) left[l.kind ?? 'line'] = (left[l.kind ?? 'line'] ?? 0) + 1;
    return { v, kind: 'cut', ...(soul ? { soul } : {}), chars, left, get: '`pending` lists what still waits: messages stay open until closed' };
  };
  const kept = [];
  for (const l of ranked) if (text([...kept, l, note([...kept, l])]).length <= chars) kept.push(l);
  if (!kept.length) {
    // One line alone over the budget: its own start, cut as an answer is, beside the note.
    const room = chars - text([note([ranked[0]])]).length - 1;
    return fitAnswer(ranked[0], room) + '\n' + text([note([ranked[0]])]);
  }
  return text([...kept, note(kept)]);
}
