// #5893: every Souls daemon this computer's user runs, across homes, and reaping those nothing needs any more.
//
// A daemon's command line names its home and its Soul (daemon/client.mjs `launch`), so the process table finds them
// all, in every home, with no list kept outside a home. Only this user's processes are read, and of their command
// lines only a daemon's is kept. `daemons` asks each one that answers for its status (client, last command); `reap`
// and `doctor` decide from the process table and the homes' own files alone.
//
// Reaped: a daemon whose home, Soul folder or token is gone, or whose Soul is retired (stopped as the owner's `quit`
// stops it, so Away does not start it again); one running a client older than its home's (stopped; its next command
// or Away's next dispatch starts the home's); and an Away turn's process group left running with no dispatcher.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { request } from '../daemon/client.mjs';
import { childAlive, childRecord, stopOwnedChild } from '../away/process.mjs';
import { alive, area } from '../away/state.mjs';
import { clientOf, outdated, soulsWithTokens } from './home.mjs';

const SOUL_ID = /^[sc]_[A-Za-z0-9_-]+$/;
// `<node> <...>/daemon/daemon.mjs --home <home> --soul <id> --pkg <pkg> [--ready-fd 3]`, quoted where Windows quotes.
const DAEMON = /^(.*?daemon[\\/]daemon\.mjs)"?\s+--home\s+"?(.+?)"?\s+--soul\s+"?([sc]_[A-Za-z0-9_-]+)"?\s+--pkg\s/;

/** Seconds from ps's elapsed time, `[[dd-]hh:]mm:ss`. */
export function elapsed(etime) {
  const m = /^(?:(\d+)-)?(?:(\d+):)?(\d+):(\d+)$/.exec(String(etime).trim());
  return m ? ((Number(m[1] ?? 0) * 24 + Number(m[2] ?? 0)) * 60 + Number(m[3])) * 60 + Number(m[4]) : null;
}

/** A daemon of a process table row's command line, or null. */
export function daemonOf(args) {
  const m = DAEMON.exec(String(args));
  return m ? { home: m[2], soul: m[3], client: clientOf(m[1]) } : null;
}

/**
 * This user's Souls daemons from the process table: `{pid, home, soul, client, rssBytes, upS}`. `exec` and `platform`
 * stand in for a test's; Windows is asked through PowerShell, which hands back daemons' command lines alone.
 */
export function processes({ platform = process.platform, exec = execFileSync, uid = process.getuid?.() } = {}) {
  if (platform === 'win32') {
    const script = "Get-CimInstance Win32_Process -Filter \"Name='node.exe'\" | Where-Object { $_.CommandLine -match 'daemon.mjs.+--home.+--soul' } | " +
      "Select-Object ProcessId,WorkingSetSize,@{n='Up';e={[int]((Get-Date)-$_.CreationDate).TotalSeconds}},CommandLine | ConvertTo-Json -Compress";
    const text = String(exec('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], { encoding: 'utf8', windowsHide: true }) || '[]');
    const rows = JSON.parse(text.trim() || '[]');
    return (Array.isArray(rows) ? rows : [rows]).flatMap((r) => {
      const d = daemonOf(r.CommandLine ?? '');
      return d ? [{ pid: Number(r.ProcessId), ...d, rssBytes: Number(r.WorkingSetSize) || null, upS: Number.isFinite(r.Up) ? r.Up : null }] : [];
    });
  }
  const text = String(exec('ps', ['-U', String(uid), '-o', 'pid=,rss=,etime=,args='], { encoding: 'utf8' }));
  return text.split('\n').flatMap((line) => {
    const m = /^\s*(\d+)\s+(\d+)\s+(\S+)\s+(.*)$/.exec(line), d = m && daemonOf(m[4]);
    return d ? [{ pid: Number(m[1]), ...d, rssBytes: Number(m[2]) * 1024, upS: elapsed(m[3]) }] : [];
  });
}

const readJson = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return {}; } };
/** A daemon's socket, by the layout `runtimeOf` makes, without making its folder (a home may be gone). */
const socketOf = (home, soul) => join(home, 'souls', soul, 'runtime', 'daemon.sock');

/** Why a daemon should be stopped, or null: from its home's files alone. */
export function reapReason({ home, soul, client }) {
  if (!existsSync(home)) return 'home-gone';
  if (!SOUL_ID.test(soul) || !existsSync(join(home, 'souls', soul))) return 'soul-removed';
  let held; try { held = soulsWithTokens(home); } catch { held = null; }
  if (held && !held.includes(soul)) return 'no-token';
  const config = readJson(join(home, 'config.json'));
  if (config.souls?.[soul]?.retiredAt) return 'retired';
  if (outdated(client, config.client)) return 'old-client';
  return null;
}

/** An Away turn's process group still running while no dispatcher holds the turn: `{home, pid}`, or null. */
export function orphanChild(home, options = {}) {
  let child; try { child = childRecord(home); } catch { return null; }
  if (!child || !childAlive(home, options)) return null;
  const owner = readJson(join(area(home), 'turn.lock', 'owner.json'));
  return alive(owner.pid) ? null : { home, pid: child.pid };
}

/** The homes to look in for orphaned turns: each daemon's, and the one this command runs in. */
const homesOf = (rows, home) => [...new Set([...(home ? [home] : []), ...rows.map((r) => r.home)])].filter((h) => existsSync(h));

/** What `reap` would stop, read only: `{daemons: [{soul, home, pid, client, reason}], children: [{home, pid}]}`. */
export function reapable({ home, list = processes, ...options } = {}) {
  const rows = list(options);
  const daemons = rows.flatMap((r) => { const reason = reapReason(r); return reason ? [{ soul: r.soul, home: r.home, pid: r.pid, client: r.client, reason }] : []; });
  const children = homesOf(rows, home).map((h) => orphanChild(h, options)).filter(Boolean);
  return { daemons, children };
}

/** `daemons`: every daemon across homes, each asked for its status when it answers. Starts none, stops none. */
export async function daemons({ home, list = processes, ask = (r) => request(socketOf(r.home, r.soul), { op: 'status' }, 1500), ...options } = {}) {
  const rows = list(options);
  const out = await Promise.all(rows.map(async (r) => {
    let s = null;
    try { s = await ask(r); } catch { /* not answering */ }
    const answered = s?.ok === true && s.soul === r.soul;
    return {
      soul: r.soul, home: r.home, pid: r.pid, answering: answered,
      client: answered && s.daemonClient ? s.daemonClient : r.client,
      memoryBytes: answered && s.rssBytes ? s.rssBytes : r.rssBytes,
      upS: answered && Number.isFinite(s.upMs) ? Math.round(s.upMs / 1000) : r.upS,
      lastCommand: answered ? s.lastCommand ?? null : null,
      ...(answered ? { world: s.world ?? null, connected: !!s.connected } : {}),
      reap: reapReason(r),
    };
  }));
  const children = homesOf(rows, home).map((h) => orphanChild(h, options)).filter(Boolean);
  return { ok: true, daemons: out, orphanTurns: children,
    ...(out.some((d) => d.reap) || children.length ? { then: 'reap stops each daemon with a reason and each orphaned turn' } : {}),
    note: 'Every Souls daemon of this computer\'s user, in every home. lastCommand is null for a daemon from before 0.155 or one not answering.' };
}

/**
 * `reap`: stops each daemon `reapable` names, by its socket's `stop` (`quit` for a retired Soul), else by a TERM to
 * its pid when it does not answer; and each orphaned turn's process group. Gives what it stopped.
 */
export async function reap({ home, list = processes, ask = (r, req) => request(socketOf(r.home, r.soul), req, 5000), kill = process.kill, ...options } = {}) {
  const found = reapable({ home, list, ...options }), stopped = [], failed = [];
  for (const d of found.daemons) {
    try {
      const a = await ask(d, { op: 'stop', ...(d.reason === 'retired' ? { quit: true } : {}) });
      if (a?.ok !== true) throw new Error('refused');
      stopped.push({ ...d, by: 'stop' });
    } catch {
      try { kill(d.pid, 'SIGTERM'); stopped.push({ ...d, by: 'term' }); }
      catch (e) { if (e.code === 'ESRCH') stopped.push({ ...d, by: 'gone' }); else failed.push({ ...d, code: e.code ?? 'not-stopped' }); }
    }
  }
  const children = [];
  for (const c of found.children) {
    const ok = await (options.stopChild ?? stopOwnedChild)(c.home, options);
    (ok ? children : failed).push({ ...c, ...(ok ? {} : { code: 'away-child-still-running' }) });
  }
  return { ok: failed.length === 0, stopped, orphanTurnsStopped: children, failed,
    say: stopped.length || children.length ? `Stopped ${stopped.length} daemon(s) and ${children.length} orphaned away turn(s). A Soul whose client was old starts the home's own at its next command.` : 'Nothing to reap.' };
}
