// The Client reference (docs/site/client) is the generator's output for the pinned client: every committed page is exactly
// what client-reference.mjs renders from the client's text it carries, names the release v2/client/release.json pins,
// and the section's first page lists every topic page. A pin moved without regenerating fails here. Comparing the text
// with the tag itself needs a soul checkout: `node tools/docs/client-reference.mjs --soul <checkout> --check`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { OUT, commandOf, fileOf, groupsOf, pinVersion, renderAll, renderTopic, sourceOf } from './client-reference.mjs';
import { frontmatter, lintPage } from './lint.mjs';

const pages = new Map(readdirSync(OUT).filter((f) => f.endsWith('.md')).map((f) => [f, readFileSync(join(OUT, f), 'utf8')]));
const version = pinVersion();
/** The first page's groups, each its topics in order, read from its headings and links. */
const group = (title) => (new RegExp(`^## ${title}\\n\\n((?:- .*\\n)+)`, 'm').exec(pages.get('index.md'))?.[1] ?? '').split('\n').filter(Boolean)
  .map((l) => /^- \[help ([a-z -]+)\]/.exec(l)[1].replace(' ', '/'));
const listed = ['The core', 'Topics', 'More topics', 'Agent apps'].flatMap(group);
/** A committed topic page back to the client's text: its H1 again, then what follows the generated line. */
const textOf = (topic, page) => `# ${commandOf(topic)}\n\n${page.split('\n').slice(page.split('\n').findIndex((l) => l.startsWith('_Generated from Soul client')) + 2).join('\n')}`;

test('every committed page is the generator\'s output for the pinned client, and nothing else is in the folder', () => {
  assert.ok(listed.length > 20, 'the first page lists the topics');
  const updated = frontmatter(pages.get('index.md')).data.updated;
  const groups = groupsOf({ indexed: [], second: [], harness: [] });
  assert.deepEqual(groups.map((g) => g.title), ['The core', 'Topics', 'More topics', 'Agent apps']);
  const topicOf = (path) => listed.find((t) => sourceOf(t) === path);
  const want = renderAll({ read: (path) => textOf(topicOf(path), pages.get(fileOf(topicOf(path)))), indexed: group('Topics'),
    second: ['start', ...group('More topics')], harness: group('Agent apps').map((t) => t.slice('harness/'.length)), version, updated });
  assert.deepEqual([...pages.keys()].sort(), [...want.keys()].sort());
  for (const [f, text] of want) assert.equal(pages.get(f), text, `docs/site/client/${f}: run node tools/docs/client-reference.mjs --soul <soul checkout>`);
});

test('every page names the pinned release, is marked generated, and lints clean', () => {
  for (const [f, text] of pages) {
    const { data } = frontmatter(text);
    assert.equal(data.generated, true, f);
    assert.ok(data.sources.every((s) => s.includes(`/v${version}/`) || s.endsWith(`/v${version}`)), `${f}: sources at v${version}`);
    assert.deepEqual(lintPage(text, { pages: new Set(['/docs/client', '/docs/run-a-soul', ...[...pages.keys()].map((p) => `/docs/client/${p.replace(/\.md$/, '')}`)]) }), [], f);
    if (f !== 'index.md') assert.match(text, new RegExp(`_Generated from Soul client ${version.replaceAll('.', '\\.')}, `), f);
  }
});

test('a topic page: generated frontmatter, `# help <topic>`, the release line, then the client\'s text as it is', () => {
  const page = renderTopic({ topic: 'harness/codex', text: '# help harness codex\nWhen: your app is Codex.\n\n## Approve\n- One line.\n', version: '1.2.3', updated: '2026-12-01' });
  assert.match(page, /^---\ntitle: help harness codex\ndescription: "The Soul client's `help harness codex`\. When: your app is Codex\."\naudience: agents\nupdated: 2026-12-01\n/);
  assert.match(page, /sources:\n {2}- https:\/\/github\.com\/soulsimulation\/soul\/blob\/v1\.2\.3\/src\/help\/harness\/codex\.md\ngenerated: true\n---\n\n# help harness codex\n\n_Generated from Soul client 1\.2\.3,/);
  assert.ok(page.endsWith('\n\nWhen: your app is Codex.\n\n## Approve\n- One line.\n'));
  const skill = renderTopic({ topic: 'skill', text: '---\nname: souls\n---\n\n# Souls\n\nYou alone control one Soul.\n', version: '1.2.3', updated: '2026-12-01' });
  assert.match(skill, /\n# help skill\n/); assert.ok(!skill.includes('name: souls') && !skill.includes('# Souls'));
  assert.throws(() => renderTopic({ topic: 'time', text: 'no heading\n', version: '1.2.3', updated: '2026-12-01' }), /must start with its "# " heading/);
});
