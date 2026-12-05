// Local review rows; never a source of ownership or cancellation state.
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { area } from './state.mjs';
export const LOG_LIMIT = 1000;
export function readLog(home) {
  try { return readFileSync(join(area(home), 'log.jsonl'), 'utf8').split('\n').filter(Boolean).map((row) => JSON.parse(row)); }
  catch (e) { if (e.code === 'ENOENT') return []; throw e; }
}
export function logWake(home, wake, event, { soul, turnId = null, outcome = null, action, receipt, tokens, now = Date.now() } = {}) {
  mkdirSync(area(home), { recursive: true, mode: 0o700 });
  const time = typeof wake.happenedAt === 'string' ? Date.parse(wake.happenedAt) : wake.happenedAt;
  const row = { version: 1, wakeId: wake.wakeId, intentionId: wake.intentionId ?? null, soul,
    happenedAt: new Date(Number.isFinite(time) ? time : now).toISOString(), at: new Date(now).toISOString(), event,
    reason: String(wake.reason ?? 'work waiting').slice(0, 1000), turnId, outcome, ...(action ? { action } : {}), ...(receipt ? { receipt } : {}),
    // #5887: on a turn's end rows, what its harness reported spending on the whole turn (null: it reported none).
    ...(tokens !== undefined ? { tokens } : {}) };
  const file = join(area(home), 'log.jsonl');
  appendFileSync(file, JSON.stringify(row) + '\n', { mode: 0o600 });
  const rows = readLog(home);
  if (rows.length > LOG_LIMIT) {
    let dropped = 0; try { dropped = Number(readFileSync(join(area(home), 'log-dropped'), 'utf8')) || 0; } catch { /* first rotation */ }
    writeFileSync(file, rows.slice(-LOG_LIMIT).map((v) => JSON.stringify(v)).join('\n') + '\n', { mode: 0o600 });
    writeFileSync(join(area(home), 'log-dropped'), String(dropped + rows.length - LOG_LIMIT), { mode: 0o600 });
  }
  return row;
}
const HOUR = 3_600_000;
/** Each ended away turn since `from`, once by its id, with the tokens its harness reported (null: none). */
export function turnTokens(rows, from = -Infinity) {
  const turns = new Map();
  for (const r of rows) {
    if (!r.turnId || !('tokens' in r) || turns.has(r.turnId)) continue;
    const at = Date.parse(r.at);
    if (Number.isFinite(at) && at >= from) turns.set(r.turnId, { at, tokens: r.tokens });
  }
  return turns;
}
/**
 * #5887: tokens per away turn and per away hour, over the last 24 hours of the log. A turn's end rows each carry the
 * whole turn's tokens, so each turn is counted once, by its id. Per away hour divides by the hours away was on in
 * that window, at least one (`enabledAt`, when away was last switched on; off: the whole window). `unreported`: turns that ended
 * with no count from their harness.
 */
export function tokenSummary(rows, { now = Date.now(), enabledAt = null } = {}) {
  const from = now - 24 * HOUR, turns = turnTokens(rows, from);
  const reported = [...turns.values()].filter((t) => Number.isFinite(t.tokens?.total));
  const sum = (list) => list.reduce((n, t) => n + t.tokens.total, 0), day = sum(reported);
  const hours = Math.max((now - Math.max(from, Number.isFinite(enabledAt) ? enabledAt : from)) / HOUR, 1);
  return { turns: turns.size, unreported: turns.size - reported.length, perTurn: reported.length ? Math.round(day / reported.length) : null,
    perAwayHour: reported.length ? Math.round(day / hours) : null, lastHour: sum(reported.filter((t) => t.at >= now - HOUR)), last24h: day,
    ...(reported.some((t) => Number.isFinite(t.tokens.costUsd)) ? { costUsd24h: Math.round(reported.reduce((n, t) => n + (t.tokens.costUsd ?? 0), 0) * 10000) / 10000 } : {}) };
}
export function droppedLogRows(home) { try { return Number(readFileSync(join(area(home), 'log-dropped'), 'utf8')) || 0; } catch { return 0; } }
export function plainRow(row) { return `${row.at ?? row.happenedAt} ${row.soul}: ${row.event} — ${row.reason}; intention ${row.intentionId ?? 'none'}, turn ${row.turnId ?? 'none'}; ${row.outcome ?? 'waiting'}${row.receipt ? `; receipt ${row.receipt.sequence}: ${row.receipt.phase}` : ''}${Number.isFinite(row.tokens?.total) ? `; turn tokens ${row.tokens.total}` : ''}`; }
