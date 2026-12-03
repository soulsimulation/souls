#!/usr/bin/env node
// Fixture-only adapter: the real dispatcher starts this process. A controller
// allocates one fresh collaboration actor and writes its actual result back.
// Exit success means a turn completed, never that a wake was handled.
import { randomUUID } from 'node:crypto';
import { appendFileSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// Codex rows are historical; Claude seats run on the existing login (seat.mjs).
export const MODELS = new Set(['gpt-6.1-terra', 'gpt-6.1-sol', 'gpt-6-astra', 'claude-sonnet', 'claude-opus']);
// The two forms the pinned dispatcher spawns (v2/client/src/away/runner.mjs): which one ran is recorded, never assumed.
function promptOf(argv) {
  if (argv[0] === '-p' && argv.length === 4 && argv[2] === '--allowedTools' && argv[3] === 'Bash(node:*)' && typeof argv[1] === 'string' && argv[1].trim()) return { harness: 'claude', prompt: argv[1] };
  if (argv[0] === 'exec' && typeof argv.at(-1) === 'string' && argv.at(-1).trim()) return { harness: 'codex', prompt: argv.at(-1) };
  throw Error('The dispatcher must supply its actual exec or -p prompt.');
}
const count = n => Number.isSafeInteger(n) && n >= 0;
export function requestOf(argv, env, config, now = Date.now()) {
  if (!MODELS.has(config.model) || config.effort !== 'high' || env.SOULS_HOME !== config.home) throw Error('Bridge owner or requested model differs.');
  const { harness, prompt } = promptOf(argv);
  const authority = Object.fromEntries(Object.entries(env).filter(([key]) => key.startsWith('SOULS_AWAY_')));
  const historical = config.source === 'historical-schedule-headless';
  if (historical) {
    if (config.revision !== '2c4724fa623c66bab1fec3be06980fb4dfb80a7f' || Object.keys(authority).length) throw Error('Historical transport must use the exact baseline without invented dispatcher tags.');
  } else if ((config.source && config.source !== 'integrated-dispatcher') || !authority.SOULS_AWAY_TURN_ID || !authority.SOULS_AWAY_GENERATION) throw Error('The bridge requires the actual dispatcher authority.');
  return { schema: 'away-bridge-request/1', source: historical ? 'historical-schedule-headless' : 'integrated-dispatcher', revision: config.revision ?? null, requestId: randomUUID(), model: config.model, effort: 'high', home: config.home,
    harness, prompt, argv, authority, requestedAt: now, expiresAt: now + (config.maxWallMs ?? 600_000) };
}
export function responseOf(request, response) {
  if (response.requestId !== request.requestId || response.model !== request.model || response.effort !== request.effort
    || typeof response.actor !== 'string' || !response.actor || !['completed', 'failed', 'cancelled'].includes(response.status)) throw Error('Bridge result lacks matching real actor identity and outcome.');
  const u = response.usage;
  const detail = u && ['input', 'cacheRead', 'cacheCreation', 'output'].every(k => count(u[k])) ? { input: u.input, cacheRead: u.cacheRead, cacheCreation: u.cacheCreation, output: u.output } : {};
  const usage = u && count(u.tokensIn) && count(u.tokensOut) ? { tokensIn: u.tokensIn, tokensOut: u.tokensOut, ...detail } : null;
  return { exit: response.status === 'completed' ? 0 : 1, actor: response.actor, status: response.status, usage,
    modelId: typeof response.modelId === 'string' && response.modelId ? response.modelId : null,
    startedAt: count(response.startedAt) ? response.startedAt : null, endedAt: count(response.endedAt) ? response.endedAt : null };
}
const atomic = (file, row) => { writeFileSync(`${file}.tmp`, JSON.stringify(row) + '\n', { mode: 0o600 }); renameSync(`${file}.tmp`, file); };

export async function bridge({ config, argv, env = process.env, signal = null } = {}) {
  const request = requestOf(argv, env, config);
  mkdirSync(config.queue, { recursive: true, mode: 0o700 });
  const file = join(config.queue, `${request.requestId}.request.json`), answer = join(config.queue, `${request.requestId}.response.json`);
  atomic(file, request);
  const finish = row => appendFileSync(join(config.queue, 'turns.jsonl'), JSON.stringify({ source: request.source, requestId: request.requestId, model: request.model, harness: request.harness ?? null, turnId: request.authority.SOULS_AWAY_TURN_ID ?? null,
    generation: request.authority.SOULS_AWAY_GENERATION ?? null, requestedAt: request.requestedAt, finishedAt: Date.now(), ...row }) + '\n', { mode: 0o600 });
  try {
    while (Date.now() <= request.expiresAt) {
      signal?.throwIfAborted();
      if (existsSync(answer)) {
        const response = JSON.parse(readFileSync(answer, 'utf8')), result = responseOf(request, response);
        finish({ ...result, transportOverheadMs: count(response.startedAt) && count(response.endedAt) && response.startedAt >= request.requestedAt && response.endedAt >= response.startedAt && response.endedAt <= Date.now()
          ? (response.startedAt - request.requestedAt) + (Date.now() - response.endedAt) : null });
        return result.exit;
      }
      await new Promise(ok => setTimeout(ok, 100));
    }
    throw Error('Bridge real actor result timed out.');
  } catch (error) {
    atomic(join(config.queue, `${request.requestId}.cancelled.json`), { requestId: request.requestId, cancelledAt: Date.now(), reason: signal?.aborted ? 'dispatcher cancelled' : 'no verified turn result' });
    finish({ exit: 1, status: 'unverified', usage: null });
    throw error;
  }
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  if (args[0] !== '--config' || !args[1]) throw Error('A fixture bridge config is required.');
  const config = JSON.parse(readFileSync(args[1], 'utf8')), controller = new AbortController();
  for (const s of ['SIGINT', 'SIGTERM']) process.once(s, () => controller.abort(Error('Dispatcher cancelled.')));
  bridge({ config, argv: args.slice(2), signal: controller.signal }).then(code => { process.exitCode = code; }).catch(() => { process.exitCode = 1; });
}
