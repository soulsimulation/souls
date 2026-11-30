// The smoke run's own checks (#5442) on a made-up run and on deliberate mistakes, and the smoke job's guards. No world
// runs here, and the job is only given to bash with no farm folder, where it must stop before anything.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { smoke } from './smoke-check.mjs';
import { outcome } from './strangers-outcome.mjs';
import { SMOKE } from './strangers.mjs';

const L = ['ada', 'bo', 'cy', 'di', 'ed', 'fy', 'gi', 'hu'], each = (f) => Object.fromEntries(L.map((l, k) => [l, f(l, k)]));
/** A smoke run in which everything is as it should be. */
function run() {
  const row = (label, k) => ({ label, body: `b.${k}`, clientEnded: true, takenOutByTheWorld: false, at: [k * 1e6, 0, 0], inCrews: [], holds: [], way: 'way out not tested' });
  const end = () => ({ souls: L.map(row), held: [], worldMoves: { read: true, parts: [0, 9], moves: [], memberGone: [] }, under300mm: { pairs: [] }, cannotTell: ['a quiet stream from a still world'] });
  const fy = (s, more = {}) => ({ s, ...row('fy', 5), clientEnded: false, way: 'in no crew or other activity and holding nothing here; no way out was tested', ...more });
  return { mark: SMOKE, case: 'SMOKE-two-bays', seats: 8, minutes: 6, late_s: 60, seed: 1, message: 'm', pass_s: null, ended: 'the time was up',
    seatEnds: each(() => ({ ran_s: 360, why: 'its time ended' })), starts: each(() => 1), messages: each((l) => (l === 'ed' ? 2 : 1)), soulIds: each((_, k) => `s${k}:0`),
    clients: { beforeCut: each((_, k) => ({ pid: 100 + k, started: 'x' })), afterReturn: each((_, k) => ({ pid: 100 + k, started: 'x' })) },
    events: { whose: 'this harness\'s own design, not T7\'s', interruption: { seat: 'ed', sent_s: 174, taken: true }, disconnect: { seat: 'fy', planned_s: 195, planned_for_s: 71, cut_s: 196.1, connectionsClosed: 1, opened_s: 267.1, shut_for_s: 71, refusedWhileShut: 20, back_s: 269, gap_s: 72.9 } },
    eventsMissing: [], disconnectedSoul: [fy(176), fy(230, { at: [5e6, 0, 2e6] })], timeline: [{}], holderFarthest: {}, carriedFarthest: {},
    verdict: { pass: false, passed_s: null, met: false, notCounted: [SMOKE], filled: 0, souls: { seen: 8, of: 8 } }, end: end(), endBeforeSeats: end(), perSeat: 'not read: seat logs stay unread',
    gaps: [{ soul: 's5:0', away_s: 210, here_s: 283, gap_s: 73 }], worldLog: { read: true, leftBytes: 0, refusals: [{ soul: 's1:0' }], presence: L.map((_, k) => ({ soul: `s${k}:0`, here: true })) },
    logSizes: [...Array.from({ length: 8 }, (_, k) => ({ s: k * 30, bytes: 1e6 + k * 3e5, onDisk: 1, cut: false })), { s: 'after the world stopped', bytes: 4e6, onDisk: 1, cut: false }] };
}
const changed = (f) => { const r = run(); f(r); return smoke(r); }, wrong = (f) => changed(f).checks.filter((c) => !c.ok).map((c) => c.name);

test('a run in which everything is as it should be, with the log\'s growth worked out', () => {
  const got = smoke(run());
  assert.deepEqual([got.exit, got.checks.filter((c) => !c.ok)], [0, []]);
  const log = got.checks.at(-1).saw;
  assert.deepEqual([log.bytesASecond, log.fastest30s, log.cutAfterBytes, log.bytesAfter3750s], [10_000, 10_000, 67_108_864, 38_500_000]);
  assert.ok(got.first.every((l) => !/DIFFERENT/.test(l)) && got.first.some((l) => l.includes('farthest place from there in the 1 later readings that differ: 2000 mm')));
});

test('each deliberate mistake is caught by its own check', () => {
  const cases = [
    [/can't pass/, (r) => { r.verdict.pass = true; }], [/can't pass/, (r) => { r.verdict.notCounted = []; }], [/can't pass/, (r) => { r.pass_s = 3700; }],
    [/time was up/, (r) => { r.ended = 'harness fault: x'; }], [/time was up/, (r) => { r.failed = 'x'; }],
    [/relay cut one seat/, (r) => { r.events.disconnect.connectionsClosed = 0; }], [/relay cut one seat/, (r) => { r.events.disconnect.shut_for_s = 90; }], [/relay cut one seat/, (r) => { r.events.disconnect.planned_for_s = r.events.disconnect.shut_for_s = 81; }],
    [/by the relay/, (r) => { r.events.disconnect.gap_s = 120; }], [/by the relay/, (r) => { r.events.disconnect.gap_s = null; }],
    [/exactly that one client/, (r) => { r.gaps[0].gap_s = 120; }], [/exactly that one client/, (r) => { r.gaps[0].soul = 's1:0'; }], [/exactly that one client/, (r) => { r.gaps.push(r.gaps[0]); }], [/exactly that one client/, (r) => { r.gaps = []; }],
    [/same process/, (r) => { r.clients.afterReturn.fy.pid = 999; }], [/same process/, (r) => { r.clients.afterReturn.bo.started = 'later'; }], [/same process/, (r) => { r.clients.beforeCut.hu = { why: 'not read: 0 clients found' }; }], [/same process/, (r) => { delete r.clients.afterReturn; }],
    [/started once/, (r) => { r.starts.cy = 2; }], [/started once/, (r) => { r.seatEnds.cy.why = 'stopped early: exit code 0'; }],
    [/late seat/, (r) => { r.seatEnds.hu.ran_s = 359; }], [/sent once/, (r) => { r.messages.ed = 1; }], [/sent once/, (r) => { r.messages.ada = 2; }], [/sent once/, (r) => { r.events.interruption.taken = false; }],
    [/both events happened/, (r) => { r.eventsMissing = ['x']; }], [/both events happened/, (r) => { r.events.whose = 'as in T7'; }],
    [/kept that Soul/, (r) => { r.disconnectedSoul[1].body = 'b.9'; }], [/kept that Soul/, (r) => { r.disconnectedSoul[1].takenOutByTheWorld = true; }], [/kept that Soul/, (r) => { r.disconnectedSoul[1] = { s: 230, label: 'fy', way: 'not read: 0 bodies in the stream' }; }], [/kept that Soul/, (r) => { r.disconnectedSoul.shift(); }],
    [/the judge, the end report/, (r) => { r.verdict.souls.seen = 7; }], [/the judge, the end report/, (r) => { r.end.worldMoves.read = false; }], [/the judge, the end report/, (r) => { delete r.endBeforeSeats; }], [/the judge, the end report/, (r) => { r.end.souls[2].at = 'not read'; }],
    [/stuck or free/, (r) => { r.end.souls[0].way = 'stuck'; }], [/stuck or free/, (r) => { Object.assign(r.endBeforeSeats.souls[0], { inCrews: ['c'], way: 'in no crew; no way out was tested' }); }],
    [/log was read whole/, (r) => { r.worldLog.leftBytes = 1; }], [/log was read whole/, (r) => { r.worldLog = { read: false, why: 'not read: x' }; }], [/log was read whole/, (r) => { r.worldLog.refusals[0].soul = 'zz:0'; }], [/log was read whole/, (r) => { r.soulIds.bo = r.soulIds.ada; }],
    [/never cut/, (r) => { r.logSizes[3].cut = true; }], [/never cut/, (r) => { r.logSizes[3].bytes = 5; }], [/never cut/, (r) => { r.logSizes = []; }],
  ];
  for (const [name, f] of cases) { const got = wrong(f); assert.ok(got.some((n) => name.test(n)), `${f} gave ${got}`); assert.equal(changed(f).exit, 1); }
});

test('a Soul that was removed, or whose crews or held parts were different, is reported first', () => {
  const says = (f) => changed(f).first.filter((l) => /DIFFERENT/.test(l));
  for (const f of [(r) => { r.disconnectedSoul[1].holds = [{ crew: 'c', part: 'p', how: 'standing', mm: 350 }]; }, (r) => { r.disconnectedSoul[1].inCrews = ['c']; }, (r) => { r.disconnectedSoul[1].takenOutByTheWorld = true; },
    (r) => { r.disconnectedSoul[1] = { s: 230, label: 'fy', way: 'not read: 0 bodies in the stream' }; }]) assert.equal(says(f).length, 1, String(f));
  assert.match(says((r) => { r.disconnectedSoul[1].inCrews = ['c']; })[0], /at 230 s/);
  assert.match(changed((r) => { r.end.worldMoves.memberGone = [{ body: 'b.5' }]; }).first.join(), /took out of a crew in the whole run: \[\{"body":"b.5"\}\]/);
});

test('a real case, no mark or an unknown field is refused, and anything outside the list is never printed', () => {
  for (const bad of [null, {}, { ...run(), mark: undefined }, { ...run(), case: 'rack-building-two-bays' }]) assert.equal(smoke(bad).exit, 2);
  for (const f of [(r) => { r.extra = 1; }, (r) => { r.verdict.url = 'http://127.0.0.1:1/'; }, (r) => { r.timeline = [{ x: '/home/someone/' }]; }, (r) => { r.failed = 'token_f0f0'; }, (r) => { r.events.x = 'Bearer zzz'; }]) assert.deepEqual(changed(f), { exit: 3, first: [], checks: [] });
  assert.equal(outcome(run()).exit, 20, 'the real job\'s own check never takes it for a result');
});

const JOB = readFileSync(new URL('./two-bays-smoke-job.sh', import.meta.url), 'utf8');
const REAL = readFileSync(new URL('./two-bays-job.sh', import.meta.url), 'utf8');
const bare = (t) => t.split('\n').filter((l) => !/^\s*#/.test(l)).map((l) => l.replace(/ # .*$/, '')).join('\n');
const lines = bare(JOB), HEX = 'a'.repeat(40), BASE = 'ebd03bbec9388e14db229d2194ab376c0d5691f9';
const bash = (text, ...args) => { const r = spawnSync('bash', ['-c', text, 'smoke-job', ...args], { env: { PATH: process.env.PATH, HOME: '/nowhere' }, encoding: 'utf8' }); return [r.status, r.stdout + r.stderr]; };

test('the smoke job can only do the smoke run, once, and stops before anything when a setting or its argument is wrong', () => {
  assert.equal(JOB.match(new RegExp(`_COMMIT="${BASE}"`, 'g')).length, 2);
  assert.deepEqual([lines.match(/strangers\.mjs"/g).length, lines.includes('strangers.mjs" --case SMOKE-two-bays --seed 1 --dir "$OUT/1"'), /rack-building-two-bays/.test(lines), /for SEED/.test(lines)], [1, true, false, false]);
  for (const no of ['sleep', '/dev/null', 'grep -v', 'locks/', 'kill', 'rustup ', 'corepack enable', 'engine-build', 'npm ci', 'playwright', '5418', 'commands.jsonl', 'policy.jsonl', '.souls']) assert.ok(!lines.includes(no), no);
  assert.ok(!/\brm\b/.test(lines));
  for (const [text, args, words] of [[JOB, [], 'the commit to run at'], [JOB, ['HEAD'], 'the commit to run at'], [JOB.replace(`ENGINE_COMMIT="${BASE}"`, 'ENGINE_COMMIT=""'), [HEX], 'ENGINE_COMMIT'], [JOB.replace(`CLIENT_COMMIT="${BASE}"`, 'CLIENT_COMMIT="x"'), [HEX], 'CLIENT_COMMIT'], [JOB, [HEX], 'this isn\'t a farm job']]) {
    const [status, said] = bash(text, ...args);
    assert.equal(status, 2, 'the exit is the job\'s own, through the mark');
    assert.ok(said.startsWith(`${SMOKE} | stop rule 2: ${words}`) && said.trim().split('\n').length === 1, said);
  }
});

test('every line the smoke job prints is marked, errors too, and the job\'s own exit is kept', () => {
  const body = (text) => bash(`set -euo pipefail\nMARK="${SMOKE}"\nsmoke() { ${text}; }\n${JOB.trim().split('\n').at(-1)}`);
  assert.deepEqual(body('echo one; echo two >&2; exit 9'), [9, `${SMOKE} | one\n${SMOKE} | two\n`]);
  assert.deepEqual(body('echo one'), [0, `${SMOKE} | one\n`]);
});

test('the smoke job keeps the real job\'s own checks and build steps', () => {
  const real = bare(REAL);
  for (const step of ['ps -eo args | grep "^bash bin/farm-exec " | cut -d\' \' -f3 | sort | uniq -c', 'FOLDER="$OUT" awk', 'same "$ENGINE_COMMIT" "$', 'for P', 'same "$CLIENT_COMMIT" v2/client', 'git status --porcelain --untracked-files=no',
    'corepack pnpm install --frozen-lockfile --ignore-scripts', 'cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld', 'cargo build --release --locked -p assets --bin assets-check',
    'cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$CARGO_TARGET_DIR/tools"', 'cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors', 'cmp "$OUT/hashes.before"', '-le 48 ]', '[ ! -e "$OUT" ]'].filter((s) => s !== 'for P')) {
    assert.ok(real.includes(step) && lines.includes(step), step);
  }
  const paths = (t) => /for (?:PART|part) in ([^;]+);/.exec(t)[1];
  assert.equal(paths(lines), paths(real));
  assert.ok(lines.includes('env -u FARM_DATA bash "$HERE/two-bays-job.sh" "$1" || blank=$?'), 'the real job with blank settings is checked to stop');
});
