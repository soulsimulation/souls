// What a client offers for a placed thing is what the world runs for it (#7194). A world map (content/worlds/<world>/
// map.json) gives each placed def's copies an entry (`entry`, what the world runs: the import's field 27) and a kind
// name (`kind`, else the def's own name as the import names it: core/notice-board@1 is eden:notice_board). A client
// reads the kind name and offers that entry's forms from the catalog; the world runs the copies' entry. So where the
// kind name is itself a catalog entry, every form it lists must be one the copies' entry has, or the world refuses it
// form-unknown (Eden's street boards listed take_notice from eden:notice_board while they ran eden:pin_board).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';

const root = new URL('../../', import.meta.url).pathname;
const read = (p) => JSON.parse(readFileSync(p, 'utf8'));

function entries() {
  const out = new Map();
  const walk = (dir) => {
    for (const d of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, d.name);
      if (d.isDirectory()) walk(p);
      else if (d.name.endsWith('.json')) { const e = read(p); if (e.format === 'souls-entry/1') out.set(e.kind, e); }
    }
  };
  walk(join(root, 'content/kinds'));
  return out;
}

/** The kind name the import gives a library def's copies (export.ts kindName, then import-eden kind_name): core/<x>@n
 *  and eden/<x>@n are eden:<x>, `-` as `_`. Null for a def it names otherwise. */
const kindNameOf = (def) => { const m = /^(?:core|eden)\/([a-z][a-z0-9-]*)@\d+$/.exec(def); return m ? `eden:${m[1].replace(/-/g, '_')}` : null; };

test('every form the kind name of a placed copy lists is one its entry runs', () => {
  const kinds = entries(), gaps = [];
  for (const world of readdirSync(join(root, 'content/worlds'))) {
    const file = join(root, 'content/worlds', world, 'map.json');
    if (!existsSync(file)) continue;
    for (const row of read(file).rows ?? []) {
      if (!row.entry || !row.def) continue;
      const named = row.kind ?? kindNameOf(row.def);
      if (!named || named === row.entry || !kinds.has(named)) continue;
      const runs = Object.keys(kinds.get(row.entry)?.forms ?? {});
      for (const form of Object.keys(kinds.get(named).forms ?? {}))
        if (!runs.includes(form)) gaps.push(`${world}: ${row.def} is named ${named}, which lists ${form}; its entry ${row.entry} has no ${form}`);
    }
  }
  assert.deepEqual(gaps, []);
});
