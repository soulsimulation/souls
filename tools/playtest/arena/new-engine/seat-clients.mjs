// Which process each seat's client is (#5442): its id and when it started, so a run can say whether a client came back
// as the same process. A client's daemon names its home folder on its own command line (`v2/client/src/daemon/
// client.mjs`), so `pgrep` finds it by that folder and gives only ids. `ps` is then asked for those ids' start times and
// nothing else. No other process's line is ever given to this program. It signals nothing and opens no home.
import { execFile } from 'node:child_process';

const run = (file, args) => new Promise((ok) => execFile(file, args, { timeout: 10_000 }, (e, out) => ok({ code: e ? (e.code ?? -1) : 0, out: String(out) })));
/** A path as an extended regular expression that matches only itself. */
export const literal = (path) => path.replace(/[^A-Za-z0-9/_-]/g, '\\$&');

/** → {ada: {pid, started}, …}; a seat with no client, several, or an unreadable answer says `{why: 'not read: …'}`. */
export async function clientsNow(seats, ask = run) {
  const out = {};
  for (const { label, home } of seats) {
    const found = await ask('pgrep', ['-f', '--', `daemon[.]mjs --home ${literal(home)} `]);
    const pids = found.out.split('\n').filter((l) => /^\d+$/.test(l));
    if (found.code !== 0 || pids.length !== 1) { out[label] = { why: `not read: ${found.code > 1 || found.code < 0 ? 'pgrep failed' : `${pids.length} clients found`}` }; continue; }
    const at = (await ask('ps', ['-o', 'lstart=', '-p', pids[0]])).out.trim();
    out[label] = /^[A-Za-z]{3} [A-Za-z]{3} +\d+ \d\d:\d\d:\d\d \d{4}$/.test(at) ? { pid: Number(pids[0]), started: at } : { why: 'not read: its start time' };
  }
  return out;
}
