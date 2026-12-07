// #6355: a browser that blocks site storage throws on reading `localStorage` or `sessionStorage`; one bare read in
// a part every visitor reaches killed the world page. New code reaches storage through `src/browser-storage.ts`
// (`local()`, `session()`). The files below guard every use they have today (each inside a `try`) and keep it; a file
// not on this list, or a listed file with more uses than its count, fails here.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const SRC = fileURLToPath(new URL('../src/', import.meta.url));

/** Each file allowed to name the stores, with its count of uses today (all guarded). */
const GUARDED: Record<string, number> = {
  'browser-storage.ts': 4,
  'god-ui/god-api.ts': 14,
  'god-ui/god-early.ts': 4,
  'god-ui/governance-api.ts': 2,
  'god-ui/HomeSouls.tsx': 3,
  'god-ui/window-approvals.ts': 2,
  'GodPanel.tsx': 3,            // the intro and paired marks, each in a `try`
  'MySouls.tsx': 3,
  'soul-recency.ts': 3,
  'touch/hints.tsx': 2,
  'dialogue-threads.ts': 2,
  'WorldPlacePreviews.ts': 6,
  'audio-settings.ts': 1,
  'visitor-counts.ts': 2,
  'v2-engine/stream-format.ts': 1,
  'BringAgent.tsx': 1,
  'main.tsx': 3,                // readAsked and writeAsked only
  'LauncherRoot.tsx': 3,        // readAsked and writeAsked only
  'useSouls.ts': 1,             // sim.hiddenReleaseMs only
};

/** Source text with comments removed (block comments, and line comments not inside a URL or a string's `//`). */
export function stripComments(s: string): string {
  return s.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:'"`\\])\/\/.*$/gm, '$1');
}

export function storageUses(source: string): number {
  return (stripComments(source).match(/\b(?:localStorage|sessionStorage)\b/g) ?? []).length;
}

/** Each file over its allowance: `file: n uses, m allowed`. */
export function unguarded(files: Iterable<[string, string]>, allowed: Record<string, number> = GUARDED): string[] {
  const out: string[] = [];
  for (const [file, source] of files) {
    const n = storageUses(source), may = allowed[file] ?? 0;
    if (n > may) out.push(`${file}: ${n} uses of localStorage/sessionStorage, ${may} allowed`);
  }
  return out;
}

function* sources(dir: string): Generator<[string, string]> {
  for (const f of readdirSync(dir)) {
    const p = join(dir, f);
    if (statSync(p).isDirectory()) yield* sources(p);
    else if (/\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f)) yield [relative(SRC, p).split('\\').join('/'), readFileSync(p, 'utf8')];
  }
}

test('A3: no file in apps/web/src reaches browser storage except through browser-storage.ts or its guarded list', () => {
  assert.deepEqual(unguarded(sources(SRC)), [], 'use local() or session() from src/browser-storage.ts, with writes in a try');
});

test('A3: the check catches a bare read added to a file not on the list, and ignores comments', () => {
  assert.deepEqual(unguarded([['Shell.tsx', "const v = localStorage.getItem('k');"]]), ['Shell.tsx: 1 uses of localStorage/sessionStorage, 0 allowed']);
  assert.deepEqual(unguarded([['Shell.tsx', '// sessionStorage keeps it\n/* localStorage */ const a = 1;']]), []);
  assert.deepEqual(unguarded([['GodPanel.tsx', `${readFileSync(join(SRC, 'GodPanel.tsx'), 'utf8')}\nlocalStorage.getItem('x');`]]).length, 1);
});
