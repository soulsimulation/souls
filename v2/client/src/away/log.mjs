// Local review rows; never a source of ownership or cancellation state.
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { area } from './state.mjs';
export const LOG_LIMIT = 1000;
export function readLog(home) {
  try { return readFileSync(join(area(home), 'log.jsonl'), 'utf8').split('\n').filter(Boolean).map((row) => JSON.parse(row)); }
  catch (e) { if (e.code === 'ENOENT') return []; throw e; }
}
export function logWake(home, wake, event, { soul, turnId = null, outcome = null, action, receipt, now = Date.now() } = {}) {
  mkdirSync(area(home), { recursive: true, mode: 0o700 });
  const time = typeof wake.happenedAt === 'string' ? Date.parse(wake.happenedAt) : wake.happenedAt;
  const row = { version: 1, wakeId: wake.wakeId, intentionId: wake.intentionId ?? null, soul,
    happenedAt: new Date(Number.isFinite(time) ? time : now).toISOString(), at: new Date(now).toISOString(), event,
    reason: String(wake.reason ?? 'work waiting').slice(0, 1000), turnId, outcome, ...(action ? { action } : {}), ...(receipt ? { receipt } : {}) };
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
export function droppedLogRows(home) { try { return Number(readFileSync(join(area(home), 'log-dropped'), 'utf8')) || 0; } catch { return 0; } }
export function plainRow(row) { return `${row.at ?? row.happenedAt} ${row.soul}: ${row.event} — ${row.reason}; intention ${row.intentionId ?? 'none'}, turn ${row.turnId ?? 'none'}; ${row.outcome ?? 'waiting'}${row.receipt ? `; receipt ${row.receipt.sequence}: ${row.receipt.phase}` : ''}`; }
