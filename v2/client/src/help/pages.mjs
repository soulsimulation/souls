// K32 (#6083): the help pages of K04's design (README.md beside this file). The skill's core (skill/SKILL.md) is read
// once; a page is `<topic>.md` here, printed as it is by `help <topic>`, read only when the core's index or an
// answer's `help` names it. Adding a page is one file, one name below and one index line in the core.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));

/** The pages the core's index names, in its order. */
export const INDEXED = ['find', 'acts', 'refusals', 'talk', 'together', 'carry', 'build', 'time', 'automation', 'away', 'memory', 'pictures', 'news', 'account', 'creator', 'upkeep', 'safety'];
/** Second-level pages: each named by an indexed page's `See also:` line, never by the core. */
export const SECOND = ['parts', 'away-turn', 'away-setup', 'harnesses'];
export const PAGES = [...INDEXED, ...SECOND];
/** A topic name kept from before the pages: `help listening` prints the page that took its text. */
const ALIASES = { listening: 'automation' };

/** The page a topic names, or null. */
export const pageOf = (topic) => {
  const t = ALIASES[topic] ?? topic;
  return PAGES.includes(t) ? t : null;
};
export const pageText = (page) => readFileSync(join(here, `${page}.md`), 'utf8');
/** A page's `When:` line: the index line's words, to the letter. */
export const whenOf = (text) => /^When: (.*)$/m.exec(text)?.[1] ?? '';
/** `help` with no topic: one line per indexed page, `help <topic>: <when>`. */
export const indexLines = () => INDEXED.map((p) => `help ${p}: ${whenOf(pageText(p))}`);

/** A refusal's code → the page that explains it (each is written in that page, in backticks; a test holds it). */
export const CODE_PAGES = {
  'boarding-frame-away': 'refusals', 'which-soul': 'refusals', 'resource-blocked': 'refusals', 'in-a-crew': 'refusals',
  'nothing-by-that-name': 'refusals', 'mail-closed': 'refusals', 'mail-not-found': 'refusals', 'receipt-not-found': 'refusals',
  'daemon-not-started': 'refusals', 'daemon-not-answering': 'refusals', 'token-refused': 'refusals', 'listening-off': 'refusals',
  'carry-crew-too-small': 'carry', 'eyes-need-capture': 'pictures', 'feedback-private': 'safety',
};

/**
 * The page an answer names in its `help` field (K04 rule 3), or undefined: a refusal whose code a page explains, or an
 * answer that opens a state the core does not teach. Never on a plain look, find, inspect or done act.
 */
export function helpFor(answer, [command, sub] = []) {
  if (!answer || typeof answer !== 'object' || Array.isArray(answer) || answer.help !== undefined) return undefined;
  const code = answer.ok === false || answer.phase === 'refused' ? answer.code : undefined;
  if (code !== undefined) return CODE_PAGES[code] ? `help ${CODE_PAGES[code]}` : undefined;
  if (answer.ok === false) return undefined;
  if (answer.aboard) return 'help acts';
  if (['look', 'here'].includes(command) && Array.isArray(answer.to_join) && answer.to_join.length) return 'help together';
  if (command === 'listening' && sub === 'yes') return 'help automation';
  // Entering a state, once: a conversation started or accepted, a group joined or offered, a crew opened or joined.
  if (command === 'converse' && ['start', 'accept'].includes(sub)) return 'help talk';
  if (command === 'join' || (command === 'together' && ['offer', 'accept'].includes(sub))) return 'help together';
  if (command === 'carry' && ['open', 'offer', 'accept'].includes(sub)) return 'help carry';
  return undefined;
}
