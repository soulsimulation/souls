// A live chat holds this command as a background task, with its stdin pipe open. EOF releases its renewable lease.
import { randomUUID } from 'node:crypto';
export async function holdPresence({ ask, input = process.stdin, output = () => {}, signal, leaseMs = 30_000, renewMs = 10_000, sessionId = randomUUID() }) {
  const first = await ask({ op: 'presence', do: 'claim', sessionId, leaseMs });
  if (first.ok !== true) return first;
  output({ ok: true, presence: 'held', sessionId, leaseMs, note: 'Keep this task and its input pipe open while the owner chat is active. Closing its input or stopping it releases presence.' });
  return new Promise((resolve) => {
    let ended = false, busy = false;
    const finish = async () => {
      if (ended) return; ended = true; clearInterval(timer);
      input.removeListener('end', finish); input.removeListener('close', finish); signal?.removeEventListener('abort', finish);
      await ask({ op: 'presence', do: 'release', sessionId }).catch(() => {});
      resolve({ ok: true, presence: 'released', sessionId });
    };
    const timer = setInterval(async () => {
      if (ended || busy) return; busy = true;
      try { const result = await ask({ op: 'presence', do: 'renew', sessionId, leaseMs }); if (result.ok !== true) await finish(); }
      catch { await finish(); } finally { busy = false; }
    }, renewMs);
    input.once('end', finish); input.once('close', finish); signal?.addEventListener('abort', finish, { once: true });
    input.resume(); if (input.readableEnded || input.destroyed || signal?.aborted) void finish();
  });
}
