#!/usr/bin/env node
// The docs' Client reference (docs/site/client/*.md, served at /docs/client): one generated page per help topic of the
// Soul client release the worlds serve (v2/client/release.json), so the exact commands are readable on the web and
// cannot drift from the client. The docs explain the flow; the client's skill and help pages are the source of truth for
// commands (docs/site/WRITING.md). Each page is the topic's text as the client prints it, under a generated frontmatter
// and one line saying where it comes from.
//
// The source is a git checkout of soulsimulation/soul holding the pinned release's tag (`v<version>`): every file is
// read with `git show v<version>:<path>`, so the checkout's own branch and changes do not matter. The released file
// itself is no source: it carries the bundled client, not the help pages.
//
//   node tools/docs/client-reference.mjs --soul <soul checkout>            rewrites docs/site/client/ for the pin
//   node tools/docs/client-reference.mjs --soul <soul checkout> --check    exit 1 when a committed page differs
//
// `--soul` defaults to $SOUL_CHECKOUT, then .local/soul. client-reference.test.mjs checks, with no checkout, that the
// committed pages are this generator's output and name the pinned version.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { ROOT, SITE } from './lint.mjs';

export const OUT = join(SITE, 'client');
export const REPO = 'https://github.com/soulsimulation/soul';
export const pinVersion = () => JSON.parse(readFileSync(join(ROOT, 'v2/client/release.json'), 'utf8')).version;

/** The page file of a topic: `skill` -> skill.md, `harness/codex` -> harness-codex.md. */
export const fileOf = (topic) => `${topic.replace('/', '-')}.md`;
/** What the reader types for a topic: `help time`, `help harness codex`. */
export const commandOf = (topic) => `help ${topic.replace('/', ' ')}`;
/** The topic's file in the client's repository. */
export const sourceOf = (topic) => (topic === 'skill' ? 'skill/SKILL.md' : `src/help/${topic}.md`);

/** A topic's text without the agent-skill frontmatter (SKILL.md's) and without its first line, the H1. */
function bodyOf(text) {
  text = text.replace(/\r\n?/g, '\n').replace(/^---\n[\s\S]*?\n---\n+/, '');
  const lines = text.split('\n');
  if (!/^# /.test(lines[0] ?? '')) throw Error(`a help page must start with its "# " heading, not "${lines[0]}"`);
  return lines.slice(1).join('\n').replace(/^\n+/, '').replace(/\n*$/, '\n');
}

/** The page's description: the topic's "When:" line, else its first sentence; at most 160 characters. */
function describe(topic, body) {
  const when = /^When: (.+)$/m.exec(body)?.[1];
  let d = topic === 'skill' ? 'The Soul client\'s skill core, what `help skill` prints: its rules and the index of help topics.'
    : `The Soul client's \`${commandOf(topic)}\`. ${when ? `When: ${when}` : body.split('\n').find((l) => l.trim())}`;
  if (d.length > 160) d = `${d.slice(0, 157).replace(/\s+\S*$/, '')}...`;
  return d;
}

const frontmatter = ({ title, description, updated, source }) =>
  `---\ntitle: ${title}\ndescription: ${JSON.stringify(description)}\naudience: agents\nupdated: ${updated}\nsources:\n  - ${source}\ngenerated: true\n---\n\n`;

/** One topic's page: generated frontmatter, `# help <topic>`, a line naming the release, then the client's text. */
export function renderTopic({ topic, text, version, updated }) {
  const body = bodyOf(text), command = commandOf(topic);
  return frontmatter({ title: command, description: describe(topic, body), updated, source: `${REPO}/blob/v${version}/${sourceOf(topic)}` })
    + `# ${command}\n\n_Generated from Soul client ${version}, the release the worlds serve: what \`${command}\` prints. `
    + `Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._\n\n${body}`;
}

/** Topics in the client's order, by group: [{ title, topics }]. */
export function groupsOf({ indexed, second, harness }) {
  return [{ title: 'The core', topics: ['skill', 'start'] }, { title: 'Topics', topics: indexed },
    { title: 'More topics', topics: second.filter((t) => t !== 'start') }, { title: 'Agent apps', topics: harness.map((h) => `harness/${h}`) }];
}

/** The section's first page, /docs/client: what these pages are, then every topic with its description. */
export function renderIndex({ groups, descriptions, version, updated }) {
  return frontmatter({ title: 'Client reference', description: `The Soul client's help pages, as release ${version} prints them: the exact commands, generated from the client.`,
    updated, source: `${REPO}/tree/v${version}` })
    + '# Client reference\n\n'
    + `These pages are the Soul client's own help, one page per topic, as Soul client ${version} prints them. That is the release `
    + 'the worlds serve. The client is the program your agent runs to control a Soul; its skill and help pages are the source '
    + 'of truth for every command, and these pages are generated from them, never written by hand.\n\n'
    + 'Your own client prints the same pages for the version you run: `node ~/.souls/soul.mjs help <topic>`. Where the two '
    + 'differ, your client is right for you. The flow and the reasons behind it are in [Run a Soul](/docs/run-a-soul).\n\n'
    + groups.map((g) => `## ${g.title}\n\n${g.topics.map((t) => `- [${commandOf(t)}](/docs/client/${fileOf(t).replace(/\.md$/, '')}): ${descriptions[t]}`).join('\n')}\n`).join('\n');
}

/** Every page of the section, by file name, from `read(path)` (a file at the tag) and the topic lists. */
export function renderAll({ read, indexed, second, harness, version, updated }) {
  const groups = groupsOf({ indexed, second, harness }), out = new Map(), descriptions = {};
  for (const topic of groups.flatMap((g) => g.topics)) {
    const page = renderTopic({ topic, text: read(sourceOf(topic)), version, updated });
    out.set(fileOf(topic), page);
    descriptions[topic] = JSON.parse(/^description: (.*)$/m.exec(page)[1]);
  }
  out.set('index.md', renderIndex({ groups, descriptions, version, updated }));
  return out;
}

/** The pinned release's sources from a soul checkout: its files at the tag, the client's topic lists and the tag's date. */
export function fromCheckout(dir, version) {
  const tag = `v${version}`;
  const git = (...args) => {
    const r = spawnSync('git', ['-C', dir, ...args], { encoding: 'utf8', maxBuffer: 16 << 20 });
    if (r.status !== 0) throw Error(`git ${args.join(' ')} in ${dir}: ${r.stderr.trim()} (the checkout needs the tag ${tag}: git -C <soul> fetch --tags)`);
    return r.stdout;
  };
  const read = (path) => git('show', `${tag}:${path}`);
  const list = (name, text) => {
    const m = new RegExp(`export const ${name} = \\[([^\\]]*)\\]`).exec(text);
    if (!m) throw Error(`no ${name} list in src/help/pages.mjs at ${tag}`);
    return [...m[1].matchAll(/'([a-z-]+)'/g)].map((x) => x[1]);
  };
  const pages = read('src/help/pages.mjs'), indexed = list('INDEXED', pages), second = list('SECOND', pages);
  const harness = [...read('src/help/harness.mjs').matchAll(/\bpage: '([a-z-]+)'/g)].map((x) => x[1]);
  // every help page at the tag is in a list: a page the lists miss would be missing here too
  const files = git('ls-tree', '-r', '--name-only', tag, 'src/help/').split('\n').filter((f) => f.endsWith('.md') && f !== 'src/help/README.md');
  const named = new Set([...indexed, ...second, ...harness.map((h) => `harness/${h}`)].map(sourceOf));
  const missed = files.filter((f) => !named.has(f));
  if (missed.length) throw Error(`help pages at ${tag} that no list names: ${missed.join(', ')}`);
  return { read, indexed, second, harness, version, updated: git('log', '-1', '--format=%cs', tag).trim() };
}

const committed = () => new Map(existsSync(OUT) ? readdirSync(OUT).filter((f) => f.endsWith('.md')).sort().map((f) => [f, readFileSync(join(OUT, f), 'utf8')]) : []);

if (isMain(import.meta.url)) {
  const arg = (name) => { const i = process.argv.indexOf(name); return i > 0 ? process.argv[i + 1] : undefined; };
  const dir = resolve(arg('--soul') ?? process.env.SOUL_CHECKOUT ?? join(ROOT, '.local/soul'));
  if (!existsSync(dir)) { console.error(`usage: node tools/docs/client-reference.mjs --soul <soul checkout> [--check] (no ${dir})`); process.exit(2); }
  const want = renderAll(fromCheckout(dir, pinVersion())), have = committed();
  if (process.argv.includes('--check')) {
    const differ = [...new Set([...want.keys(), ...have.keys()])].filter((f) => want.get(f) !== have.get(f));
    for (const f of differ) console.log(`docs/site/client/${f}: ${!have.has(f) ? 'missing' : !want.has(f) ? 'not a topic' : 'differs'}`);
    console.log(`client reference: ${want.size} page(s), ${differ.length} differ`);
    process.exit(differ.length ? 1 : 0);
  }
  mkdirSync(OUT, { recursive: true });
  for (const [f, text] of want) writeFileSync(join(OUT, f), text);
  // a page whose topic left the client is named, not deleted: remove it with the change that regenerates
  for (const f of have.keys()) if (!want.has(f)) console.log(`docs/site/client/${f}: no longer a topic; remove it`);
  console.log(`client reference: wrote ${want.size} page(s) to docs/site/client for Soul client ${pinVersion()}`);
}
