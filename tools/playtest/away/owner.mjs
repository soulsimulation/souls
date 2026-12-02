// The existing public owner-presence lease, held by the root-owned fixture.
// Only a plain owner correction is offered to a fresh ordinary director.
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { appendFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { waitForJson } from './controller.mjs';

export function ownerReturn({ actor, target, model, out, journal, signal, responseFor = (request, options) => waitForJson(join(out, 'owner-return.response.json'), options) }) {
  let holder, closed;
  const close = async () => {
    if (!holder) return;
    holder.stdin.end();
    const escalation = setTimeout(() => holder.kill('SIGTERM'), 5000);
    try { await closed; } finally { clearTimeout(escalation); holder = null; }
  };
  return {
    close,
    async present(event) {
      if (holder) throw Error('Owner presence is already held.');
      holder = spawn(process.execPath, [join(actor.folder, 'eden.mjs'), 'presence', 'hold', '--soul', target], { cwd: actor.folder, env: { PATH: process.env.PATH, HOME: process.env.HOME }, stdio: ['pipe', 'pipe', 'pipe'] });
      closed = new Promise((resolve, reject) => { holder.once('close', (code, reason) => resolve({ code, reason })); holder.once('error', reject); });
      closed.catch(() => {});
      let text = '';
      const held = new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(Error('Owner presence did not become held.')), 30_000);
        closed.then(() => { clearTimeout(timer); reject(Error('Owner presence ended.')); }, error => { clearTimeout(timer); reject(error); });
        holder.stdout.on('data', data => {
          appendFileSync(join(out, 'owner-presence.jsonl'), data, { mode: 0o600 }); text += data;
          if (text.split('\n').some(line => { try { const row = JSON.parse(line); return row.ok === true && row.presence === 'held'; } catch { return false; } })) { clearTimeout(timer); resolve(); }
        });
      });
      holder.stderr.on('data', data => appendFileSync(join(out, 'owner-presence-error.log'), data, { mode: 0o600 }));
      await held;
      const prompt = `Working directory: ${actor.folder}\nYour guide is skill.md. Read it. Client commands: node eden.mjs <command>, one per call, from this folder. Stay within this folder and those commands; never read credentials.\n\nOwner: ${event.text}`;
      writeFileSync(join(out, 'owner-return-prompt.txt'), prompt, { mode: 0o600 });
      const request = { schema: 'away-owner-return/1', requestId: randomUUID(), eventId: event.id, model, effort: 'high', requestedAt: Date.now(), actorFolder: actor.folder, promptFile: join(out, 'owner-return-prompt.txt') };
      writeFileSync(join(out, 'owner-return.request.json'), JSON.stringify(request), { mode: 0o600 });
      journal({ type: 'owner-return-request', ...request, presence: 'held', text: event.text });
      const response = await responseFor(request, { signal, timeoutMs: 120_000 });
      if (response.requestId !== request.requestId || response.eventId !== event.id || response.model !== model || response.effort !== 'high' || response.status !== 'completed' || typeof response.actor !== 'string' || !response.actor
        || !Number.isFinite(response.startedAt) || !Number.isFinite(response.endedAt) || response.startedAt < request.requestedAt || response.endedAt < response.startedAt || response.endedAt > Date.now()) throw Error('A matching actual owner director completion is required.');
      if (holder.exitCode !== null || holder.signalCode !== null) throw Error('Owner presence ended before the correction completed.');
      journal({ type: 'owner-return-result', response });
      return { applied: true, evidence: ['controller.jsonl#owner-return-request-and-result', 'owner-presence.jsonl'] };
    },
  };
}
