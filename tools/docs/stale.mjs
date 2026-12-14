#!/usr/bin/env node
// Advice, never a gate (#8156): the docs pages whose local `sources` changed in git after the page's `updated` date,
// one line per page and source, so a writer can tell which pages may have gone stale. A source given as a URL (the Soul
// client's files live in the soulsimulation/soul repository) is not checked. Always exits 0.
//
//   node tools/docs/stale.mjs [--dir docs/site]
import { isMain } from '../lib/is-main.mjs';
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { NOT_PAGES, ROOT, SITE, frontmatter } from './lint.mjs';

function* walk(dir) { for (const e of readdirSync(dir).sort()) { const p = join(dir, e); if (statSync(p).isDirectory()) yield* walk(p); else if (p.endsWith('.md') && !NOT_PAGES.has(e)) yield p; } }

/** The day (YYYY-MM-DD) of the last commit that changed `source`, or null when git has none. */
export function lastChanged(source) {
  try { return execFileSync('git', ['-C', ROOT, 'log', '-1', '--format=%cs', '--', source], { encoding: 'utf8' }).trim() || null; } catch { return null; }
}

/** Each page with a local source changed after its `updated` date: `{page, updated, source, changed}`, in page order. */
export function stalePages(dir = SITE, { changedAt = lastChanged } = {}) {
  const out = [], seen = new Map();
  for (const file of walk(dir)) {
    const d = frontmatter(readFileSync(file, 'utf8'))?.data;
    if (!d || typeof d.updated !== 'string' || !Array.isArray(d.sources)) continue;
    for (const source of d.sources) {
      if (/^https?:\/\//.test(source)) continue;
      if (!seen.has(source)) seen.set(source, changedAt(source));
      const changed = seen.get(source);
      if (changed && changed > d.updated) out.push({ page: relative(ROOT, file), updated: d.updated, source, changed });
    }
  }
  return out;
}

if (isMain(import.meta.url)) {
  const i = process.argv.indexOf('--dir'), dir = i > 0 ? resolve(process.argv[i + 1]) : SITE;
  const stale = stalePages(dir);
  for (const s of stale) console.log(`${s.page} (updated ${s.updated}): ${s.source} changed ${s.changed}`);
  console.log(stale.length ? `${new Set(stale.map((s) => s.page)).size} page(s) may be stale (advice only)` : 'no stale pages');
}
