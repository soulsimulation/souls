// A stand-in provider for a live seat (#6639): `turn` with claude-headless's interface that makes no model call. It
// answers the owner's message in the turn's text with the client (`pending`, then `ack <id> … --close failed`, run in
// the seat's folder as an agent would) and reports a fixed cost per turn, as the session's running total (`total_cost_usd`). It
// proves the paid cap and the scorer of a live run at $0: `errands.mjs run --engine v2 --seat
// tools/client-eval/seats/cost-stand-in.json --max-usd <n>`.
import { spawnSync } from 'node:child_process';

/** What each turn reports it cost, USD. */
export const TURN_USD = 0.15;
const totals = new Map();

export async function turn({ cwd, sessionId, text }) {
  const t0 = Date.now(), id = /"id":"([^"]+)"/.exec(String(text))?.[1] ?? null;
  const command = `node eden.mjs ack ${id} "a stand-in: no model ran" --close failed`;
  const run = (...words) => spawnSync(process.execPath, ['eden.mjs', ...words], { cwd, encoding: 'utf8', timeout: 120_000 });
  if (id) run('pending');   // the client acks only a message its daemon was given
  const r = id ? run('ack', id, 'a stand-in: no model ran', '--close', 'failed') : null;
  const out = String(r?.stdout ?? '').trim().split('\n').at(-1) ?? '';
  const total = Math.round(((totals.get(sessionId) ?? 0) + TURN_USD) * 1e6) / 1e6;
  totals.set(sessionId, total);
  const usage = { input_tokens: 1000, cache_read_input_tokens: 0, cache_creation_input_tokens: 0, output_tokens: 50 };
  const stream = [{ type: 'harness_user', text },
    { type: 'assistant', message: { id: `msg-${t0}`, usage, content: id ? [{ type: 'tool_use', name: 'Bash', input: { command } }] : [{ type: 'text', text: 'nothing to answer' }] } },
    ...(id ? [{ type: 'user', message: { content: [{ type: 'tool_result', content: out }] } }] : []),
    { type: 'result', subtype: 'success', total_cost_usd: total, session_id: sessionId }];
  return { stream, usage: { inputTokens: 1000, cachedTokens: 0, cacheCreationTokens: 0, outputTokens: 50, costUsd: total }, finalText: 'answered', sessionId, exit: 0, wallMs: Date.now() - t0, timedOut: false,
    toolCalls: id ? [{ name: 'Bash', cmd: command, result: out, isError: r?.status !== 0 }] : [] };
}
