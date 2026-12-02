// Owned process groups survive a crashed dispatcher. Keep the record and exclusion until the whole group is gone.
import { execFileSync } from 'node:child_process';
import { readFileSync, unlinkSync } from 'node:fs';
import { join } from 'node:path';
const recordFile = (home) => join(home, 'away', 'child.json');
export function childRecord(home) { try { return JSON.parse(readFileSync(recordFile(home), 'utf8')); } catch (e) { if (e.code === 'ENOENT') return null; throw e; } }
const valid = (pid) => Number.isInteger(pid) && pid > 1;
function exists(pid, kill) { try { kill(pid, 0); return true; } catch (e) { return e.code !== 'ESRCH'; } }
function windowsTree(pid, exec) {
  // Only process relationships are read, never command lines, accounts or environment variables.
  const rows = JSON.parse(String(exec('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', 'Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId | ConvertTo-Json -Compress'], { encoding: 'utf8', windowsHide: true }) || '[]'));
  const tree = new Set([pid]); let changed = true;
  while (changed) { changed = false; for (const row of Array.isArray(rows) ? rows : [rows]) if (tree.has(Number(row.ParentProcessId)) && !tree.has(Number(row.ProcessId))) { tree.add(Number(row.ProcessId)); changed = true; } }
  return [...tree].filter(valid);
}
export function childAlive(home, { platform = process.platform, kill = process.kill, exec = execFileSync } = {}) {
  const child = childRecord(home); if (!valid(child?.pid)) return false;
  if (platform !== 'win32') return exists(-child.pid, kill);
  return windowsTree(child.pid, exec).some((pid) => exists(pid, kill));
}
export async function stopOwnedChild(home, options = {}) {
  const { platform = process.platform, kill = process.kill, exec = execFileSync, waitMs = 2000 } = options;
  const child = childRecord(home); if (!valid(child?.pid)) return true;
  const isAlive = () => childAlive(home, { platform, kill, exec });
  const signal = (force) => {
    if (platform !== 'win32') { try { kill(-child.pid, force ? 'SIGKILL' : 'SIGTERM'); } catch (e) { if (e.code !== 'ESRCH') throw e; } }
    else {
      // Query descendants even if the leader is gone, then stop every surviving branch with taskkill's tree flag.
      for (const pid of windowsTree(child.pid, exec).reverse()) if (exists(pid, kill)) {
        try { exec('taskkill.exe', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore', windowsHide: true }); }
        catch { if (exists(pid, kill)) throw Object.assign(new Error('The away process tree could not be stopped.'), { code: 'away-child-still-running' }); }
      }
    }
  };
  if (isAlive()) {
    signal(false);
    const until = Date.now() + waitMs;
    while (isAlive() && Date.now() < until) await new Promise((r) => setTimeout(r, 10));
    if (isAlive()) signal(true);
    const killedUntil = Date.now() + 2000;
    while (isAlive() && Date.now() < killedUntil) await new Promise((r) => setTimeout(r, 10));
    if (isAlive()) return false;
  }
  // Never delete a later runner's record.
  if (childRecord(home)?.turnId === child.turnId) try { unlinkSync(recordFile(home)); } catch (e) { if (e.code !== 'ENOENT') throw e; }
  return true;
}
