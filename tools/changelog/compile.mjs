#!/usr/bin/env node
// Changelog fragments → CHANGELOG.md.
//
// Every user-visible PR adds `changes/<pr-number-or-slug>.md`:
//
//   ---
//   type: fix            # feature | fix | perf | docs | internal
//   ---
//   Souls keep their seat when a reader leaves the library.
//
// One line of body, written for people who use Souls. `internal` fragments are validated but left out of the
// public changelog. A PR with nothing to say carries the `no-changelog` label instead.
//
//   node tools/changelog/compile.mjs --check                       validate every fragment (CI)
//   node tools/changelog/compile.mjs --version <v> [--date YYYY-MM-DD] [--notes <file>] [--keep] [--dry-run]
//       fold the fragments into a new `## <v>` section at the top of CHANGELOG.md, write the same section to
//       --notes (for the GitHub Release), and delete the fragments (unless --keep). --dry-run prints the section.
//   node tools/changelog/compile.mjs --version <v> --date <d> --out <file>
//       write CHANGELOG.md with the new section to <file> instead; the tree (CHANGELOG.md and the fragments) is left as
//       it is. release.yml's ship job builds the web app from it (SIM_CHANGELOG_FILE), so the public changelog page
//       shows the release it ships (#393); publish later writes the same section into the committed CHANGELOG.md.
//   node tools/changelog/compile.mjs --proof-manifest <file> (--range <from>..<to> | --prs <prs.json>) [--version <v>]
//       write the release proof manifest (#5782) and nothing else: each merged PR in the release that links a proof
//       clip, with its title, author, tier, clip URLs and their `<clip>.meta.json` when the body links one. --range
//       reads the PR numbers from the squash subjects on main (`(#n)` at the end) and their bodies through `gh api
//       graphql`; --prs reads the same fields from a JSON array. The changelog and the fragments are not touched.
import { isMain } from '../lib/is-main.mjs';
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const TYPES = ['feature', 'fix', 'perf', 'docs', 'internal'];
const HEADINGS = { feature: 'Features', fix: 'Fixes', perf: 'Performance', docs: 'Documentation' };
const NOT_FRAGMENTS = new Set(['README.md', '_template.md']);
export const HEADER = '# Changelog\n\nUser-facing changes to Souls, newest first. Each release is compiled from `changes/` fragments.\n' +
  '\nSouls is in alpha, so releases are numbered 0.N (patches 0.N.x) and 1.0 is kept for the first stable release. On\n' +
  '2026-11-09 the earlier releases 1.1 to 4.18 were renumbered 0.1 to 0.122, in the same order and with no gaps (3.0 is\n' +
  '0.5, 4.0 is 0.105, 4.18 is 0.122); [#1500](https://github.com/soulsimulation/soulsimulation/issues/1500) has the full map.\n';

export function parseFragment(name, text) {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n([\s\S]*)$/.exec(text);
  if (!m) throw Error(`${name}: needs front matter between --- lines`);
  const meta = Object.fromEntries(m[1].split(/\r?\n/).map(l => l.replace(/\s+#.*$/, '').trim()).filter(Boolean).map(l => {
    const i = l.indexOf(':');
    if (i < 0) throw Error(`${name}: bad front matter line "${l}"`);
    return [l.slice(0, i).trim(), l.slice(i + 1).trim().replace(/^["']|["']$/g, '')];
  }));
  if (!TYPES.includes(meta.type)) throw Error(`${name}: type must be one of ${TYPES.join('|')} (got "${meta.type ?? ''}")`);
  const lines = m[2].split(/\r?\n/).map(l => l.trim()).filter(Boolean);
  if (lines.length !== 1) throw Error(`${name}: body must be exactly one user-facing line (got ${lines.length})`);
  const line = lines[0].replace(/^[-*]\s+/, '');
  const slug = name.replace(/\.md$/, '');
  const pr = meta.pr || (/^\d+$/.test(slug) ? slug : null);
  if (pr && !/^\d+$/.test(String(pr))) throw Error(`${name}: pr must be a number`);
  return { name, slug, type: meta.type, line, pr: pr ? Number(pr) : null };
}

export function readFragments(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter(f => f.endsWith('.md') && !NOT_FRAGMENTS.has(f)).sort()
    .map(f => parseFragment(f, readFileSync(join(dir, f), 'utf8')));
}

export function renderSection(version, date, fragments) {
  const out = [`## ${version} (${date})`, ''];
  for (const type of TYPES.filter(t => HEADINGS[t])) {
    const items = fragments.filter(f => f.type === type).sort((a, b) => (a.pr ?? Infinity) - (b.pr ?? Infinity) || a.slug.localeCompare(b.slug));
    if (!items.length) continue;
    out.push(`### ${HEADINGS[type]}`, '', ...items.map(f => `- ${f.line}${f.pr ? ` (#${f.pr})` : ''}`), '');
  }
  if (out.length === 2) out.push('Internal changes only.', '');
  return out.join('\n');
}

/** Inserts the section above the first existing release (`## `). The intro above it is HEADER: the compiler owns it, so
 *  a changed header (#949: the product is Souls) reaches CHANGELOG.md at the next release without a hand edit to this
 *  append-only file. Every release section is kept byte for byte. */
export function insertSection(changelog, section) {
  const i = changelog.search(/^## /m);
  if (i < 0) return `${HEADER}\n${section}`;
  return `${HEADER}\n${section}\n${changelog.slice(i)}`;
}

export const PROOF_MANIFEST_SCHEMA = 'souls-release-proofs/1';
const CLIP_EXT = /\.(mp4|webm|mov|m4v)$/i;

/** One PR's manifest entry, or null when its body links no proof clip (never a placeholder). A clip is a video file
 *  under the PR's own `https://cdn.soul.game/proofs/pr-<n>/` (where tools/proof/upload.mjs puts it); a clip linked
 *  from another PR's folder is that PR's credit, not this one's. The tier is the body's `Tier: Tn` line, raised by a
 *  `tier:Tn` label as tier.mjs does. `author` accepts GraphQL (`{ login }`), REST (`user.login`) or a plain login. */
export function proofEntry(pr) {
  const number = Number(pr.number), body = String(pr.body ?? '');
  const own = `https://cdn.soul.game/proofs/pr-${number}/`;
  const links = [...new Set([...body.matchAll(/https:\/\/[^\s)<>\]"'`]+/g)].map(m => m[0].replace(/[.,;:]+$/, '')))];
  const mine = links.filter(u => u.startsWith(own) && /^[A-Za-z0-9._-]+$/.test(u.slice(own.length)));
  const clips = mine.filter(u => CLIP_EXT.test(u)).map(url => mine.includes(`${url}.meta.json`) ? { url, meta: `${url}.meta.json` } : { url });
  if (!clips.length) return null;
  const labels = (Array.isArray(pr.labels) ? pr.labels : pr.labels?.nodes ?? []).map(l => typeof l === 'string' ? l : l.name);
  const tiers = [/^\s*(?:[-*]\s*)?\**tier\**\s*:?\s*\**\s*(T[0-4])\b/im.exec(body)?.[1], ...labels.map(l => /^tier:(T[0-4])$/.exec(l)?.[1])].filter(Boolean);
  const author = typeof pr.author === 'string' ? pr.author : pr.author?.login ?? pr.user?.login ?? null;
  return { number, title: String(pr.title ?? ''), author, tier: tiers.sort().at(-1) ?? null, clips };
}

/** The manifest for a release: entries for merged PRs with a clip, in PR order. A PR known to be unmerged (GraphQL
 *  `merged: false`, REST `merged_at: null`) is left out. */
export function proofManifest(prs, { version = null, range = null } = {}) {
  const entries = prs.filter(p => p.merged !== false && p.merged_at !== null).map(proofEntry).filter(Boolean)
    .sort((a, b) => a.number - b.number);
  return { schema: PROOF_MANIFEST_SCHEMA, version, range, prs: entries };
}

/** PR numbers squash-merged in a git range: the `(#n)` that ends each first-parent subject. */
export function prNumbersInRange(range, { root, git = (args) => execFileSync('git', ['-C', root, ...args], { encoding: 'utf8' }) } = {}) {
  return [...new Set(git(['log', '--first-parent', '--format=%s', range]).split('\n').map(s => /\(#(\d+)\)\s*$/.exec(s)?.[1]).filter(Boolean).map(Number))];
}

/** Title, author, body, labels and merge state for PR numbers, 50 to a `gh api graphql` call. */
export function fetchPrs(numbers, { repo = 'soulsimulation/soulsimulation', gh = (args) => execFileSync('gh', args, { encoding: 'utf8', maxBuffer: 64 << 20 }) } = {}) {
  const [owner, name] = repo.split('/'), out = [];
  for (let i = 0; i < numbers.length; i += 50) {
    const part = numbers.slice(i, i + 50);
    const fields = part.map(n => `p${n}: pullRequest(number: ${n}) { number title body merged author { login } labels(first: 30) { nodes { name } } }`).join('\n');
    const res = JSON.parse(gh(['api', 'graphql', '-f', `query=query { repository(owner: "${owner}", name: "${name}") {\n${fields}\n} }`]));
    out.push(...Object.values(res.data.repository).filter(Boolean));
  }
  return out;
}

async function writeProofManifest(opt, root) {
  const range = opt('--range') ?? null;
  if (!range === !opt('--prs')) { console.error('usage: compile.mjs --proof-manifest <file> (--range <from>..<to> | --prs <prs.json>) [--version <v>]'); return 2; }
  const prs = range ? fetchPrs(prNumbersInRange(range, { root })) : JSON.parse(readFileSync(resolve(opt('--prs')), 'utf8'));
  const manifest = proofManifest(prs, { version: opt('--version') ?? null, range });
  const { assertPublishable } = await import('../proof/publication.mjs');
  assertPublishable(manifest);
  writeFileSync(resolve(opt('--proof-manifest')), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`proof manifest: ${manifest.prs.length} of ${prs.length} PR(s) with a proof clip -> ${opt('--proof-manifest')}`);
  return 0;
}

async function main(argv) {
  const opt = k => { const i = argv.indexOf(k); return i >= 0 ? argv[i + 1] : undefined; };
  const root = resolve(opt('--root') || fileURLToPath(new URL('../../', import.meta.url)));
  if (opt('--proof-manifest')) return writeProofManifest(opt, root);
  const dir = join(root, 'changes'), file = join(root, 'CHANGELOG.md');
  const fragments = readFragments(dir); // throws on the first invalid fragment
  if (argv.includes('--check')) { console.log(`changelog: ${fragments.length} valid fragment(s)`); return 0; }
  const version = opt('--version');
  if (!version) { console.error('usage: compile.mjs --check | --version <v> [--date YYYY-MM-DD] [--notes <file>] [--keep] [--dry-run] [--out <file>]'); return 2; }
  const date = opt('--date') || new Date().toISOString().slice(0, 10);
  const existing = existsSync(file) ? readFileSync(file, 'utf8') : '';
  if (new RegExp(`^## ${version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')} `, 'm').test(existing)) throw Error(`CHANGELOG.md already has ${version}`);
  const section = renderSection(version, date, fragments);
  if (argv.includes('--dry-run')) { console.log(section); return 0; }
  if (opt('--out')) {
    writeFileSync(resolve(opt('--out')), insertSection(existing, section));
    console.log(`changelog: ${version} with ${fragments.length} fragment(s) -> ${opt('--out')} (tree unchanged)`);
    return 0;
  }
  writeFileSync(file, insertSection(existing, section));
  if (opt('--notes')) writeFileSync(resolve(opt('--notes')), section.split('\n').slice(2).join('\n'));
  if (!argv.includes('--keep')) for (const f of fragments) rmSync(join(dir, f.name));
  console.log(`changelog: ${version} with ${fragments.length} fragment(s)`);
  return 0;
}

if (isMain(import.meta.url)) {
  main(process.argv.slice(2)).then(code => { process.exitCode = code; }, e => { console.error(`changelog: ${e.message}`); process.exitCode = 1; });
}
