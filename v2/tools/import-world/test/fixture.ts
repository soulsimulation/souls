// Engine v2 X6 (#2819): the fixture, a recorded old world backed up with today's own tool.
//
// fixture.capture.json is a committed capture (#6405) of one old world's database (`<data>/worlds/<slug>/sim.db`, the
// launcher's layout): the hello-hamlet template, then a creator's edits, made with the old server's god mode on
// 7 Dec 2026 — a thing moved, a door shut, an image uploaded and hung, a kind the creator defined and placed twice,
// and a lamp and a two-floor house placed from the library. It holds the database's schema and every non-empty
// table's rows, and the ids the edits touched. The fixture writes that database back under the given folder, then
// today's nightly backup (tools/world-launcher/deploy/backup.mjs) copies it, and the copy's path is returned.
//
//   node v2/tools/import-world/test/fixture.ts [<dir>]      (from the repository root; default .local/import-world/fixture)
import { isMain } from '../../../../tools/lib/is-main.mjs';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { DatabaseSync, type SQLInputValue } from 'node:sqlite';

const ROOT = resolve(import.meta.dirname, '../../../..');
export const SLUG = 'x6-fixture';
const CAPTURE = join(import.meta.dirname, 'fixture.capture.json');

export type Fixture = { backup: string; upload: string; moved: string; movedTo: [number, number]; shut: string; placed: string[] };
type Capture = { format: 'import-world-fixture/1'; slug: string; fixture: Omit<Fixture, 'backup'>; schema: string[]; rows: Record<string, Record<string, SQLInputValue>[]> };

export function makeFixture(dir: string): Fixture {
  const capture = JSON.parse(readFileSync(CAPTURE, 'utf8')) as Capture;
  if (capture.format !== 'import-world-fixture/1' || capture.slug !== SLUG) throw new Error(`${CAPTURE}: not an ${SLUG} capture`);
  const data = join(dir, 'data'), dbFile = join(data, 'worlds', SLUG, 'sim.db');
  mkdirSync(join(data, 'worlds', SLUG), { recursive: true });
  rmSync(dbFile, { force: true });
  const db = new DatabaseSync(dbFile);
  try {
    db.exec('PRAGMA journal_mode = WAL');
    const later = capture.schema.filter((sql) => !/^CREATE TABLE/i.test(sql));
    db.exec('BEGIN');
    for (const sql of capture.schema.filter((sql) => /^CREATE TABLE/i.test(sql))) db.exec(sql);
    for (const [table, rows] of Object.entries(capture.rows)) for (const row of rows) {
      const cols = Object.keys(row);
      db.prepare(`INSERT INTO "${table}" (${cols.map((c) => `"${c}"`).join(', ')}) VALUES (${cols.map(() => '?').join(', ')})`).run(...cols.map((c) => row[c]!));
    }
    // Indexes and triggers after the rows, so no trigger rewrites a recorded row.
    for (const sql of later) db.exec(sql);
    db.exec('COMMIT');
  } finally { db.close(); }
  const out = join(dir, 'backup');
  execFileSync(process.execPath, [join(ROOT, 'tools/world-launcher/deploy/backup.mjs'), data, out], { stdio: 'pipe' });
  const day = readdirSync(out).filter((d) => /^\d{8}$/.test(d)).sort().at(-1)!;
  return { backup: join(out, day, 'worlds', `${SLUG}.db`), ...capture.fixture };
}

if (isMain(import.meta.url)) {
  console.log(JSON.stringify(makeFixture(resolve(process.argv[2] ?? '.local/import-world/fixture'))));
}
