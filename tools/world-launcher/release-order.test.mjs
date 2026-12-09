// #5829: release.yml's order. The page is activated, probed and walked only after Engine v2's move (the origin, the
// gateway, the directory and the worlds), so a page that needs a route only the new origin serves (0.153's joined-object
// read, #5722) walks clean, and nothing moves while the eyes watch. It reads the workflow's jobs, their `needs` and
// their `if:` conditions, and plays a release through them in the worst order their needs allow: v2-move is the last
// of the ready jobs to start. RELEASE_ORDER_YML points it at another copy, such as the order before #5829, which fails.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const FILE = process.env.RELEASE_ORDER_YML || new URL('../../.github/workflows/release.yml', import.meta.url);
const yml = readFileSync(FILE, 'utf8');

/** The jobs: name -> { needs, if }. Two-space job keys under `jobs:`, as release.yml writes them. */
function jobs(src) {
  const out = new Map();
  const body = src.split(/^jobs:\n/m)[1];
  for (const chunk of body.split(/^(?= {2}[a-z][a-z0-9-]*:\n)/m)) {
    const name = chunk.match(/^ {2}([a-z][a-z0-9-]*):\n/)?.[1];
    if (!name) continue;
    const n = chunk.match(/^ {4}needs: *(.+)$/m)?.[1].trim() ?? '';
    const needs = n.startsWith('[') ? n.slice(1, -1).split(',').map((s) => s.trim()).filter(Boolean) : n ? [n] : [];
    out.set(name, { needs, if: condOf(name, chunk) });
  }
  return out;
}

/** A job's `if:` expression: one line, or a block scalar (`>-`, `|`, ...) over the lines indented under it; with or
 *  without `${{ }}`. '' when the job has none. Throws on an `if:` it cannot read, so a condition is never skipped. */
function condOf(name, chunk) {
  const lines = chunk.split('\n');
  const at = lines.findIndex((l) => /^ {4}if:/.test(l));
  if (at < 0) return '';
  let text = lines[at].replace(/^ {4}if:/, '').trim();
  if (/^[>|][-+0-9]*$/.test(text)) {
    const block = [];
    for (const l of lines.slice(at + 1)) { if (l.trim() && !/^ {5,}/.test(l)) break; block.push(l.trim()); }
    text = block.join(' ').trim();
  }
  const wrapped = text.match(/^\$\{\{([\s\S]*)\}\}$/);
  const cond = (wrapped ? wrapped[1] : text).trim();
  if (!cond || /\$\{\{|\}\}/.test(cond)) throw new Error(`release-order: job ${name}'s if: could not be read (${lines[at].trim()})`);
  return cond;
}

/** GitHub's job `if:` for what release.yml uses: ! && || == != ( ), 'strings', inputs.*, needs.*.result, cancelled(). */
function evaluate(expr, ctx) {
  const toks = expr.match(/'[^']*'|&&|\|\||==|!=|!|\(|\)|[a-zA-Z_][\w.-]*\(\)|[a-zA-Z_][\w.-]*/g) ?? [];
  let i = 0;
  const peek = () => toks[i], next = () => toks[i++];
  const value = () => {
    const t = next();
    if (t === '(') { const v = or(); assert.equal(next(), ')'); return v; }
    if (t.startsWith("'")) return t.slice(1, -1);
    if (t === 'true' || t === 'false') return t === 'true';
    if (t === 'cancelled()') return false;
    if (t === 'always()') return true;
    const [root, a, b] = t.split('.');
    if (root === 'inputs') return ctx.inputs[a];
    if (root === 'needs' && b === 'result') return ctx.results.get(a) ?? 'skipped';
    throw new Error(`release-order: no value for ${t}`);
  };
  const unary = () => (peek() === '!' ? (next(), !unary()) : cmp());
  const cmp = () => {
    const l = value();
    if (peek() === '==' || peek() === '!=') { const op = next(), r = value(); return op === '==' ? l === r : l !== r; }
    return l;
  };
  const and = () => { let v = unary(); while (peek() === '&&') { next(); const r = unary(); v = v && r; } return v; };
  const or = () => { let v = and(); while (peek() === '||') { next(); const r = and(); v = v || r; } return v; };
  const v = or();
  assert.equal(i, toks.length, `release-order: unparsed ${toks.slice(i).join(' ')}`);
  return Boolean(v);
}

const INPUTS = { dry_run: true, v2: true, eyes: 'gpu-runner', gate: 'report', reseed: '', receipts_only: false, feed_only: false, eyes_only: false };
const NEW_ROUTE = '/v1/worlds/eden/joined';   // stands for any route only the new origin serves

/**
 * One release through the jobs. The origin serves the old routes until a real v2-move; ship's activation makes the new
 * page live, and its eyes walk it against the origin as it is then; controls walks it again. `fail` names jobs that
 * fail when they run. Returns what each job did and every 404 a walk logged.
 */
function play(graph, inputs, fail = []) {
  inputs = { ...INPUTS, ...inputs };
  const results = new Map(), order = [], log = [];
  const origin = new Set(['/v1/worlds/eden/parts']);
  let page = 'old', engineMoved = false, eyesWatching = false, verdict = false;
  // the new page asks for NEW_ROUTE; the old page asks only for what every origin serves
  const walk = (who) => { if (page === 'new' && !origin.has(NEW_ROUTE)) log.push(`${who}: 404 ${NEW_ROUTE}`); };
  const left = new Set(graph.keys());
  while (left.size) {
    const ready = [...left].filter((j) => graph.get(j).needs.every((n) => results.has(n)));
    assert.ok(ready.length, `release-order: a cycle among ${[...left].join(', ')}`);
    // worst case for the property: Engine v2's move as late as the needs allow
    const job = ready.find((j) => j !== 'v2-move') ?? ready[0];
    left.delete(job);
    const { needs, if: cond } = graph.get(job);
    const implicit = !/\b(cancelled|always|success|failure)\(\)/.test(cond);
    const runs = (!implicit || needs.every((n) => results.get(n) === 'success')) && (!cond || evaluate(cond, { inputs, results }));
    // the eyes watch from their job's start until ship's verdict (ship waits for them, so they end with it)
    if (job === 'ship') { eyesWatching = false; verdict = true; }
    if (!runs) { results.set(job, 'skipped'); continue; }
    order.push(job);
    const ok = !fail.includes(job);
    if (job === 'eyes' && !inputs.eyes_only && !verdict) eyesWatching = true;
    if (job === 'v2-move' && ok && !inputs.dry_run) {
      if (eyesWatching) log.push('v2-move: the engine moved while the eyes watched');
      origin.add(NEW_ROUTE); engineMoved = true;
    }
    if (job === 'ship' && ok) {
      if (!inputs.dry_run) page = 'new';
      // the eyes walk once ship has released (the handover), and ship passes only on their verdict
      walk('eyes');
    }
    if (job === 'controls' && ok) walk('controls');
    results.set(job, ok ? 'success' : 'failure');
  }
  return { results, order, log, engineMoved, page };
}

const graph = jobs(yml);
const ran = (r, ...names) => names.map((n) => r.results.get(n));

test('#5829: the jobs that activate, probe or walk the page all come after v2-move, and v2-move after none of them', () => {
  const ancestors = (j, seen = new Set()) => { for (const n of graph.get(j).needs) if (!seen.has(n)) { seen.add(n); ancestors(n, seen); } return seen; };
  for (const j of ['ship', 'eyes', 'eden-check', 'controls', 'look', 'publish']) assert.ok(ancestors(j).has('v2-move'), `${j} needs v2-move`);
  for (const j of ['ship', 'eyes', 'eden-check', 'controls', 'look', 'publish']) assert.ok(!ancestors('v2-move').has(j), `v2-move needs ${j}`);
});

test('#5829: a real ship whose page needs a route only the new origin serves walks clean, with no manual step', () => {
  const r = play(graph, { dry_run: false });
  assert.deepEqual(r.log, [], 'no 404 and nothing moved under the eyes');
  assert.ok(r.order.indexOf('v2-move') < r.order.indexOf('ship') && r.order.indexOf('v2-move') < r.order.indexOf('eyes'), r.order.join(' '));
  assert.deepEqual(ran(r, 'v2-move', 'ship', 'eyes', 'eden-check', 'controls', 'look', 'publish'), Array(7).fill('success'));
  assert.equal(r.page, 'new');
});

test('#5829: Engine v2 failing to stage or move stops the page from being activated against the old origin', () => {
  for (const failed of ['v2', 'v2-move']) {
    const r = play(graph, { dry_run: false }, [failed]);
    assert.deepEqual(ran(r, 'ship', 'eyes', 'publish'), ['skipped', 'skipped', 'skipped'], failed);
    assert.equal(r.page, 'old', failed);
    assert.deepEqual(r.log, [], failed);
  }
});

test('#5829: v2=false, a dry run and eyes_only still run what they ran before', () => {
  let r = play(graph, { dry_run: false, v2: false });
  assert.deepEqual(ran(r, 'v2', 'v2-move', 'ship', 'eyes', 'eden-check', 'controls', 'publish'), ['skipped', 'skipped', 'success', 'success', 'success', 'success', 'success']);
  r = play(graph, {});
  assert.deepEqual(ran(r, 'v2', 'v2-move', 'ship', 'eyes', 'eden-check', 'controls', 'publish'), ['success', 'success', 'success', 'success', 'success', 'success', 'skipped']);
  assert.equal(r.engineMoved, false); assert.equal(r.page, 'old');
  r = play(graph, { eyes_only: true });
  assert.deepEqual(r.order, ['preflight', 'eyes', 'controls', 'look']);
});

test('#5829: every job-level if: in the workflow is read, one line or a block scalar, and an unreadable one fails', () => {
  const declared = yml.split(/^jobs:\n/m)[1].split(/^(?= {2}[a-z][a-z0-9-]*:\n)/m)
    .filter((c) => /^ {4}if:/m.test(c)).map((c) => c.match(/^ {2}([a-z][a-z0-9-]*):/)[1]);
  assert.equal(declared.length, graph.size - 1, `every job but preflight has an if: (${declared.join(', ')})`);
  for (const j of declared) assert.ok(graph.get(j).if.length > 0, `${j}'s if: parsed to nothing`);
  const block = jobs("jobs:\n  a:\n    needs: [b]\n    if: >-\n      ${{ !cancelled() &&\n        inputs.v2 }}\n    runs-on: x\n");
  assert.equal(block.get('a').if, '!cancelled() && inputs.v2');
  assert.equal(jobs("jobs:\n  a:\n    if: |\n      needs.b.result == 'success'\n    steps: []\n").get('a').if, "needs.b.result == 'success'");
  assert.throws(() => jobs('jobs:\n  a:\n    if: ${{ }}\n'), /could not be read/);
});

test('#5829: with gate=required, a real ship needs clean receipts before Engine v2 stages, moves or the page goes live', () => {
  let r = play(graph, { dry_run: false, gate: 'required' });
  assert.deepEqual(r.log, []);
  assert.deepEqual(ran(r, 'receipts', 'v2', 'v2-move', 'ship', 'eyes', 'publish'), Array(6).fill('success'));
  r = play(graph, { dry_run: false, gate: 'required' }, ['receipts']);
  assert.deepEqual(ran(r, 'v2', 'v2-move', 'ship', 'eyes', 'publish'), Array(5).fill('skipped'));
  assert.equal(r.engineMoved, false); assert.equal(r.page, 'old');
});

test('#7383: a real ship whose look fails publishes nothing; the look runs in a dry run and with eyes_only', () => {
  let r = play(graph, { dry_run: false }, ['look']);
  assert.deepEqual(ran(r, 'ship', 'controls', 'look', 'publish'), ['success', 'success', 'failure', 'skipped']);
  r = play(graph, {});
  assert.equal(r.results.get('look'), 'success');
});
