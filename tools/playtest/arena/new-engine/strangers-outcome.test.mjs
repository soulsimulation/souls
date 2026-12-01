// What a two-bay run came to, each stop rule on a deliberately changed result, and the two-seed job's own guards (#5442).
// The job is never run here: bash is given only its text with no farm folder, where it must stop before anything else.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { STOPS, outcome } from './strangers-outcome.mjs';

const SEATS = ['ada', 'bo', 'cy', 'di', 'ed', 'fy', 'gi', 'hu'];
const read = () => ({ read: true, parts: [0, 9], moves: [], memberGone: [] });
/** A run whose time was up, with everything read. */
const run = () => ({ case: 'rack-building-two-bays', seats: 8, ended: 'the time was up', verdict: { pass: false, filled: 9 }, eventsMissing: [],
  seatEnds: Object.fromEntries(SEATS.map((s) => [s, { ran_s: 3600, why: 'its time ended' }])), holderFarthest: { 'c.1 b.1': { part: 'f.1', mm: 350, s: 3, notRead: 1 } },
  endBeforeSeats: { worldMoves: read() }, end: { souls: SEATS.map((label) => ({ label, way: 'way out not tested' })), held: [{}], under300mm: { pairs: [] }, worldMoves: read() },
  gaps: [], worldLog: { read: true, leftBytes: 0, refusals: [{}, {}] } });
const passed = () => ({ ...run(), ended: 'a pass', verdict: { pass: true, filled: 26 }, endBeforeSeats: undefined, seatEnds: { ada: { why: 'ended by the harness' } } });
const changed = (f, base = run) => { const r = base(); f(r); return outcome(r); };

test('a run whose time was up, and a pass, let the next seed start; a pass without the events says so', () => {
  assert.deepEqual([outcome(run()).exit, outcome(run()).say[0]], [0, 'no pass: the time was up']);
  assert.equal(outcome(run()).say[1], '9 of 26 places filled; 8 of 8 Souls "way out not tested"; 1 holds; 0 named moves; 0 pairs under 300 mm; 2 refusals');
  assert.deepEqual([outcome(passed()).exit, outcome(passed()).say[0]], [0, 'a pass of E401.2']);
  const without = changed((r) => { r.eventsMissing = ['x']; }, passed);
  assert.deepEqual([without.exit, /not of E401\.3/.test(without.say[0])], [0, true]);
  assert.equal(changed((r) => { r.end.worldMoves.memberGone = [{}]; }).exit, 0, 'taken out after the seats\' time is the test ending');
  assert.equal(changed((r) => { r.end.worldMoves.moves = [{ holdingAPart: false }]; }).exit, 0, 'a move of a Soul that held nothing is reported');
});

test('#5658: the try case is read as the two-bay case is, by every rule; any other case is still rule 20', () => {
  const tried = (f = () => {}) => changed((r) => { r.case = 'TRY-two-bays'; f(r); });
  assert.deepEqual([tried().exit, tried().say[0]], [0, 'no pass: the time was up']);
  assert.equal(tried((r) => { r.holderFarthest = { 'c.1 b.1': { mm: 701 } }; }).exit, 18, 'a holder past 700 mm stops it too');
  assert.equal(tried((r) => { r.end.worldMoves.moves = [{ holdingAPart: true }]; }).exit, 15);
  assert.equal(changed((r) => { r.case = 'TRY-two-bay'; }).exit, 20);
  assert.equal(changed((r) => { r.case = 'CHECK-two-beams'; }).exit, 20);
});

test('each deliberate mistake is its own stop rule', () => {
  const cases = [
    [20, (r) => { r.case = 'rack-building'; }], [20, (r) => { r.ended = null; }], [20, (r) => { r.ended = 'something else'; }], [20, (r) => { delete r.verdict; }],
    [20, (r) => { r.verdict.pass = true; }], [20, (r) => { r.verdict.filled = 'all'; }],
    [12, (r) => { r.ended = 'a signal: SIGTERM'; }], [10, (r) => { r.ended = 'a fault'; }], [10, (r) => { r.failed = 'x'; }], [11, (r) => { r.ended = 'the world stopped'; }],
    [19, (r) => { r.ended = 'harness fault: anything'; }], [14, (r) => { delete r.gaps; }], [20, (r) => { r.case = 'SMOKE-two-bays'; }],
    [13, (r) => { r.seatEnds.bo.why = 'stopped early: exit code 0'; }], [13, (r) => { r.seatEnds.bo.why = 'did not start'; }], [13, (r) => { r.seatEnds.hu.why = 'ended by the harness'; }], [13, (r) => { delete r.seatEnds.hu; }],
    [14, (r) => { delete r.end; }], [14, (r) => { r.end = { read: false }; }], [14, (r) => { r.end.worldMoves.read = false; }], [14, (r) => { r.end.souls.pop(); }], [14, (r) => { delete r.end.under300mm; }],
    [14, (r) => { delete r.endBeforeSeats; }], [14, (r) => { r.endBeforeSeats.worldMoves.read = false; }], [14, (r) => { r.worldLog = { read: false }; }], [14, (r) => { r.worldLog.leftBytes = 3; }], [14, (r) => { delete r.eventsMissing; }],
    [15, (r) => { r.end.worldMoves.moves = [{ holdingAPart: true }]; }], [15, (r) => { r.end.worldMoves.moves = [{}]; }],
    [16, (r) => { r.endBeforeSeats.worldMoves.memberGone = [{}]; }],
    [18, (r) => { r.holderFarthest['c.1 b.1'].mm = 700.1; }], [18, (r) => { r.holderFarthest['c.1 b.1'].mm = null; }],
    [17, (r) => { r.eventsMissing = ['the disconnect wasn\'t reached']; }],
  ];
  for (const [exit, f] of cases) assert.equal(changed(f).exit, exit, `${exit}: ${f}`);
  assert.equal(changed((r) => { r.end.worldMoves.memberGone = [{}]; }, passed).exit, 16);
  assert.equal(changed((r) => { r.seatEnds.ada.why = 'stopped early: exit code 1'; }, passed).exit, 13);
  for (const bad of [null, undefined, 'text', [], {}]) assert.equal(outcome(bad).exit, 20);
  assert.deepEqual([...new Set(cases.map((c) => c[0]))].sort(), Object.keys(STOPS).map(Number).sort(), 'every rule is tested');
});

test('it prints fixed words and counts only, whatever a result says', () => {
  const FAKE = 'QK7-29PX https://example.invalid/pair token_f0f0';
  for (const f of [(r) => { r.ended = `a signal: ${FAKE}`; }, (r) => { r.failed = FAKE; }, (r) => { r.eventsMissing = [FAKE]; }, (r) => { r.end.souls[0].way = FAKE; r.perSeat = FAKE; r.verdict.places = [FAKE]; r.worldLog.refusals = [{ code: FAKE }]; }, (r) => { r.seatEnds.bo.why = FAKE; }, (r) => { r.verdict.filled = FAKE; }]) {
    for (const base of [run, passed]) { if (base === passed && f.toString().includes('seatEnds.bo')) continue; assert.ok(!changed(f, base).say.join().includes('29PX')); }
  }
});

const JOB = readFileSync(new URL('./two-bays-job.sh', import.meta.url), 'utf8');
const lines = JOB.split('\n').filter((l) => !/^\s*#/.test(l)).map((l) => l.replace(/ # .*$/, '')).join('\n');
const HEX = 'a'.repeat(40);
const filled = (engine, client) => JOB.replace('ENGINE_COMMIT=""', `ENGINE_COMMIT="${engine}"`).replace('CLIENT_COMMIT=""', `CLIENT_COMMIT="${client}"`);
/** The job's text in bash, with no farm folder in its environment. */
const guard = (text, ...args) => { const r = spawnSync('bash', ['-c', text, 'two-bays-job', ...args], { env: { PATH: process.env.PATH, HOME: '/nowhere' }, encoding: 'utf8' }); return [r.status, r.stdout.trim()]; };

test('the job stops before anything when a setting or its argument is missing or isn\'t a whole commit id', () => {
  assert.match(JOB, /^ENGINE_COMMIT=""$/m);
  assert.match(JOB, /^CLIENT_COMMIT=""$/m);
  assert.deepEqual(guard(JOB, HEX), [2, 'stop rule 2: ENGINE_COMMIT isn\'t filled in with a whole commit id: nothing has started']);
  assert.deepEqual(guard(filled(HEX, ''), HEX), [2, 'stop rule 2: CLIENT_COMMIT isn\'t filled in with a whole commit id: nothing has started']);
  for (const bad of ['main', HEX.slice(1), `${HEX}a`, 'TODO', HEX.toUpperCase()]) assert.match(guard(filled(bad, HEX), HEX)[1], /^stop rule 2: ENGINE_COMMIT/, bad);
  for (const args of [[], ['HEAD'], [HEX.slice(1)]]) assert.match(guard(filled(HEX, HEX), ...args)[1], /^stop rule 2: the commit to run at/);
  // filled in and given its commit, it still starts nothing off the farm: the last check before any work
  assert.deepEqual(guard(filled(HEX, HEX), HEX), [2, 'stop rule 2: this isn\'t a farm job: nothing has started']);
});

test('the job runs two seeds once each, after its checks, and nothing it must not', () => {
  assert.deepEqual([lines.match(/strangers\.mjs"/g).length, lines.match(/^for SEED in 1 2; do$/m)?.length], [1, 1]);
  assert.ok(!/while |until /.test(lines), 'no loop could run a seed again');
  assert.ok(!/\brm\b/.test(lines), 'the job deletes something');
  for (const no of ['sleep', '/dev/null', 'grep -v', 'locks/', 'kill', 'rustup ', 'corepack enable', 'engine-build', 'npm ci', 'playwright', '5418', 'commands.jsonl', 'policy.jsonl', '.souls', '--record']) assert.ok(!lines.includes(no), `the job says ${no}`);
  const order = ['for NAME in', '"${1:-}"', 'FARM_DATA:-', '\njobs_now\n', 'rev-parse HEAD', 'same "$CLIENT_COMMIT"', 'lib/rustlib/components"', '-le 48', '! -e "$OUT"', 'mkdir "$OUT"', 'pnpm install', 'node --test', 'cargo build', 'hashes "$OUT/hashes.before"', 'for SEED', '  jobs_now', 'strangers.mjs"', 'strangers-outcome.mjs"', '  leftovers\n', '  unchanged'].map((t) => [t, lines.indexOf(t)]);
  order.forEach(([t, at], k) => assert.ok(at >= 0 && (k === 0 || at > order[k - 1][1]), `${t} is missing or out of order`));
  assert.ok(lines.includes('ps -eo args | grep "^bash bin/farm-exec " | cut -d\' \' -f3 | sort | uniq -c'), 'the names-only listing');
  assert.equal(lines.match(/ps -eo args/g).length, 2, 'the other one only counts');
  for (const rule of Object.keys(STOPS)) assert.ok(new RegExp(`\\b${rule}\\b`).test(JOB) || /10 to 20/.test(JOB), rule);
  for (const said of ['THE COMMAND\'S DESCRIPTION MUST SAY', 'sleep 14400', 'relay on loopback', 'same message again', 'rm -f w.sock', 'KEPT:', 'MAY BE READ:', 'MAY NOT BE READ', 'SIGKILL', 'NO reruns']) assert.ok(JOB.includes(said), said);
});

/** One of the job's own functions, run on its own with made-up commands in place of the real ones. */
const part = (name) => new RegExp(`^${name}\\(\\) \\{[\\s\\S]*?^\\}`, 'm').exec(JOB)[0];
const stopFn = /^stop\(\) .*$/m.exec(JOB)[0];
const alone = (fake, name, vars = '') => { const r = spawnSync('bash', ['-c', `set -euo pipefail\n${stopFn}\n${fake}\n${vars}\n${part(name)}\n${name}\necho went on`], { env: { PATH: process.env.PATH }, encoding: 'utf8' }); return [r.status, r.stdout]; };

test('the farm check prints names only, and stops for a release job or a fifth job', () => {
  const ps = (...names) => `ps() { printf '%s\\n' ${names.map((n) => `'bash bin/farm-exec ${n} abc 4 12 SECRETSCRIPT grep x'`).join(' ')} 'grep something else'; }`;
  const four = alone(ps('a', 'a', 'b', 'c', '5442-raise'), 'jobs_now');
  assert.deepEqual([four[0], /went on/.test(four[1]), /SECRETSCRIPT|abc/.test(four[1])], [0, true, false]);
  assert.match(four[1], /2 a\n/);
  for (const rel of ['rel0153', 'rel0153-old']) assert.deepEqual(alone(ps('a', rel), 'jobs_now')[0], 7);
  assert.equal(alone(ps('a', 'b', 'c', 'd', 'e'), 'jobs_now')[0], 8);
});

test('the leftover check counts lines that name the folder and prints no line', () => {
  const ps = (text) => `ps() { printf '%s\\n' ${text}; }`;
  const none = alone(ps('"node /else/where SECRET" "awk FOLDER"'), 'leftovers', 'OUT=/d/tb1');
  assert.deepEqual([none[0], none[1]], [0, 'processes that name the job\'s folder: 0\nwent on\n']);
  const two = alone(ps('"worldd serve --dir /d/tb1/1/world SECRET" "grep /d/tb1" "node x"'), 'leftovers', 'OUT=/d/tb1');
  assert.deepEqual([two[0], /: 2\n/.test(two[1]), two[1].includes('SECRET')], [6, true, false], 'one whose own line says grep is still counted');
});
