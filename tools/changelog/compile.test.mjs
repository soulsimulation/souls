import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { HEADER, fetchPrs, insertSection, parseFragment, prNumbersInRange, proofManifest, readFragments, renderSection } from './compile.mjs';

const SCRIPT = fileURLToPath(new URL('./compile.mjs', import.meta.url));
const frag = (type, line, extra = '') => `---\ntype: ${type}\n${extra}---\n${line}\n`;

test('parses a fragment and takes the PR number from the file name', () => {
  assert.deepEqual(parseFragment('123.md', frag('fix', 'Seats stay taken.')), { name: '123.md', slug: '123', type: 'fix', line: 'Seats stay taken.', pr: 123 });
  assert.equal(parseFragment('seat-fix.md', frag('fix', 'x', 'pr: 9\n')).pr, 9);
  assert.equal(parseFragment('seat-fix.md', frag('perf', '- Faster.')).line, 'Faster.');
});

test('rejects bad fragments', () => {
  assert.throws(() => parseFragment('a.md', 'no front matter'), /front matter/);
  assert.throws(() => parseFragment('a.md', frag('chore', 'x')), /type must be/);
  assert.throws(() => parseFragment('a.md', frag('fix', 'one\ntwo')), /exactly one/);
  assert.throws(() => parseFragment('a.md', frag('fix', '')), /exactly one/);
  assert.throws(() => parseFragment('a.md', frag('fix', 'x', 'pr: abc\n')), /pr must be a number/);
});

test('renders sections by type, PR order, and leaves internal out', () => {
  const section = renderSection('1.2.0', '2026-11-01', [
    parseFragment('20.md', frag('fix', 'B fix.')), parseFragment('10.md', frag('fix', 'A fix.')),
    parseFragment('new-ui.md', frag('feature', 'New panel.')), parseFragment('ci.md', frag('internal', 'CI tweak.')),
  ]);
  assert.equal(section, '## 1.2.0 (2026-11-01)\n\n### Features\n\n- New panel.\n\n### Fixes\n\n- A fix. (#10)\n- B fix. (#20)\n');
  assert.match(renderSection('1.2.1', '2026-11-02', [parseFragment('ci.md', frag('internal', 'x'))]), /Internal changes only/);
});

test('inserts above the newest release; the intro is the header (an old one is replaced); releases kept byte for byte', () => {
  const old = '# Changelog\n\nUser-facing changes to Sim, newest first.\n\n## 1.0.0 (2026-10-01)\n\n- Old.\n\n## 0.9.0 (2026-09-01)\n\n- Older.\n';
  const out = insertSection(old, '## 1.1.0 (2026-11-01)\n\n- New.\n');
  assert.equal(out, `${HEADER}\n## 1.1.0 (2026-11-01)\n\n- New.\n\n## 1.0.0 (2026-10-01)\n\n- Old.\n\n## 0.9.0 (2026-09-01)\n\n- Older.\n`);
  assert.ok(out.endsWith(old.slice(old.indexOf('## 1.0.0'))), 'every earlier release unchanged');
  assert.match(HEADER, /changes to Souls, newest first/); assert.doesNotMatch(out, /\bSim\b/);
  assert.equal(insertSection('', '## 1.0.0 (x)\n'), `${HEADER}\n## 1.0.0 (x)\n`);
  assert.equal(insertSection('# Changelog\n\nNo releases yet.\n', '## 1.0.0 (x)\n'), `${HEADER}\n## 1.0.0 (x)\n`);
});

test('CLI: --check validates, --version compiles, writes notes and removes fragments', () => {
  const root = mkdtempSync(join(tmpdir(), 'changelog-'));
  mkdirSync(join(root, 'changes'));
  writeFileSync(join(root, 'changes', 'README.md'), 'not a fragment');
  writeFileSync(join(root, 'changes', '7.md'), frag('feature', 'Walk on floors.'));
  writeFileSync(join(root, 'CHANGELOG.md'), '# Changelog\n\n## 0.9.0 (2026-10-01)\n\n- Old.\n');
  const run = (...a) => execFileSync(process.execPath, [SCRIPT, '--root', root, ...a], { encoding: 'utf8' });
  assert.match(run('--check'), /1 valid fragment/);
  assert.match(run('--version', '1.0.0', '--dry-run', '--date', '2026-11-01'), /Walk on floors\. \(#7\)/);
  assert.ok(existsSync(join(root, 'changes', '7.md')), 'dry run keeps fragments');
  run('--version', '1.0.0', '--date', '2026-11-01', '--notes', join(root, 'notes.md'));
  const log = readFileSync(join(root, 'CHANGELOG.md'), 'utf8');
  assert.ok(log.indexOf('## 1.0.0') < log.indexOf('## 0.9.0'));
  assert.equal(readFileSync(join(root, 'notes.md'), 'utf8'), '### Features\n\n- Walk on floors. (#7)\n');
  assert.deepEqual(readdirSync(join(root, 'changes')), ['README.md']);
  assert.throws(() => run('--version', '1.0.0'), /already has/);
  writeFileSync(join(root, 'changes', 'bad.md'), 'oops');
  assert.throws(() => execFileSync(process.execPath, [SCRIPT, '--root', root, '--check'], { stdio: 'pipe' }));
});

test('CLI: --out writes the compiled changelog elsewhere and leaves the tree alone (#393)', () => {
  const root = mkdtempSync(join(tmpdir(), 'changelog-'));
  mkdirSync(join(root, 'changes'));
  writeFileSync(join(root, 'changes', '7.md'), frag('feature', 'Walk on floors.'));
  const before = '# Changelog\n\n## 0.9.0 (2026-10-01)\n\n- Old.\n';
  writeFileSync(join(root, 'CHANGELOG.md'), before);
  const out = join(root, 'build-changelog.md');
  const run = (...a) => execFileSync(process.execPath, [SCRIPT, '--root', root, ...a], { encoding: 'utf8' });
  run('--version', '1.0.0', '--date', '2026-11-01', '--out', out);
  assert.equal(readFileSync(join(root, 'CHANGELOG.md'), 'utf8'), before, 'CHANGELOG.md untouched');
  assert.ok(existsSync(join(root, 'changes', '7.md')), 'fragments kept for publish');
  run('--version', '1.0.0', '--date', '2026-11-01');   // what publish does later
  assert.equal(readFileSync(out, 'utf8'), readFileSync(join(root, 'CHANGELOG.md'), 'utf8'), 'the build saw exactly what publish commits');
});

const CDN = n => `https://cdn.soul.game/proofs/pr-${n}`;
const PRS = [ // a fixture set of PR bodies, in the shapes GraphQL (author.login, labels.nodes) and REST (user.login) give
  { number: 12, title: 'Seats stay taken', merged: true, author: { login: 'ada' }, labels: { nodes: [{ name: 'type:fix' }] },
    body: `## Proof\n\nTier: T2\n- proof.json: ${CDN(12)}/proof.json\n- clips: [Full-resolution video](${CDN(12)}/seat.webm), meta ${CDN(12)}/seat.webm.meta.json\n- images: ${CDN(12)}/a.png\n\nEvidence again: ${CDN(12)}/seat.webm.` },
  { number: 11, title: 'Two clips, a label raises the tier', merged_at: '2026-12-01T00:00:00Z', user: { login: 'bo' }, labels: [{ name: 'tier:T3' }],
    body: `- **Tier**: **T2**\n- clips: ${CDN(11)}/desktop.mp4 and ${CDN(11)}/phone.mp4` },
  { number: 13, title: 'Images only', merged: true, author: { login: 'cy' }, body: `Tier: T2\n- images: ${CDN(13)}/shot.png ${CDN(13)}/preview.gif` },
  { number: 14, title: 'Links another PR\'s clip as the before', merged: true, author: { login: 'di' }, body: `Tier: T2\nbefore: ${CDN(12)}/seat.webm` },
  { number: 15, title: 'No proof at all', merged: true, author: { login: 'ed' }, body: 'Tier: T0\n- clips: n/a' },
  { number: 16, title: 'Not merged', merged: false, author: { login: 'fy' }, body: `Tier: T2\n- clips: ${CDN(16)}/x.mp4` },
  { number: 17, title: 'No tier line', merged: true, author: 'gu', body: `clip: ${CDN(17)}/walk.mov` },
];

test('proof manifest: merged PRs with their own clips, tier, author and linked meta; the rest left out (#5782)', () => {
  const m = proofManifest(PRS, { version: '0.153.0', range: 'v0.152.0..abc' });
  assert.deepEqual(m, { schema: 'souls-release-proofs/1', version: '0.153.0', range: 'v0.152.0..abc', prs: [
    { number: 11, title: 'Two clips, a label raises the tier', author: 'bo', tier: 'T3', clips: [{ url: `${CDN(11)}/desktop.mp4` }, { url: `${CDN(11)}/phone.mp4` }] },
    { number: 12, title: 'Seats stay taken', author: 'ada', tier: 'T2', clips: [{ url: `${CDN(12)}/seat.webm`, meta: `${CDN(12)}/seat.webm.meta.json` }] },
    { number: 17, title: 'No tier line', author: 'gu', tier: null, clips: [{ url: `${CDN(17)}/walk.mov` }] },
  ] });
  for (const n of [13, 14, 15, 16]) assert.equal(m.prs.some(p => p.number === n), false, `#${n} left out, no placeholder`);
});

test('proof manifest: PR numbers from squash subjects; bodies fetched 50 to a GraphQL call', () => {
  const git = () => 'feat: a (#5) (#9)\nfix: b (#7)\nMerge branch x\nfix: c (#7)\n';
  assert.deepEqual(prNumbersInRange('a..b', { git }), [9, 7]);
  const calls = [];
  const gh = args => { calls.push(args); const q = args.at(-1); const ns = [...q.matchAll(/pullRequest\(number: (\d+)\)/g)].map(x => Number(x[1]));
    return JSON.stringify({ data: { repository: Object.fromEntries(ns.map(n => [`p${n}`, n === 3 ? null : { number: n }])) } }); };
  const got = fetchPrs(Array.from({ length: 120 }, (_, i) => i + 1), { gh });
  assert.equal(calls.length, 3); assert.equal(got.length, 119);
  assert.deepEqual(calls[0].slice(0, 2), ['api', 'graphql']);
});

test('CLI: --proof-manifest writes the manifest, leaves CHANGELOG.md and the fragments alone, and refuses device details', () => {
  const root = mkdtempSync(join(tmpdir(), 'changelog-'));
  mkdirSync(join(root, 'changes'));
  writeFileSync(join(root, 'changes', '7.md'), frag('feature', 'Walk on floors.'));
  const before = '# Changelog\n\n## 0.9.0 (2026-10-01)\n\n- Old.\n';
  writeFileSync(join(root, 'CHANGELOG.md'), before);
  writeFileSync(join(root, 'prs.json'), JSON.stringify(PRS));
  const out = join(root, 'proofs.json');
  const run = (...a) => execFileSync(process.execPath, [SCRIPT, '--root', root, ...a], { encoding: 'utf8', stdio: 'pipe' });
  assert.match(run('--proof-manifest', out, '--prs', join(root, 'prs.json'), '--version', '0.153.0'), /3 of 7 PR\(s\) with a proof clip/);
  assert.deepEqual(JSON.parse(readFileSync(out, 'utf8')), proofManifest(PRS, { version: '0.153.0' }));
  assert.equal(readFileSync(join(root, 'CHANGELOG.md'), 'utf8'), before);
  assert.deepEqual(readdirSync(join(root, 'changes')), ['7.md']);
  writeFileSync(join(root, 'leak.json'), JSON.stringify([{ ...PRS[0], title: `from ${['', 'Users', 'private-person', 'x'].join('/')}` }]));
  assert.throws(() => run('--proof-manifest', join(root, 'leak.json.out'), '--prs', join(root, 'leak.json')), /Publication blocked/);
  assert.equal(existsSync(join(root, 'leak.json.out')), false);
});

test('the repo fragments are valid', () => {
  readFragments(fileURLToPath(new URL('../../changes/', import.meta.url)));
});
