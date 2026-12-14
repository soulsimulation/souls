import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { liveSouls, pageIdOf, pageNameOf, pressRetire, retireLeftovers, said, worldLines } from './retire-leftovers.mjs';

const HAZEL = { soul: 'soul-7.1', name: 'Hazel', world: 'eden' }, WREN = { soul: 'soul-7.2', name: 'Wren', world: 'eden' }, ROOK = { soul: 'soul-9.4', name: 'Rook', world: 'camp-x1' };

/** A directory that holds one signed-in account's Souls; `retire` takes one off its list. */
function directory(souls) {
  const d = { souls: [...souls], asked: [], retire: (soul) => { d.souls = d.souls.filter((s) => s.soul !== soul); } };
  d.account = async (path) => { d.asked.push(path); return { status: 200, body: { souls: d.souls } }; };
  return d;
}

test('#8080: every live Soul of the account is retired by the page\'s press, once each, and the list is what says so', async () => {
  const d = directory([HAZEL, WREN, ROOK]), pressed = [];
  // #8081: the page says "Not retired" of a Soul the directory retired
  const done = await retireLeftovers(d.account, async (r) => { pressed.push(r.name); d.retire(r.soul); return r.name === 'Wren' ? 'the page said "Not retired. You can try again."' : null; }, { waitMs: 0 });
  assert.deepEqual(pressed, ['Hazel', 'Wren', 'Rook']);
  assert.deepEqual(done, { retired: [HAZEL, WREN, ROOK], left: [] });
  assert.deepEqual([...new Set(d.asked)], ['/v1/account/souls'], 'the tool itself only reads: the page retires');
});

test('#8080: a Soul still listed is left, with why; one that fails stops no other; one that came meanwhile is named', async () => {
  const d = directory([HAZEL, WREN, ROOK]);
  const done = await retireLeftovers(d.account, async (r) => {
    if (r.name === 'Hazel') throw new Error('Timeout 60000ms exceeded.\nCall log: …');
    if (r.name === 'Wren') return null;   // the page took the row off, and the directory kept the Soul
    d.retire(r.soul); d.souls.push({ soul: 'soul-9.5', name: 'New', world: 'eden' });
    return null;
  }, { waitMs: 0 });
  assert.deepEqual(done.retired, [ROOK]);
  assert.deepEqual(done.left.map((r) => [r.name, r.why]), [['Hazel', 'Timeout 60000ms exceeded.'], ['Wren', 'the page said nothing'], ['New', 'it came during the run']]);
});

test('#8080: an account with no live Soul passes with nothing pressed; one that cannot be read is never taken for empty', async () => {
  const lines = [], press = () => assert.fail('nothing to press');
  assert.deepEqual(await retireLeftovers(directory([]).account, press, { log: (l) => lines.push(l) }), { retired: [], left: [] });
  assert.deepEqual(lines, ['the test person has no live Soul: nothing to retire']);
  await assert.rejects(retireLeftovers(async () => ({ status: 0 }), press), /could not be read \(signed out\)/);
  await assert.rejects(liveSouls(async () => ({ status: 200, body: null })), /could not be read \(200\)/);
});

/** A world's page as `pressRetire` drives it: the account panel's rows, and the question each Retire asks. */
function fakePage(rows, { question = (name) => `Retire ${name} for good? ${name} leaves every world and cannot come back.`, note = null } = {}) {
  const p = { went: [], answers: [], on: (_, f) => { p.dialog = f; }, off: () => { p.dialog = null; } };
  p.goto = async (url) => { p.went.push(url); };
  p.evaluate = async () => {};
  const row = (id) => ({
    waitFor: async () => { if (!rows.has(id)) throw new Error('no such row'); },
    count: async () => (rows.has(id) ? 1 : 0),
    getByRole: (_, { name }) => ({ click: async () => {
      assert.equal(name, `Retire ${rows.get(id)}`);
      p.dialog({ type: () => 'confirm', message: () => question(rows.get(id)), accept: async () => { p.answers.push('yes'); if (!note) rows.delete(id); }, dismiss: async () => { p.answers.push('no'); } });
    } }),
    locator: () => ({ textContent: async () => note ?? (p.answers.at(-1) === 'no' ? 'kept' : null) }),
  });
  p.locator = (sel) => (sel === '#soul-panel' ? { waitFor: async () => {} } : { locator: (s) => row(/^\[data-account-soul="(.+)"\]$/.exec(s)[1]) });
  return p;
}

test('#8080: Retire is pressed on that Soul\'s own row, and only the question about that Soul is answered yes', async () => {
  const rows = new Map([['s_7_1', 'Hazel'], ['s_7_2', 'Wren']]), p = fakePage(rows);
  assert.equal(await pressRetire(p, 'https://soul.game', HAZEL), null);
  assert.deepEqual([...rows.values()], ['Wren']);
  assert.deepEqual(p.answers, ['yes']);
  assert.equal(p.went.at(-1), 'https://soul.game/w/eden/#soul/s_7_1');
  const other = fakePage(new Map([['s_7_2', 'Wren']]), { question: () => 'Leave this world?' });
  assert.equal(await pressRetire(other, 'https://soul.game', WREN), 'the page said "kept"');
  assert.deepEqual(other.answers, ['no']);
  assert.equal(await pressRetire(fakePage(new Map([['s_7_2', 'Wren']]), { note: 'Not retired. You can try again.' }), 'https://soul.game', WREN), 'the page said "Not retired. You can try again."');
  assert.match(await pressRetire({}, 'https://soul.game', { soul: 'soul-1.1', name: null, world: null }), /in no world/);
});

test('#8080: a public line names Eden and no other world, and the ids and words are the page\'s own', () => {
  assert.equal(said(HAZEL), 'Hazel (Eden)');
  assert.equal(said({ ...ROOK, name: 'Rook\n::error::x' }), 'Rook ::error::x (another world)');
  assert.equal(pageNameOf({ name: ' ' }), 'Your Soul');
  const src = (f) => readFileSync(new URL(`../../apps/web/src/${f}`, import.meta.url), 'utf8');
  const body = (text, at) => text.slice(text.indexOf(at)).split('`')[1];
  assert.equal(body(src('v2-engine/bridge.ts'), 'export const soulIdOf'), body(readFileSync(new URL('./retire-leftovers.mjs', import.meta.url), 'utf8'), 'export const pageIdOf'));
  assert.equal(pageIdOf('soul-7.1'), 's_7_1');
  assert.ok(src('soul-retire.ts').includes('`Retire ${name} for good? '));
  assert.ok(src('SoulAccount.tsx').includes('<li data-account-soul={row.id}>') && src('SoulAccount.tsx').includes('>Retire {name}</button>'));
  assert.ok(src('Shell.tsx').includes('id="account-panel"') && src('Shell.tsx').includes('id="soul-panel"'));
});

test('#8080: the workflow retires only when a person chose it, in a dispatch of its own', () => {
  const yml = readFileSync(new URL('../../.github/workflows/first-day.yml', import.meta.url), 'utf8');
  assert.match(yml, /if: github\.event_name == 'workflow_dispatch' && github\.event\.inputs\.what == 'retire-leftovers'\n/);
  assert.equal(yml.split('retire-leftovers.mjs --site').length, 2);
});

test('#8195: the summary names each check world and its answer, the standing world kept, and only counts the others', () => {
  assert.deepEqual(worldLines({ rows: [{ world: 'first-day-213t041017', answer: 'archived' }, { world: 'god-walk-6303', answer: 'pending' }, { world: 'walk-1', answer: 'world-missing' }],
    kept: [{ world: 'release-look', why: 'the release look\'s standing world' }], others: 2 }), [
    'archived first-day-213t041017', 'left god-walk-6303: pending', 'not running walk-1: world-missing',
    'kept release-look: the release look\'s standing world', 'kept 2 other worlds (not a check\'s)', 'archived 1 check world; 1 still running']);
  assert.deepEqual(worldLines({ rows: [], kept: [], others: 0 }), ['no check world to archive']);
});

test('#8195: the workflow passes the named worlds to retire-leftovers', () => {
  const yml = readFileSync(new URL('../../.github/workflows/first-day.yml', import.meta.url), 'utf8');
  assert.match(yml, /retire-leftovers\.mjs --site "\$SIM_ORIGIN" --out "\$PER_RUN\/out\/raw" --worlds "\$NAMES"/);
});
