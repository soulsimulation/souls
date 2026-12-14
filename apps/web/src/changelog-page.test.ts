// node --test apps/web/src/changelog-page.test.ts (issue #388: the public changelog page)
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { archiveMonths, changelogHtml, changelogMarkdown, inline, parseChangelog, parsePublicJournal, RECENT, recentCount, releaseId, renderChangelog } from './changelog-page.ts';

const SAMPLE = `# Changelog

User-facing changes to Sim, newest first.

## 0.2 (2026-11-02)

### Features

- Souls can paint with \`brush\` colours.
- A long entry that the compiler wrapped
  onto a second line.

### Fixes

- Doors <script>alert(1)</script> & "quotes" stay text.

## 0.1 (2026-10-29)

Rolled back; superseded by 0.2.

## Earlier

Earlier development is recorded in the git history.
`;

// Text-only rendering has no subresources. Published visual journals intentionally add allowlisted media. A canonical or
// alternate <link> (#894, #896) names the page's own URLs; the browser fetches nothing for it.
function assertTextOnlySelfContained(page: string) {
  assert.ok(!/<script|<link(?! rel="(?:canonical|alternate)")|<img|<iframe|@import|url\(/i.test(page), 'no script and no subresource: the document is the whole page');
  // Entries are escaped text. A written repository address or API path is not a runtime reference.
  const markup = (page.match(/<[^>]*>/g) ?? []).join('\n');
  assert.ok(!/github\.com|\/v1\//i.test(markup), 'no runtime GitHub or API reference');
}

await test('releases newest first, with groups, entries, wrapped lines and paragraphs; the intro is dropped', () => {
  const log = parseChangelog(SAMPLE);
  assert.deepEqual(log.releases.map((r) => [r.version, r.date]), [['0.2', '2026-11-02'], ['0.1', '2026-10-29']]);
  assert.deepEqual(log.releases[0]!.blocks, [
    { kind: 'group', title: 'Features', items: ['Souls can paint with `brush` colours.', 'A long entry that the compiler wrapped onto a second line.'] },
    { kind: 'group', title: 'Fixes', items: ['Doors <script>alert(1)</script> & "quotes" stay text.'] },
  ]);
  assert.deepEqual(log.releases[1]!.blocks, [{ kind: 'text', text: 'Rolled back; superseded by 0.2.' }]);
  assert.deepEqual(log.notes, [{ title: 'Earlier', text: ['Earlier development is recorded in the git history.'] }]);
});

await test('rendered HTML escapes entry text, renders `code`, anchors each release and links home', () => {
  const html = renderChangelog(parseChangelog(SAMPLE), { home: '/worlds/' });
  assert.ok(!html.includes('<script>'), 'an entry never becomes markup');
  assert.match(html, /Doors &lt;script&gt;alert\(1\)&lt;\/script&gt; &amp; &quot;quotes&quot; stay text\./);
  assert.match(html, /paint with <code>brush<\/code> colours/);
  assert.match(html, /<section class="cl-release" id="v0\.2"[^>]*>\s*<h2 id="v0\.2-h"><a class="cl-v" href="#v0\.2">0\.2<\/a> <time datetime="2026-11-02">November 2, 2026<\/time>/);
  assert.ok(html.indexOf('id="v0.2"') < html.indexOf('id="v0.1"'), 'newest first, as the file lists them');
  assert.match(html, /<a href="\/worlds\/">← Worlds<\/a>/);
  assert.match(html, /<h2>Earlier<\/h2>/);
  assert.equal(inline('a `<b>` c'), 'a <code>&lt;b&gt;</code> c');
  assert.equal(releaseId('0.67'), 'v0.67');
});

await test('refused: a CHANGELOG.md without release headings fails the build with a reason; a template without the slot too', () => {
  assert.throws(() => parseChangelog('# Changelog\n\n- a stray entry\n## Earlier\n'), /no release headings/);
  assert.throws(() => parseChangelog(''), /no release headings/);
  assert.throws(() => changelogHtml('<main></main>', SAMPLE, '/'), /no <!--changelog--> slot/);
});

await test('text-only page checks allow inert GitHub and API prose, including escaped would-be markup', () => {
  const md = SAMPLE.replace('Souls can paint with `brush` colours.', 'See github.com/soulsimulation/soulsimulation and `/v1/config`; <a href="https://github.com/example/repo">stays text</a>.');
  const page = changelogHtml('<main><!--changelog--></main>', md, '/');
  assert.match(page, /See github\.com\/soulsimulation\/soulsimulation and <code>\/v1\/config<\/code>/);
  assert.match(page, /&lt;a href=&quot;https:\/\/github\.com\/example\/repo&quot;&gt;stays text&lt;\/a&gt;/);
  assertTextOnlySelfContained(page);
});

await test('text-only page checks reject actual GitHub/API attributes, scripts and subresources', () => {
  for (const markup of [
    '<a href="https://github.com/example/repo">external</a>',
    '<form action="/v1/config"></form>',
    '<button formaction="/v1/config">send</button>',
    '<button onclick="fetch(\'/v1/config\')">fetch</button>',
  ]) assert.throws(() => assertTextOnlySelfContained(changelogHtml(`<main>${markup}<!--changelog--></main>`, SAMPLE, '/')), /no runtime GitHub or API reference/);
  for (const markup of [
    '<script>fetch("/anything")</script>', '<link rel="stylesheet" href="/style.css">',
    '<img src="/image.png">', '<iframe src="/frame"></iframe>',
    '<style>@import "/style.css";</style>', '<style>body{background:url(/image.png)}</style>',
  ]) assert.throws(() => assertTextOnlySelfContained(changelogHtml(`<main>${markup}<!--changelog--></main>`, SAMPLE, '/')), /no script and no subresource/);
});

await test('text-only page template plus real CHANGELOG.md: recent releases under 100 KB, every release one click away on its month\'s page', () => {
  const md = readFileSync(new URL('../../../CHANGELOG.md', import.meta.url), 'utf8');
  const template = readFileSync(new URL('../changelog.html', import.meta.url), 'utf8');
  const journal = JSON.parse(readFileSync(new URL('../../../tools/changelog/public-journal.json', import.meta.url), 'utf8'));
  const versions = md.split('\n').flatMap((l) => /^## (\S+) \(\d{4}-\d{2}-\d{2}\)$/.exec(l)?.[1] ?? []);
  const log = parseChangelog(md), months = archiveMonths(log), recent = recentCount(log);
  assert.ok(versions.length > 0 && recent >= 1 && recent <= RECENT);
  for (const base of ['/', '/worlds/']) {
    const live = Buffer.byteLength(changelogHtml(template, md, base, journal)), page = changelogHtml(template, md, base);
    assert.ok(live < 100_000, `#8288 A1: /changelog is ${live} bytes`);
    assert.deepEqual([...page.matchAll(/<section class="cl-release" id="v([^"]+)"/g)].map((m) => m[1]), versions.slice(0, recent), 'the newest releases in full');
    // every older release: an anchor here (old /changelog#v… links and the feed's #6353 check still find it) linking its month's page
    for (const v of versions.slice(recent)) assert.match(page, new RegExp(`<a id="v${v.replace(/\./g, '\\.')}" href="${base}changelog/\\d{4}-\\d{2}#v${v.replace(/\./g, '\\.')}">`), v);
    for (const m of months) assert.ok(page.includes(`href="${base}changelog/${m}"`), m);
    assertTextOnlySelfContained(page);
    assert.match(page, new RegExp(`<a href="${base}">← Worlds</a>`));
    const seen: string[] = [];
    for (const m of months) {
      const archive = changelogHtml(template, md, base, [], m);
      seen.push(...[...archive.matchAll(/<section class="cl-release" id="v([^"]+)"/g)].map((x) => x[1]!));
      assert.ok(archive.includes(`<link rel="canonical" href="https://soul.game/changelog/${m}" />`) && archive.includes(`<a href="${base}changelog">← Changelog</a>`), m);
      assert.match(archive, /<title>Changelog: \w+ \d{4} · Souls<\/title>/);
      assertTextOnlySelfContained(archive);
    }
    assert.deepEqual(seen, versions, 'the month pages hold every release once, newest first');
  }
});

await test('#8288: /changelog shows at most RECENT releases and stops early at a byte budget; the month pages hold the rest', () => {
  const many = (n: number, big = -1) => '# Changelog\n\n' + Array.from({ length: n }, (_, i) => {
    const d = new Date(Date.UTC(2026, 11, 31) - i * 4 * 86_400_000).toISOString().slice(0, 10);
    return `## 0.${n - i} (${d})\n\n### Fixes\n\n- ${i === big ? 'x'.repeat(70_000) : `Fix ${n - i}.`}\n`;
  }).join('\n') + '\n## Earlier\n\nBefore that: git history.\n';
  const small = parseChangelog(many(30));
  assert.equal(recentCount(small), RECENT);
  const html = renderChangelog(small, { home: '/' });
  assert.equal((html.match(/<section class="cl-release" id=/g) ?? []).length, RECENT);
  assert.ok(html.includes('<a id="v0.1" href="/changelog/2026-09#v0.1">0.1</a>') && !html.includes('<h2>Earlier</h2>'), 'the oldest release is linked; the closing note waits for its month');
  assert.match(renderChangelog(small, { home: '/', month: '2026-09' }), /<h2>Earlier<\/h2>/);
  assert.ok(!renderChangelog(small, { home: '/', month: '2026-12' }).includes('<h2>Earlier</h2>'));
  assert.equal(recentCount(parseChangelog(many(30, 3))), 3, 'a release that would pass the budget starts the archive');
  assert.equal(recentCount(parseChangelog(many(30, 0))), 1, 'the newest release is always shown');
  assert.throws(() => changelogHtml('<main><!--changelog--></main>', many(30), '/', [], '2025-01'), /no release in 2025-01/);
  const twins = changelogMarkdown(many(30), '/');
  assert.deepEqual([...twins.keys()], ['changelog.md', 'changelog/2026-12.md', 'changelog/2026-11.md', 'changelog/2026-10.md', 'changelog/2026-09.md']);
  assert.match(twins.get('changelog.md')!, /^# Changelog\n\n## 0\.30 \(2026-12-31\)/);
  assert.ok(!twins.get('changelog.md')!.includes('## 0.10 ') && twins.get('changelog.md')!.includes('- [September 2026](/changelog/2026-09.md): 0.1 to 0.'));
  assert.match(twins.get('changelog/2026-09.md')!, /## Earlier\n\nBefore that: git history\.\n/);
});

await test('#8288: the Markdown twins keep CHANGELOG.md\'s release text as written, each release on exactly one month page', () => {
  const md = readFileSync(new URL('../../../CHANGELOG.md', import.meta.url), 'utf8'), twins = changelogMarkdown(md, '/');
  const sections = md.slice(md.search(/^## /m)).split(/^(?=## )/m).filter((s) => /^## \S+ \(\d{4}-\d{2}-\d{2}\)/.test(s)).map((s) => s.trimEnd());
  const months = [...twins.keys()].filter((k) => k !== 'changelog.md');
  assert.deepEqual(months, archiveMonths(parseChangelog(md)).map((m) => `changelog/${m}.md`));
  for (const s of sections) assert.equal(months.filter((k) => twins.get(k)!.includes(s + '\n')).length, 1, s.split('\n', 1)[0]);
  assert.ok(twins.get('changelog.md')!.startsWith(md.slice(0, md.search(/^## /m)).trimEnd()), 'the intro, as written');
  assert.ok(Buffer.byteLength(twins.get('changelog.md')!) < 100_000);
});

const JOURNAL = {
  id: 'tea', version: '0.2', date: '2026-11-02', title: 'Tea <together>', result: 'Serve & wash',
  limitations: 'Historical branch footage; not production verification.',
  source: { url: 'https://github.com/soulsimulation/soulsimulation/pull/493', commit: 'a'.repeat(40), capturedOn: '2026-10-31', environment: 'historical-test' },
  media: { kind: 'video', url: 'https://github.com/soulsimulation/soulsimulation/releases/download/proofs/tea.mp4',
    poster: 'https://github.com/soulsimulation/soulsimulation/releases/download/proofs/tea.jpg', alt: 'Wash <cup>', status: 'available' },
};

await test('public journal preserves exact association, stable anchors, escaped prose and user-initiated media', () => {
  const html = changelogHtml('<main><!--changelog--></main>', SAMPLE, '/', [JOURNAL]);
  assert.match(html, /id="v0.2-journal-tea"/);
  assert.match(html, /Tea &lt;together&gt;/);
  assert.match(html, /Wash &lt;cup&gt;/);
  assert.match(html, /controls preload="none" playsinline poster=/);
  assert.match(html, /Historical test capture · 2026-10-31/);
  assert.match(html, /href="#v0.2">← Back to release 0.2/);
  assert.ok(html.indexOf('id="v0.2-journal-tea"') < html.indexOf('id="v0.1"'));
  assert.ok(!/<script|autoplay|<iframe|onerror=/.test(html));
  assert.match(html, /If media cannot load/);
});

await test('public journal accepts media on a PR\'s own proof release (proofs-<pr>, the upload.mjs default)', () => {
  const perPr = 'https://github.com/soulsimulation/soulsimulation/releases/download/proofs-761/pr-761.tea.mp4';
  const html = changelogHtml('<main><!--changelog--></main>', SAMPLE, '/', [{ ...JOURNAL, media: { ...JOURNAL.media, url: perPr,
    poster: perPr.replace('.mp4', '.jpg') } }]);
  assert.ok(html.includes(perPr), 'per-PR clip kept');
  assert.ok(html.includes(perPr.replace('.mp4', '.jpg')), 'per-PR poster kept');
});

await test('public projection refuses unknown/private fields, wrong association, malformed provenance and unsafe URLs', () => {
  const bad = [
    { ...JOURNAL, owner: 'private' }, { ...JOURNAL, version: '99' }, { ...JOURNAL, date: '2026-11-01' },
    { ...JOURNAL, id: 'unsafe" id=' }, { ...JOURNAL, source: { ...JOURNAL.source, token: 'private' } },
    { ...JOURNAL, source: { ...JOURNAL.source, commit: 'short' } },
    { ...JOURNAL, source: { ...JOURNAL.source, capturedOn: '2026-02-31' } },
    { ...JOURNAL, media: { ...JOURNAL.media, poster: undefined } },
  ];
  for (const url of ['javascript:alert(1)', 'data:text/html,hello', 'http://cdn.soul.game/public-journal/a.mp4',
    'https://github.com.evil.test/soulsimulation/soulsimulation/releases/download/proofs/a.mp4',
    'https://user:secret@github.com/soulsimulation/soulsimulation/releases/download/proofs/a.mp4',
    'https://github.com/soulsimulation/soulsimulation/releases/download/proofs/a.mp4?token=private',
    'https://cdn.soul.game/private/a.mp4', 'https://cdn.soul.game/public-journal/../private/a.mp4',
    'https://github.com/soulsimulation/soulsimulation/releases/download/proofs-x/a.mp4',
    'https://github.com/soulsimulation/soulsimulation/releases/download/proofs-761-extra/a.mp4',
    'https://github.com/soulsimulation/soulsimulation/releases/download/v0.2/a.mp4',
  ]) bad.push({ ...JOURNAL, media: { ...JOURNAL.media, url } });
  for (const input of bad) assert.throws(() => parsePublicJournal([input], parseChangelog(SAMPLE)));
  assert.throws(() => parsePublicJournal([JOURNAL, JOURNAL], parseChangelog(SAMPLE)), /duplicate/);
});

await test('retired proof stays text-only and traceable; stills are lazy and never motion proof', () => {
  const retired = changelogHtml('<main><!--changelog--></main>', SAMPLE, '/', [{ ...JOURNAL, media: { ...JOURNAL.media, status: 'retired' } }]);
  assert.match(retired, /Media retired or unavailable/);
  assert.ok(!/<video|<img|<source/.test(retired));
  assert.match(retired, /v0.2-journal-tea/);
  const still = changelogHtml('<main><!--changelog--></main>', SAMPLE, '/', [{ ...JOURNAL, media: { ...JOURNAL.media, kind: 'image' } }]);
  assert.match(still, /loading="lazy" decoding="async"/);
  assert.match(still, /Still image; does not demonstrate motion/);
});

await test('reviewed real public projection builds with compiled history and contains no private board payload', () => {
  const md = readFileSync(new URL('../../../CHANGELOG.md', import.meta.url), 'utf8');
  const entries = JSON.parse(readFileSync(new URL('../../../tools/changelog/public-journal.json', import.meta.url), 'utf8'));
  // #8288: 0.111 is on its month's page now
  const html = changelogHtml('<main><!--changelog--></main>', md, '/', entries, entries[0].date.slice(0, 7));
  assert.match(html, /v0.111-journal-soul-actions-tea/);
  assert.ok(!/localhost|127\.0\.0\.1|\/Users\/|ownerId|workerId|transcript|token[=:]/i.test(html));
});
