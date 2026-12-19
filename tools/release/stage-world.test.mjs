// The setup of a live sitting on the real site (#6499, #8291): one world, off the list, its creator and Souls approved
// by exact request. The directory here is a small stand-in with the real one's answers (pairing/route.rs, worlds/list/http.rs).
import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { approvePairs, endWorld, main, makeWorld, pairsOf, publicKeyOf, quiet, seal, worldName, wrongCard } from './stage-world.mjs';

const GRANT = `creator-${'ab'.repeat(16)}-0`, OTHERS = `creator-${'cd'.repeat(16)}-0`, SITE = 'https://soul.game';
const dir = mkdtempSync(join(tmpdir(), 'stage-world-'));
after(() => rmSync(dir, { recursive: true, force: true }));

/** The test person at a directory holding `worlds` (rows) and `requests` (code → card). */
function site({ worlds = [], requests = {}, unlist = () => ({ status: 200, body: { ok: true, unlisted: true } }) } = {}) {
  const s = { worlds, requests, souls: [], asked: [], approved: [], created: 0 };
  s.owner = {
    page: {}, close: async () => {}, owned: async () => [{ grant: GRANT }, ...s.souls.map((x) => ({ grant: x.soul }))],
    post: async (path, body = {}) => {
      s.asked.push(path);
      if (path === '/v1/worlds/mine') return { status: 200, body: { worlds: s.worlds.map((w) => ({ ...w })) } };
      if (path === '/__sim/worlds') {
        s.created++;
        s.worlds.push({ name: body.name.toLowerCase().replace(/ /g, '-'), label: body.name, template: body.template, ready: true });
        return { status: 201, body: { slug: s.worlds.at(-1).name } };
      }
      const u = /^\/__sim\/worlds\/([^/]+)\/unlisted$/.exec(path);
      if (u) { const a = unlist(s); if (a.status === 200) s.worlds.find((w) => w.name === u[1]).unlisted = true; return a; }
      if (path === '/v1/account/souls') return { status: 200, body: { souls: s.souls } };
      if (path === '/v1/account/souls/retire') { s.souls = s.souls.filter((x) => x.soul !== body.soul); return { status: 200, body: {} }; }
      const card = s.requests[body.code];
      if (path === '/v1/pair/show') return !card ? { status: 404, body: { refused: 'unknown-code' } } : card.answered ? { status: 410, body: { refused: 'already-approved' } } : { status: 200, body: card };
      if (path === '/v1/pair/approve') {
        assert.equal(body.confirm, true);
        s.approved.push(body.code);
        const soul = card.soul ?? `soul-${'0'.repeat(31)}${s.souls.length + 1}-0`;
        if (card.scope === 'soul') s.souls.push({ soul, name: card.name, world: card.world });
        return { status: 200, body: { approved: true, soul } };
      }
      return { status: 404, body: {} };
    },
  };
  s.request = async (url) => ({ ok: true, json: async () => (String(url).endsWith('/worlds.json')
    ? { worlds: s.worlds.filter((w) => !w.unlisted).map((w) => ({ slug: w.name })) }
    : { world: { unlisted: s.worlds.find((w) => String(url).endsWith(`/${w.name}`))?.unlisted === true } }) });
  return s;
}
const STAGE = { name: 'rack-demo', label: 'Rack demo', template: 'empty', unlisted: true, ready: true };
const creator = (over = {}) => ({ scope: 'creator', world: 'rack-demo', soul: GRANT, name: null, former: null, label: 'souls-god.mjs', device: 'a-machine', ...over });
const soul = (name, over = {}) => ({ scope: 'soul', world: 'rack-demo', soul: null, name, former: null, label: 'agent', device: 'a-machine', ...over });
const approve = (s, text) => approvePairs(s.owner, { world: 'rack-demo', pairs: pairsOf(text) });

test('a world is made from the Empty plain once, unlisted, and read off the public list; the same name again makes no second', async () => {
  const s = site(), make = () => makeWorld(s.owner, { site: SITE, name: ' Rack  demo ', request: s.request, everyMs: 1 });
  assert.deepEqual(await make(), { world: 'rack-demo', made: true });
  assert.deepEqual(s.worlds, [{ ...STAGE }]);
  assert.deepEqual(await make(), { world: 'rack-demo', made: false });
  assert.equal(s.created, 1);
  assert.equal(s.worlds.length, 1);
});

test('a run stopped between the make and the unlisting is finished by the same name, also while the world is being placed', async () => {
  const s = site({ worlds: [{ ...STAGE, unlisted: false, ready: false }] });
  const post = s.owner.post;
  let reads = 0;
  s.owner.post = async (path, body) => { if (path === '/v1/worlds/mine' && ++reads === 3) s.worlds[0].ready = true; return post(path, body); };
  assert.deepEqual(await makeWorld(s.owner, { site: SITE, name: 'Rack demo', request: s.request, everyMs: 1 }), { world: 'rack-demo', made: false });
  assert.equal(s.created, 0);
  assert.equal(s.worlds[0].unlisted, true);
});

test('a world that stays on the public list fails the step and says so', async () => {
  const refused = site({ unlist: () => ({ status: 503, body: { code: 'directory.unavailable' } }) });
  await assert.rejects(makeWorld(refused.owner, { site: SITE, name: 'Rack demo', request: refused.request, everyMs: 1 }), /NOT off the public list \(directory\.unavailable\)/);
  const shown = site();
  const request = async (url) => ({ ok: true, json: async () => (String(url).endsWith('.json') ? { worlds: [{ slug: 'rack-demo' }] } : { world: { unlisted: true } }) });
  await assert.rejects(makeWorld(shown.owner, { site: SITE, name: 'Rack demo', request, everyMs: 1 }), /NOT off the public list \(the public list still shows it\)/);
});

test('another world\'s name, and a world of another template, are never taken', async () => {
  for (const name of ['eden', 'Release look', 'release-look', 'walk-1', 'First-day x', '', 'a;b', 'x'.repeat(41)]) assert.throws(() => worldName(name), /name/);
  const s = site({ worlds: [{ ...STAGE, template: 'mars-camp' }] });
  await assert.rejects(makeWorld(s.owner, { site: SITE, name: 'Rack demo', request: s.request }), /was not made from empty/);
  assert.equal(s.created, 0);
});

test('exactly the creator and the Souls asked for are approved, each by its own code', async () => {
  const s = site({ worlds: [{ ...STAGE }], requests: { 'BBBB-BBBB': creator(), 'CCCC-CCCC': soul('Foreman'), 'DDDD-DDDD': soul('Ada') } });
  assert.deepEqual(await approve(s, 'creator=BBBBBBBB, Foreman=cccc-cccc'), [{ name: 'creator' }, { name: 'Foreman' }]);
  assert.deepEqual(s.approved, ['BBBB-BBBB', 'CCCC-CCCC'], 'Ada waits: nobody named her code');
});

test('a stranger\'s creator request under the right name is not approved: not by name, and not when its code is given', async () => {
  // the stranger's request looks the same on a card, and waits in the same minutes
  const s = site({ worlds: [{ ...STAGE }], requests: { 'BBBB-BBBB': creator(), 'FFFF-FFFF': creator(), 'GGGG-GGGG': creator({ soul: OTHERS }) } });
  await approve(s, 'creator=BBBB-BBBB');
  assert.deepEqual(s.approved, ['BBBB-BBBB']);
  await assert.rejects(approve(s, 'creator=GGGG-GGGG'), /nothing was approved\. creator: it asks for another person's creator/);
  assert.deepEqual(s.approved, ['BBBB-BBBB']);
});

test('a creator request for another world, or for none, is not approved', async () => {
  for (const world of ['release-look', null]) {
    const s = site({ worlds: [{ ...STAGE }], requests: { 'BBBB-BBBB': creator({ world }), 'CCCC-CCCC': soul('Ada') } });
    await assert.rejects(approve(s, 'creator=BBBB-BBBB,Ada=CCCC-CCCC'), /nothing was approved\. creator: it asks for another world/);
    assert.deepEqual(s.approved, [], 'one wrong request and the right ones wait too');
  }
});

test('a Soul request is a new Soul of that name in that world, or nothing', async () => {
  const at = { world: 'rack-demo', grant: GRANT };
  assert.equal(wrongCard(soul('Ada'), { name: 'Ada' }, at), null);
  assert.match(wrongCard(soul('Ada'), { name: 'Bo' }, at), /another name/);
  assert.match(wrongCard(soul('Ada', { world: 'eden' }), { name: 'Ada' }, at), /another world/);
  assert.match(wrongCard(soul('Ada', { soul: 'soul-x' }), { name: 'Ada' }, at), /exists/);
  assert.match(wrongCard(creator(), { name: 'Ada' }, at), /asks for a creator, not a Soul/);
  assert.match(wrongCard(soul('creator'), { name: 'creator' }, at), /asks for a Soul, not a creator/);
  const s = site({ worlds: [{ ...STAGE }], requests: { 'CCCC-CCCC': soul('Ada'), 'DDDD-DDDD': soul('Ada') } });
  await approve(s, 'Ada=CCCC-CCCC');
  await assert.rejects(approve(s, 'Ada=DDDD-DDDD'), /already has this person's Soul of that name/);
  await assert.rejects(approve(s, 'Bo=HHHH-HHHH'), /Bo: its request cannot be approved \(unknown-code\)/);
  assert.deepEqual(s.approved, ['CCCC-CCCC']);
});

test('approvals are only for a sitting\'s world of the test person', async () => {
  for (const [row, why] of [[{ ...STAGE, name: 'other' }, /holds no world/], [{ ...STAGE, unlisted: false }, /on the public list/], [{ ...STAGE, template: 'mars-camp' }, /not made from empty/]]) {
    const s = site({ worlds: [row], requests: { 'BBBB-BBBB': creator() } });
    await assert.rejects(approve(s, 'creator=BBBB-BBBB'), why);
    assert.deepEqual(s.approved, []);
  }
  const s = site({ worlds: [{ ...STAGE, name: 'release-look' }], requests: { 'BBBB-BBBB': creator({ world: 'release-look' }) } });
  await assert.rejects(approvePairs(s.owner, { world: 'release-look', pairs: pairsOf('creator=BBBB-BBBB') }), /holds no world/);
});

test('a malformed list is refused without quoting it', () => {
  for (const bad of ['', 'creator', 'creator=ABCD-EFGH', 'Ada=BBBB-BBBB;Bo=CCCC-CCCC', 'Ada=BBBB-BBBB,ada=CCCC-CCCC', 'Ada=BBBB-BBBB,Bo=BBBBBBBB'])
    assert.throws(() => pairsOf(bad), (e) => !/BBBB|ABCD/.test(e.message.replace(/creator=ABCD-EFGH for the creator/, '')));
});

test('the end: this world\'s Souls retired, then the world archived; a film\'s world is never touched', async () => {
  const s = site({ worlds: [{ ...STAGE }] }), archived = [];
  s.souls = [{ soul: 'soul-a', name: 'Ada', world: 'rack-demo' }, { soul: 'soul-b', name: 'Wren', world: 'eden' }];
  const archive = async (_, w) => { archived.push(w); return 'archived'; };
  await endWorld(s.owner, { world: 'rack-demo', archive });
  assert.deepEqual(s.souls.map((x) => x.name), ['Wren']);
  assert.deepEqual(archived, ['rack-demo']);
  const film = site({ worlds: [{ ...STAGE, name: 'film', template: 'mars-camp' }] });
  await assert.rejects(endWorld(film.owner, { world: 'film', archive }), /not a world for a sitting/);
  await assert.rejects(endWorld(s.owner, { world: 'gone', pending: true, archive: async () => 'pending' }), /not archived yet \(pending\): run this again/);
  assert.deepEqual(archived, ['rack-demo']);
});

test('the archive is asked only for the test person\'s own world for a sitting, or one said to be pending', async () => {
  const s = site({ worlds: [{ ...STAGE }, { ...STAGE, name: 'listed', unlisted: false }, { ...STAGE, name: 'walk-12', template: 'eden-2026' }] }), asked = [];
  s.souls = [{ soul: 'soul-a', name: 'Ada', world: 'listed' }];
  const archive = async (_, w) => { asked.push(w); return 'archived'; };
  for (const [world, why] of [['eden', /another world's name/], ['release-look', /another world's name/], ['walk-12', /another world's name/], ['first-day-x', /another world's name/],
    ['someone-elses', /holds no world for a sitting at that address, so nothing was sent/], ['listed', /on the public list/]])
    await assert.rejects(endWorld(s.owner, { world, archive }), why, world);
  for (const world of ['eden', 'release-look', 'walk-12']) await assert.rejects(endWorld(s.owner, { world, pending: true, archive }), /another world's name/);
  assert.deepEqual([asked, s.souls.length], [[], 1], 'nothing was archived or retired');
  await endWorld(s.owner, { world: 'someone-elses', pending: true, archive });
  assert.deepEqual(asked, ['someone-elses'], 'said to be pending: asked again, and the directory answers for its owner');
  const lines = [];
  assert.equal(await main(['archive', '--world', 'someone-elses'], {}, { say: (l) => lines.push(l), signIn: async () => s.owner }), 1);
  assert.match(lines.at(-1), /^FAILED: .*args=--pending$/);
  assert.doesNotMatch(lines.join('\n'), /someone/);
});

/** The private value that the printed lines or the public file `text` hold, in any case; null when none. A half of a pairing
 *  code is four letters, which a sealed (random, base64) value holds by chance now and then, so a half is looked for in
 *  the lines and in the file without its sealed value. Every other value is looked for in all of it. */
function leaked(lines, text, pub) {
  const { sealed } = JSON.parse(text), holds = (t, words) => words.find((w) => t.toLowerCase().includes(w.toLowerCase())) ?? null;
  assert.ok(sealed.length > 100 && text.includes(sealed), 'the file holds one sealed value');
  const said = `${lines.join('\n')}\n`, halves = ['BBBB', 'CCCC', 'DDDD', 'GGGG'];
  return holds(said + text, ['rack-demo', 'rack demo', 'release look', GRANT, OTHERS, 'ab'.repeat(16), 'a-machine', pub, ...halves.map((h) => `${h}-${h}`)])
    ?? holds(said + text.replace(sealed, ''), halves);
}

test('a sealed value that holds four letters of a code by chance is no leak; a code in a line or in the open part of the file is, and a long secret anywhere', () => {
  const file = (sealed, more = {}) => JSON.stringify({ template: 'empty', made: true, ...more, sealed }, null, 1), random = 'Qx7+'.repeat(40), pub = 'MIIB'.repeat(30);
  assert.equal(leaked(['made'], file(`${random}gGgG${random}`), pub), null);
  assert.equal(leaked(['made', 'approve gggg'], file(random), pub), 'GGGG');
  assert.equal(leaked(['made'], file(random, { made: 'bbbb' }), pub), 'BBBB');
  for (const secret of [GRANT, 'ab'.repeat(16), pub]) assert.ok(leaked(['made'], file(`${random}${secret}${random}`), pub), secret);
});

test('no address, name, grant, code, key or device is public; the address and the grant open only with the operator\'s key', async () => {
  const lines = [], say = (l) => lines.push(String(l)), keys = join(dir, 'op');
  assert.equal(await main(['key', '--dir', keys], {}, { say }), 0);
  const pub = lines.pop();
  assert.equal(await main(['key', '--dir', keys], {}, { say: () => {} }), 1, 'a second key never replaces the first');
  const masked = [], s = site({ requests: { 'BBBB-BBBB': creator(), 'CCCC-CCCC': soul('Ada'), 'GGGG-GGGG': creator({ soul: OTHERS }) } }), io = { say, request: s.request, signIn: async () => s.owner, mask: (w) => masked.push(w) };
  assert.equal(await main(['make', '--world', 'Rack demo', '--key', pub, '--out', join(dir, 'out')], {}, io), 0);
  const file = join(dir, 'out/stage.json'), text = readFileSync(file, 'utf8');
  assert.deepEqual(masked, ['rack-demo'], 'the address is masked in the log as soon as it is known');
  assert.equal(await main(['approve', '--world', 'rack-demo'], { PAIRS: 'creator=GGGG-GGGG' }, io), 1);
  assert.equal(await main(['approve', '--world', 'rack-demo'], { PAIRS: 'creator=BBBB-BBBB,Ada=CCCC-CCCC' }, io), 0);
  assert.equal(lines.at(-1), 'approved 2 of 2 in the sitting\'s world: creator, Ada');
  // every way a command that names the world can fail, and its end
  for (const [argv, env] of [[['make', '--world', 'Rack demo', '--key', 'bad', '--out', dir], {}], [['make', '--world', 'Release look', '--key', pub, '--out', dir], {}],
    [['approve', '--world', 'rack-demo'], { PAIRS: 'Ada=DDDD-DDDD' }], [['approve', '--world', 'rack-demo-9'], { PAIRS: 'Ada=DDDD-DDDD' }]]) assert.equal(await main(argv, env, io), 1);
  const post = s.owner.post;
  for (const [path, argv] of [['/__sim/worlds', ['make', '--world', 'Rack demo two', '--key', pub, '--out', dir]], ['/__sim/worlds/rack-demo/unlisted', ['make', '--world', 'Rack demo', '--key', pub, '--out', dir]],
    ['/v1/worlds/mine', ['archive', '--world', 'rack-demo']], ['/v1/account/souls/retire', ['archive', '--world', 'rack-demo']], ['/v1/pair/show', ['approve', '--world', 'rack-demo']]]) {
    s.owner.post = async (p, body) => { if (p === path) throw new Error(`${SITE}/w/rack-demo/ (Rack demo) refused 400 ${p}`); return post(p, body); };
    assert.equal(await main(argv, { PAIRS: 'Bo=DDDD-DDDD' }, { ...io, request: async () => { throw new Error('rack-demo'); } }), 1, path);
    assert.match(lines.at(-1), /^FAILED: /);
  }
  s.owner.post = async (p, body) => (p === '/__sim/worlds' ? { status: 409, body: { code: 'world-limit', message: 'no room for rack-demo-two, "Rack demo two"' } } : post(p, body));
  assert.equal(await main(['make', '--world', 'Rack demo two', '--key', pub, '--out', dir], {}, io), 1);
  assert.equal(lines.at(-1), 'FAILED: the sitting\'s world was not made (409 world-limit): run this again with the same name');
  assert.deepEqual(Object.keys(JSON.parse(text)), ['template', 'unlisted', 'made', 'sealed']);
  assert.equal(leaked(lines, text, pub), null, 'a public line or file holds a private value');
  assert.equal(await main(['open', '--dir', keys, '--file', file], {}, { say }), 0);
  assert.equal(lines.at(-1), `https://soul.game/w/rack-demo/ rack-demo ${GRANT}`);
  // the line goes into a shell: what anyone else sealed to the public key is not printed
  writeFileSync(join(dir, 'forged.json'), JSON.stringify({ sealed: seal(JSON.stringify({ url: 'https://soul.game/w/$(id)/', grant: GRANT }), publicKeyOf(pub)) }));
  assert.equal(await main(['open', '--dir', keys, '--file', join(dir, 'forged.json')], {}, { say }), 1);
  assert.doesNotMatch(lines.at(-1), /id\)/);
  assert.throws(() => publicKeyOf('bm90IGEga2V5'), /not a public key/);
  assert.notEqual(seal(GRANT, publicKeyOf(pub)), seal(GRANT, publicKeyOf(pub)));
});

test('a line that names the world anyway is said without it, in any case and spacing', () => {
  const out = [], names = new Set([' Rack  demo ']), tell = quiet((l) => out.push(l), names);
  tell('new world rack-demo: RACK DEMO'); names.add('rd-7'); tell('at /w/rd-7/ and word-7');
  assert.deepEqual(out, ['new world the sitting\'s world: the sitting\'s world', 'at /w/the sitting\'s world/ and word-7']);
});

test('a wrong input stops before anyone signs in', async () => {
  const io = { say: () => {}, signIn: () => assert.fail('signed in') };
  for (const [argv, env] of [[['make', '--world', 'eden', '--key', 'x', '--out', dir], {}], [['make', '--world', 'Rack demo'], {}], [['approve', '--world', 'rack-demo'], {}], [['approve', '--world', 'rack-demo'], { PAIRS: 'creator' }], [['archive'], {}], [['other'], {}]])
    assert.equal(await main(argv, env, io), 1);
});

// ---- the workflow
const yml = readFileSync(new URL('../../.github/workflows/first-day.yml', import.meta.url), 'utf8');
const step = (name) => { const t = yml.slice(yml.indexOf(`- name: ${name}\n`)); return t.slice(0, t.slice(1).search(/\n {6}(?:- |# )/) + 1); };

test('the workflow masks every pairing code and the sitting\'s world, read from the event\'s file, before any step prints one', () => {
  const mask = step('Mask the pairing codes and the sitting\'s world'), script = mask.split('run: |\n')[1].replace(/^ {10}/gm, '');
  assert.ok(!mask.includes('${{'), 'no expression: a step prints its environment before it runs');
  assert.ok(yml.indexOf('- name: Mask the pairing codes') < Math.min(yml.indexOf('${{ inputs.pairs }}'), yml.indexOf('${{ inputs.world }}')), 'it runs first');
  const run = (pairs, indent, what = 'approve', world = 'rack-demo') => {
    const event = join(dir, 'event.json');
    writeFileSync(event, JSON.stringify({ inputs: { names: '', pairs, what, world }, ref: 'refs/heads/main' }, null, indent));
    return spawnSync('bash', ['-eo', 'pipefail', '-c', script], { env: { PATH: process.env.PATH, GITHUB_EVENT_PATH: event, WHAT: what }, encoding: 'utf8' });
  };
  for (const indent of [0, 2]) {
    const r = run('creator=BBBB-BBBB,Foreman=ccccdddd', indent);
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(r.stdout.trim().split('\n'), ['::add-mask::rack-demo', '::add-mask::creator=BBBB-BBBB,Foreman=ccccdddd', '::add-mask::BBBB-BBBB', '::add-mask::ccccdddd']);
  }
  assert.ok(!/^ +if:.*pairs/m.test(mask), 'its condition names none: a debug log prints conditions');
  assert.deepEqual([run('', 2).status, run('', 2).stdout, run(undefined, 2).status], [0, '', 0], 'a run with no pairs goes on');
  for (const bad of ['creator=BBBB BBBB,Ada=CCCC-CCCC', 'BBBB-BBBB', 'Ada=BBBB-BBBB;Bo=CCCC-CCCC']) {
    const r = run(bad, 2);
    assert.equal(r.status, 1);
    assert.ok(!/BBBB|CCCC/.test(r.stdout + r.stderr), 'a list that cannot be masked stops the job, unprinted');
  }
  for (const what of ['stage-world', 'stage-archive']) assert.equal(run('', 2, what, 'Rack demo 7c').stdout, '::add-mask::Rack demo 7c\n');
  for (const what of ['walk', 'retire-leftovers', 'approve']) assert.equal(run('', 2, what, 'eden').stdout, '', 'the other modes say their world as before');
  for (const world of ['', 'Räck', 'a"b', 'a\nb']) { const r = run('', 2, 'stage-world', world); assert.equal(r.status, 1); assert.doesNotMatch(r.stdout, /add-mask|ck|a.*b"/); }
});

test('the workflow runs it by hand only, its inputs as words; approve by names is as it was', () => {
  const s = step('A world for a live sitting');
  assert.match(s, /if: github\.event_name == 'workflow_dispatch' && \(/);
  assert.ok(!s.split('run: |\n')[1].includes('${{'), 'no input is written into the script');
  assert.match(s, /make --key "\$KEY" --out "\$PER_RUN\/out\/keep"/);
  assert.match(step('Approve the named Soul cards'), /if: env\.WHAT == 'approve' && inputs\.pairs == ''\n/);
  assert.match(yml, /node tools\/release\/approve-pairs\.mjs --site "\$SIM_ORIGIN" --world "\$\{WORLD:-eden\}" --names "\$NAMES"/);
  execFileSync('bash', ['-n', '-c', s.split('run: |\n')[1]]);
  assert.match(s, /stage-archive\) args=\(archive\); if \[ "\$ARGS" = --pending \]; then args\+=\(--pending\)/);
});
