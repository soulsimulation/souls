// node --test tools/world-launcher/op-souls.test.mjs — lane OPS2: the operator's TEST-Soul guards (op-souls.mjs), which
// refuse before any world is called. #6563: the commands end to end through the old world's op-souls routes went with the
// old engine.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { notTestWorld, deniedSoul, opSoul, NEVER_TEST_SLUGS } from './op-souls.mjs';

test('guards without a world process: test flag or allowlist, never product worlds or forks, Gene\'s Souls by id and name', () => {
  const d = mkdtempSync(join(tmpdir(), 'op-souls-guard-'));
  try {
    assert.equal(notTestWorld(null, d)[1], 'not-found');
    assert.equal(notTestWorld({ slug: 'bench-hamlet' }, d)[1], 'op.not-test-world', 'scratch by name is not enough: it must be flagged');
    assert.equal(notTestWorld({ slug: 'bench-hamlet', test: true }, d), null);
    writeFileSync(join(d, 'op-test-worlds.json'), JSON.stringify(['release-probe', 'eden-2026']));
    assert.equal(notTestWorld({ slug: 'release-probe' }, d), null, 'listed in op-test-worlds.json');
    for (const slug of NEVER_TEST_SLUGS) assert.equal(notTestWorld({ slug, test: true }, d)[1], 'op.not-test-world', slug);
    assert.equal(notTestWorld({ slug: 'eden', fork: { slug: 'eden' }, test: true }, d)[1], 'op.not-test-world');
    assert.ok(deniedSoul(d, 's_c8520a0a76', 'TestAnything')); assert.ok(deniedSoul(d, 's_x', 'Kwyjibo')); assert.ok(deniedSoul(d, undefined, 'TestKwyjibo2'));
    assert.ok(!deniedSoul(d, 's_0f72ce999a', 'TestMsg'));
    writeFileSync(join(d, 'op-deny-souls.json'), JSON.stringify({ ids: ['s_aaaaaaaaaa'], names: ['Gene.Agent'] }));
    assert.ok(deniedSoul(d, 's_aaaaaaaaaa', 'TestX')); assert.ok(deniedSoul(d, 's_b', 'Test gene.agent')); assert.ok(!deniedSoul(d, 's_b', 'Test geneXagent'), 'names are literal, not patterns');
  } finally { rmSync(d, { recursive: true, force: true }); }
});

test('god-approve guards without a world process: product worlds and unflagged worlds are refused before the world is called', async () => {
  const d = mkdtempSync(join(tmpdir(), 'op-god-guard-'));
  try {
    let called = 0; const call = async () => { called++; return [200, { ok: true }]; };
    const run = (w, body) => opSoul({ verb: 'god-approve', body: { slug: w.slug, code: 'ABCD-EFGH', ...body }, registry: { get: () => w }, dataDir: d, ensure: async () => 1, call });
    for (const slug of NEVER_TEST_SLUGS) assert.equal((await run({ slug, test: true }))[1].code, 'op.not-test-world', slug);
    assert.equal((await run({ slug: 'bench-hamlet' }))[1].code, 'op.not-test-world', 'bench-hamlet is not flagged test');
    assert.equal((await run({ slug: 'release-probe', test: true }, { code: '' }))[1].code, 'invalid', 'the code is required');
    assert.equal(called, 0);
    assert.equal((await run({ slug: 'release-probe', test: true }))[0], 200); assert.equal(called, 1);
  } finally { rmSync(d, { recursive: true, force: true }); }
});
