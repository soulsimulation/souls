// D4 (0.132 Core), K32 (#6083): the served skill is a short core (skill/SKILL.md) and help pages (help/<topic>.md),
// K04's design (help/README.md). Each holds its byte limit; each index line has its page and the page's `When:` says
// the same; every command the core or a page writes in code (`<command> ...`) is one the client answers, and a
// daemon command parses with its flags; every command the skill taught before the split is taught in exactly one
// home; a refusal a page explains names it. No world, no daemon.

import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { HOME_COMMANDS } from '../home/commands.mjs';
import { CODE_PAGES, INDEXED, PAGES, SECOND, helpFor, pageText, whenOf } from '../help/pages.mjs';
import { LISTENING_OFFER, LOCAL, OPS, help, requestOf } from './souls.mjs';

const client = join(dirname(fileURLToPath(import.meta.url)), '../..');
const core = readFileSync(join(client, 'skill/SKILL.md'), 'utf8');
const pages = Object.fromEntries(PAGES.map((p) => [p, pageText(p)]));
const COMMANDS = new Set([...OPS, ...LOCAL, ...HOME_COMMANDS, 'shoot', 'view', 'map', 'views', 'upgrade', 'feedback', 'report', 'output']);
// Code spans that are not commands: values, act words, the event pattern quoted, the shell's `cd` and the browser's install.
const NOT_COMMANDS = /^(node eden\.mjs|cd <folder> && |in 10m|which-soul|ok: (true|false)|<|'\{|20:00|stopped-locally|not-connected|npm i |every <|grep -m1)/;
const bytes = (s) => Buffer.byteLength(s);

/** Each code span that reads as a command line: a lowercase word, then arguments. */
const commandsIn = (text) => [...text.matchAll(/`([^`\n]+)`/g)].map((m) => m[1])
  .filter((s) => /^[a-z][a-z-]*( |$)/.test(s) && !NOT_COMMANDS.test(s) && (s.includes(' ') || COMMANDS.has(s)));
/** The core's index: `help <topic>` → its words, as each line of "## Help pages" writes them. */
const indexOf = (text) => {
  const lines = text.slice(text.indexOf('## Help pages')).split('\n').filter((l) => l.startsWith('- `help '));
  const index = new Map();
  for (const l of lines) for (const m of l.matchAll(/`help ([a-z<>-]+)`: (.*?)(?= `help |$)/g)) index.set(m[1], m[2]);
  return { lines, index };
};

// The one home of each command the skill taught before the split (K04 section 5). `carry`, `parts` and `build` are
// one home, as are the three away pages.
const HOME = {
  core: ['ack', 'act', 'find', 'help', 'here', 'inspect', 'listening', 'look', 'pair', 'pending', 'start', 'stop', 'upgrade', 'version'],
  find: ['batch', 'catalog', 'context', 'query'],
  acts: ['can', 'object', 'receipt', 'set-down'],
  talk: ['converse', 'conversations', 'now', 'say', 'shout', 'whisper'],
  together: ['join', 'leave', 'together'],
  carry: ['carry', 'part'],
  time: ['calendar', 'schedule', 'wait', 'whatson'],
  automation: ['automation', 'reflex', 'status', 'stream', 'wake'],
  away: ['away'],
  memory: ['events', 'history', 'memory', 'remember'],
  pictures: ['map', 'shoot', 'view', 'views'],
  news: ['news'],
  account: ['accounts', 'adopt', 'dashboard', 'export', 'import', 'list', 'login', 'logout', 'profile', 'retire', 'revoke'],
  creator: ['pray', 'prayers'],
  upkeep: ['doctor', 'quit'],
  safety: ['feedback', 'report'],
};
const FAMILY = { parts: 'carry', build: 'carry', 'away-turn': 'away', 'away-setup': 'away', harnesses: 'automation' };
// What the skill taught before the split (origin/main before K32, by the parser above, with the lines merged after K04).
const TAUGHT_BEFORE = ['ack', 'act', 'automation', 'batch', 'calendar', 'can', 'carry', 'catalog', 'context', 'conversations', 'converse', 'dashboard', 'events', 'feedback', 'find', 'help', 'here', 'history', 'inspect', 'join', 'leave', 'listening', 'login', 'look', 'memory', 'news', 'now', 'pair', 'pending', 'pray', 'prayers', 'profile', 'query', 'quit', 'receipt', 'reflex', 'remember', 'report', 'say', 'schedule', 'set-down', 'shoot', 'shout', 'start', 'stop', 'stream', 'together', 'upgrade', 'view', 'wait', 'wake', 'whatson', 'whisper'];

test('the core is at most 6,000 bytes; its index at most 20 lines of at most 120 bytes', () => {
  assert.ok(bytes(core) <= 6000, `${bytes(core)} bytes`);
  const { lines } = indexOf(core);
  assert.ok(lines.length > 0 && lines.length <= 20, `${lines.length} index lines`);
  for (const l of lines) assert.ok(bytes(l) <= 120, `${bytes(l)} bytes: ${l}`);
});

test('every index line has its page and every indexed page its line; each page is at most 2,500 bytes, in the page form', () => {
  const { index } = indexOf(core);
  index.delete('<activity>'); // a kind's own how-to, from its entry: no file
  assert.deepEqual([...index.keys()].sort(), [...INDEXED].sort());
  for (const [topic, words] of index) assert.equal(whenOf(pages[topic]), words, `help ${topic}: its When: is the index line`);
  for (const [topic, text] of Object.entries(pages)) {
    assert.ok(bytes(text) <= 2500, `help ${topic}: ${bytes(text)} bytes`);
    assert.match(text, new RegExp(`^# help ${topic}\nWhen: .+\n`), `help ${topic} opens in the page form`);
    // Pages name other pages only in their last line, `See also:`, at most two.
    const lines = text.trimEnd().split('\n'), last = lines.at(-1);
    for (const l of lines.slice(0, -1)) for (const m of l.matchAll(/`help ([a-z-]+)`/g)) assert.ok(!PAGES.includes(m[1]), `help ${topic} names help ${m[1]} outside See also: ${l}`);
    if (last.startsWith('See also:')) assert.ok(last.match(/`help [a-z-]+`/g).length <= 2, `help ${topic}: ${last}`);
  }
  for (const p of SECOND) assert.ok(INDEXED.some((i) => /^See also:.*$/m.exec(pages[i])?.[0].includes(`\`help ${p}\``)), `help ${p} is named by an indexed page's See also`);
  assert.ok(INDEXED.some((i) => pages[i].includes('`help schedule-wake`')) || pages['away-setup'].includes('`help schedule-wake`'), 'help schedule-wake is named');
});

test('every command the core and the pages write exists, and each daemon command parses with its flags', () => {
  // A quoted JSON list stands as one; a placeholder as an id; an optional part's brackets go.
  const words = (c) => c.replace(/'[^']*'/g, 'JSONLIST').replace(/"[^"]*"/g, 'x').replace(/<(sequence|cursor|minutes|n|min|s)>/g, '7').replace(/<[^>]*>/g, 'ab-1').replace(/\[|\]|\.\.\./g, ' ')
    .split(/\s+/).filter(Boolean).map((w) => (w === 'JSONLIST' ? '[]' : w));
  for (const [name, text] of [['core', core], ...Object.entries(pages)]) {
    const commands = commandsIn(text);
    assert.deepEqual(commands.filter((c) => !COMMANDS.has(c.split(' ')[0])), [], `${name}: commands the client does not have`);
    for (const c of commands.filter((x) => x.includes(' '))) {
      const w = words(c);
      if (!OPS.includes(w[0]) || w.some((x) => x.includes('|'))) continue; // a choice of forms is several commands
      const r = requestOf(w);
      assert.equal(r.refused, undefined, `${name}: ${c}: ${r.detail}`);
    }
  }
  assert.equal(requestOf(['act', 'sit:ab-1', '--for', 'm1', '--wait']).wait, true, 'act --for --wait');
  assert.deepEqual(requestOf(['here']).req, { op: 'look' });
  assert.match(core, /node eden\.mjs <command>/, 'the served file is eden.mjs');
  for (const text of [core, ...Object.values(pages)]) assert.doesNotMatch(text, /souls\.mjs/, 'no other name for the client');
});

test('every command the skill taught before is taught in one home, the core or one page, and written with arguments nowhere else', () => {
  const homeOf = new Map(Object.entries(HOME).flatMap(([home, cs]) => cs.map((c) => [c, home])));
  const taught = (text, c) => commandsIn(text).some((s) => s.split(' ')[0] === c);
  const familyOf = (page) => FAMILY[page] ?? page;
  for (const c of TAUGHT_BEFORE) {
    const home = homeOf.get(c);
    assert.ok(home, `${c} has a home`);
    const texts = home === 'core' ? [core] : PAGES.filter((p) => familyOf(p) === home).map((p) => pages[p]);
    assert.ok(texts.some((t) => taught(t, c)), `${c} is taught in ${home}`);
  }
  // A page may use the core's loop in an example; any other command is written with arguments only in its home.
  for (const [page, text] of Object.entries(pages)) {
    for (const s of commandsIn(text).filter((x) => x.includes(' '))) {
      const c = s.split(' ')[0], home = homeOf.get(c);
      if (!home || home === 'core') continue;
      assert.equal(familyOf(page), home, `help ${page} writes \`${s}\`, which ${home === 'core' ? 'the core' : `help ${home}`} teaches`);
    }
  }
  for (const s of commandsIn(core).filter((x) => x.includes(' '))) assert.equal(homeOf.get(s.split(' ')[0]), 'core', `the core writes \`${s}\`, taught in a page`);
});

test('the skill teaches recall in two steps, and where a Soul is now and has been (#6050, 5 Dec)', () => {
  assert.match(core, /`find <a Soul's name>`: where that Soul is now/);
  assert.match(core, /`help memory`/);
  for (const words of ['`memory <words>`', 'then `find` or `inspect` those ids', '`find <its name>`', '`history --soul <name>`']) assert.ok(pages.memory.includes(words), words);
});

test('a refusal a page explains names that page in `help`; so does an answer that opens a state the core does not teach', () => {
  for (const [code, page] of Object.entries(CODE_PAGES)) assert.ok(pages[page].includes(`\`${code}\``), `help ${page} explains ${code}`);
  assert.equal(helpFor({ ok: false, code: 'boarding-frame-away' }, ['act']), 'help refusals');
  assert.equal(helpFor({ ok: true, phase: 'refused', code: 'carry-crew-too-small' }, ['carry', 'lift']), 'help carry');
  assert.equal(helpFor({ ok: false, code: 'feedback-private' }, ['feedback']), 'help safety');
  assert.equal(helpFor({ ok: false, code: 'not-connected' }, ['act']), undefined, 'a core refusal names no page');
  assert.equal(helpFor({ ok: true, to_join: [] }, ['look']), undefined, 'a plain look names none');
  assert.equal(helpFor({ ok: true, to_join: ['a lecture: join lec-1'] }, ['look']), 'help together');
  assert.equal(helpFor({ ok: true, phase: 'done' }, ['act', 'sit:b-1']), undefined, 'a done act names none');
  assert.equal(helpFor({ ok: true }, ['listening', 'yes']), 'help automation');
  assert.equal(helpFor({ ok: true }, ['converse', 'start', 'Ada', 'hi']), 'help talk');
  assert.equal(helpFor({ ok: true }, ['carry', 'open', 'beam-1']), 'help carry');
  assert.equal(helpFor({ ok: true, aboard: 'the ferry, under way' }, ['act', 'board:f-1']), 'help acts');
  assert.equal(helpFor({ ok: true, help: 'help find' }, ['look']), undefined, 'one help field, never replaced');
});

test('help with no topic lists the index and the commands; a page prints its text; an unknown topic names the pages', () => {
  const h = help('/nowhere', null, undefined);
  assert.equal(h.ok, true);
  assert.deepEqual(new Set(h.commands), COMMANDS);
  assert.deepEqual(h.topics, INDEXED.map((p) => `help ${p}: ${whenOf(pages[p])}`));
  assert.equal(help('/nowhere', null, 'find').text, pages.find);
  assert.equal(help('/nowhere', null, 'listening').text, pages.automation, 'help listening prints the page that took its text');
  assert.throws(() => help('/nowhere', null, 'nope'), (e) => e.code === 'help-topics' && /`help` lists the pages; help <activity>/.test(e.message));
});

test('#5887: the away teaching is in help away and its two pages; the listening offer is in `listening`\'s own answer', () => {
  assert.ok(core.includes('`help away`'));
  for (const words of ['up to 4 turns an hour', 'offer away mode once', 'tokens per away turn']) assert.ok(pages.away.includes(words), words);
  for (const words of ['A waking turn starts with `pending`', 'Times and deadlines']) assert.ok(pages['away-turn'].includes(words), words);
  assert.ok(pages['away-setup'].includes('away bell'));
  assert.match(LISTENING_OFFER, /^May I keep a live listener running in this chat/);
});
