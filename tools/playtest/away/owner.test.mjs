import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { outputFolder, ROOT } from './run.mjs';
import { ownerReturn } from './owner.mjs';

test('owner return holds the real command lifecycle and exposes only the plain owner correction', async () => {
  const out = outputFolder(join(ROOT, '.local/away', `owner-return-${process.pid}`));
  let owner;
  try {
    writeFileSync(join(out, 'eden.mjs'), `console.log(JSON.stringify({ok:true,presence:'held'}));
const timer=setInterval(()=>{},1000); process.stdin.once('end',()=>clearInterval(timer)); process.stdin.resume();`);
    const event = { id: 'return', kind: 'owner-present', text: 'I am back. Have Alder stay here.' };
    const rows = [];
    owner = ownerReturn({ actor: { folder: out }, target: 's_alder', model: 'gpt-6.1-terra', out, journal: row => rows.push(row),
      responseFor: async request => ({ requestId: request.requestId, eventId: event.id, model: 'gpt-6.1-terra', effort: 'high', status: 'completed', actor: 'actual-director', startedAt: request.requestedAt, endedAt: Date.now() }) });
    assert.equal((await owner.present(event)).applied, true);
    const prompt = readFileSync(join(out, 'owner-return-prompt.txt'), 'utf8');
    assert.ok(prompt.endsWith('Owner: ' + event.text));
    assert.ok(!/dispatcher|SOULS_AWAY|failed test|scheduled act/.test(prompt));
    assert.equal(rows[0].presence, 'held');
    await assert.rejects(owner.present(event), /already held/);
  } finally { await owner?.close(); rmSync(out, { recursive: true, force: true }); }
});
