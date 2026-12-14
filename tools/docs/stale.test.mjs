// tools/docs/stale.mjs (#8156): a page is listed for each local source changed after its `updated` date; URLs are not checked.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { stalePages } from './stale.mjs';

test('stale pages: local sources changed after the page date, URLs skipped, each source asked once', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'docs-stale-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const page = (sources) => `---\ntitle: A\ndescription: d\naudience: both\nupdated: 2026-12-01\nsources:\n${sources.map((s) => `  - ${s}\n`).join('')}---\n\n# A\n`;
  writeFileSync(join(dir, 'a.md'), page(['new.mjs', 'old.mjs', 'https://github.com/soulsimulation/soul/blob/main/skill/SKILL.md']));
  writeFileSync(join(dir, 'b.md'), page(['new.mjs', 'gone.mjs']));
  const asked = [], days = { 'new.mjs': '2026-12-05', 'old.mjs': '2026-11-20', 'gone.mjs': null };
  const out = stalePages(dir, { changedAt: (s) => { asked.push(s); return days[s]; } });
  assert.deepEqual(out.map((s) => [s.page.split('/').pop(), s.source, s.changed]), [['a.md', 'new.mjs', '2026-12-05'], ['b.md', 'new.mjs', '2026-12-05']]);
  assert.deepEqual(asked, ['new.mjs', 'old.mjs', 'gone.mjs']);
});
