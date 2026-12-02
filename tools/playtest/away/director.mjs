// Codex's supported stdio app-server protocol gives explicit model identity,
// instruction sources, reroute notifications and per-turn token usage.
// https://developers.openai.com/codex/app-server
import { spawn } from 'node:child_process';
import { appendFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { createInterface } from 'node:readline';

const MODELS = new Set(['gpt-6.1-terra', 'gpt-6.1-sol', 'gpt-6-astra']);
const count = n => Number.isSafeInteger(n) && n >= 0;
export function requireDirectorIdentity(reply, requested) {
  if (!MODELS.has(requested) || reply.model !== requested || reply.reasoningEffort !== 'high'
    || !Array.isArray(reply.instructionSources) || reply.instructionSources.length) throw Error('Director model, effort or instruction provenance differs from the requested seat.');
}
export function turnUsage(tokenUsage) {
  const u = tokenUsage?.last;
  if (!u || ![u.inputTokens, u.outputTokens, u.cachedInputTokens, u.reasoningOutputTokens].every(count)) return null;
  return { tokensIn: u.inputTokens, tokensOut: u.outputTokens, cachedTokens: u.cachedInputTokens, reasoningTokens: u.reasoningOutputTokens };
}

export async function openDirector({ folder, model, log, executable = 'codex', timeoutMs = 30_000 } = {}) {
  if (!MODELS.has(model)) throw Error('Only the requested Terra, Sol and Astra seats are permitted.');
  mkdirSync(folder, { recursive: true });
  mkdirSync(join(folder, 'tmp'), { recursive: true });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, TMPDIR: join(folder, 'tmp'), BRAIN_MODE: 'fake' };
  if (process.env.CODEX_HOME) env.CODEX_HOME = process.env.CODEX_HOME;
  const args = ['app-server', '--listen', 'stdio://', '-c', 'project_doc_max_bytes=0', '-c', 'developer_instructions=""',
    '-c', 'model_reasoning_effort="high"', '-c', 'features.apps=false', '-c', 'features.plugins=false',
    '-c', 'skills.include_instructions=false',
    '-c', 'mcp_servers.node_repl.enabled=false', '-c', 'mcp_servers.openaiDeveloperDocs.enabled=false',
    '-c', 'sandbox_mode="workspace-write"', '-c', 'sandbox_workspace_write.network_access=true', '-c', 'approval_policy="never"'];
  const child = spawn(executable, args, { cwd: folder, env, detached: true, stdio: ['pipe', 'pipe', 'pipe'] });
  const pending = new Map(), notifications = [], listeners = new Set();
  let next = 0, broken = null, active = false, threadId;
  const journal = row => appendFileSync(log, JSON.stringify({ at: Date.now(), ...row }) + '\n');
  const send = row => { journal({ direction: 'request', ...row }); child.stdin.write(JSON.stringify(row) + '\n'); };
  const fail = error => { broken ??= error; for (const p of pending.values()) { clearTimeout(p.timer); p.reject(error); } pending.clear(); for (const l of listeners) l({ method: 'transport/failed', error }); };
  child.on('error', fail);
  child.on('exit', () => fail(Error('Director transport exited.')));
  child.stderr.on('data', chunk => appendFileSync(`${log}.stderr`, chunk));
  child.stdin.on('error', fail);
  const lines = createInterface({ input: child.stdout });
  lines.on('line', line => {
    let row; try { row = JSON.parse(line); } catch { fail(Error('Director sent non-JSON protocol data.')); return; }
    journal({ direction: 'response', ...row });
    if ('id' in row && !row.method) {
      const p = pending.get(row.id); if (!p) return;
      pending.delete(row.id); clearTimeout(p.timer);
      if (row.error) p.reject(Error(`Director request refused: ${row.error.message}`)); else p.resolve(row.result);
    } else if (row.method && 'id' in row) {
      // A test seat cannot get an extra approval or request an invented owner answer.
      send({ id: row.id, error: { code: -32601, message: 'No interactive harness answer is available.' } });
    } else {
      notifications.push(row);
      if (row.method === 'model/rerouted') fail(Error('Director model was rerouted; no substitute is allowed.'));
      for (const l of listeners) l(row);
    }
  });
  const request = (method, params, ms = timeoutMs) => new Promise((resolve, reject) => {
    if (broken) { reject(broken); return; }
    const id = ++next;
    const timer = setTimeout(() => { pending.delete(id); reject(Error(`Director ${method} timed out.`)); }, ms);
    pending.set(id, { resolve, reject, timer }); send({ id, method, params });
  });
  const close = async () => {
    child.stdin.end();
    if (child.exitCode === null) { try { process.kill(-child.pid, 'SIGTERM'); } catch {} }
    const end = Date.now() + 1000;
    while (child.exitCode === null && Date.now() < end) await new Promise(ok => setTimeout(ok, 25));
    if (child.exitCode === null) { try { process.kill(-child.pid, 'SIGKILL'); } catch {} }
    for (const p of pending.values()) clearTimeout(p.timer);
    lines.close();
  };
  try {
    await request('initialize', { clientInfo: { name: 'souls_away_playtest', version: '1' }, capabilities: { experimentalApi: true } });
    send({ method: 'initialized', params: {} });
    const reply = await request('thread/start', { model, modelProvider: 'openai', cwd: folder, sandbox: 'workspace-write', approvalPolicy: 'never', ephemeral: true,
      developerInstructions: '', config: { project_doc_max_bytes: 0, model_reasoning_effort: 'high' } });
    requireDirectorIdentity(reply, model); threadId = reply.thread.id;
    return {
      identity: { model: reply.model, effort: reply.reasoningEffort, instructionSources: reply.instructionSources }, threadId, close,
      async turn(text, { maxWallMs = 600_000 } = {}) {
        if (active) throw Error('Only one turn per owner may run at a time.');
        if (broken) throw broken;
        active = true;
        const from = notifications.length;
        let listener, timer;
        const complete = new Promise((resolve, reject) => {
          listener = row => { if (row.method === 'transport/failed') reject(row.error); else if (row.method === 'turn/completed' && row.params.threadId === threadId) resolve(row.params.turn); };
          listeners.add(listener); timer = setTimeout(() => reject(Error('Director turn exceeded its wall limit.')), maxWallMs);
        });
        // Handle a possible completion/transport failure before turn/start replies.
        complete.catch(() => {});
        try {
          const started = await request('turn/start', { threadId, model, effort: 'high', input: [{ type: 'text', text, text_elements: [] }] });
          const ended = await complete;
          const rows = notifications.slice(from);
          const usage = rows.findLast(r => r.method === 'thread/tokenUsage/updated' && r.params.turnId === started.turn.id)?.params.tokenUsage;
          const final = rows.filter(r => r.method === 'item/completed' && r.params.item?.type === 'agentMessage').map(r => r.params.item.text).join('\n');
          return { status: ended.status, error: ended.error ?? null, usage: turnUsage(usage), final, model, effort: 'high', threadId, turnId: started.turn.id };
        } catch (error) { broken ??= error; throw error; }
        finally { clearTimeout(timer); listeners.delete(listener); active = false; }
      },
    };
  } catch (error) { await close(); throw error; }
}
