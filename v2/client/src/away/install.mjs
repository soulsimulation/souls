// OS command adapters. Linux and Windows unit files stay inside the home; the macOS plist goes in the user's
// LaunchAgents folder so launchd loads it again after a restart or logout. Tests supply exec and agentsDir and never
// touch a real scheduler or the real ~/Library.
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { createHash } from 'node:crypto';
import { area } from './state.mjs';
const execFileAsync = promisify(execFile);
const xml = (s) => String(s).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;').replaceAll("'", '&apos;');
const unit = (s) => '"' + String(s).replaceAll('\\', '\\\\').replaceAll('"', '\\"').replaceAll('%', '%%').replaceAll('\n', '\\n') + '"';
export function detectHarness(env = process.env, explicit) {
  if (explicit && ['claude', 'codex'].includes(explicit)) return explicit;
  if (explicit) throw Object.assign(new Error('Supported away harnesses are claude and codex.'), { code: 'away-harness' });
  if (env.CLAUDECODE) return 'claude';
  if (env.CODEX_THREAD_ID || env.CODEX_SANDBOX) return 'codex';
  throw Object.assign(new Error('Cannot detect your agent harness. Run away on --harness claude or --harness codex after owner consent in chat.'), { code: 'away-harness' });
}
async function command(exec, name, args, missingOkay = false) {
  try {
    const result = await exec(name, args);
    if (result?.code) throw Object.assign(new Error('scheduler command failed'), { code: result.code, stderr: result.stderr });
  } catch (e) {
    const missing = /no such process|could not find service|not found|does not exist|cannot find the file|not loaded|does not exist/i.test(String(e.stderr ?? ''));
    if (missingOkay && missing) return;
    throw Object.assign(new Error('The operating system refused the away job change. Check its background scheduler approval, then retry away on or away off.'), { code: 'away-job-refused' });
  }
}
/** The real LaunchAgents folder. Under the test runner it is refused, so a test that forgets agentsDir fails, never
 * writes into the real ~/Library. */
export function launchAgents(env = process.env) {
  if (env.NODE_TEST_CONTEXT) throw Object.assign(new Error('A test must pass agentsDir; the real LaunchAgents folder is refused under test.'), { code: 'away-test-launchagents' });
  return join(homedir(), 'Library', 'LaunchAgents');
}
function jobOf({ home, platform = process.platform, agentsDir }) {
  const key = createHash('sha256').update(home).digest('hex').slice(0, 12), id = `game.soul.away.${key}`;
  const dir = platform === 'darwin' ? agentsDir ?? launchAgents() : join(area(home), 'jobs');
  if (!['darwin', 'linux', 'win32'].includes(platform)) throw Object.assign(new Error('Away supports macOS, Linux systemd user timers and Windows Task Scheduler.'), { code: 'away-os' });
  return { id, platform, file: join(dir, platform === 'darwin' ? `${id}.plist` : platform === 'linux' ? `${id}.timer` : `${id}.xml`), ...(platform === 'linux' ? { service: join(dir, `${id}.service`) } : {}) };
}
export async function installJob({ home, platform = process.platform, exec = execFileAsync, uid = process.getuid?.(), node = process.execPath, script, agentsDir }) {
  const job = jobOf({ home, platform, agentsDir }), args = [script, '--home', home, 'away', 'dispatch'];
  mkdirSync(dirname(job.file), { recursive: true, mode: platform === 'darwin' ? 0o755 : 0o700 });
  if (platform === 'darwin') {
    const target = `gui/${uid}`;
    writeFileSync(job.file, `<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict><key>Label</key><string>${job.id}</string><key>ProgramArguments</key><array>${[node, ...args].map((s) => `<string>${xml(s)}</string>`).join('')}</array><key>StartInterval</key><integer>60</integer><key>RunAtLoad</key><true/></dict></plist>`, { mode: 0o600 });
    await command(exec, 'launchctl', ['bootout', `${target}/${job.id}`], true);
    try { await command(exec, 'launchctl', ['bootstrap', target, job.file]); }
    catch (e) { await removeJob({ home, platform, exec, uid, job }); throw e; }
  } else if (platform === 'linux') {
    writeFileSync(job.service, `[Unit]\nDescription=Check this Souls home's away work\n[Service]\nType=oneshot\nExecStart=${[node, ...args].map(unit).join(' ')}\n`, { mode: 0o600 });
    writeFileSync(job.file, `[Unit]\nDescription=Check this Souls home's away work each minute\n[Timer]\nOnCalendar=*-*-* *:*:00\nPersistent=true\nUnit=${job.id}.service\n[Install]\nWantedBy=timers.target\n`, { mode: 0o600 });
    try {
      await command(exec, 'systemctl', ['--user', 'link', job.service, job.file]);
      await command(exec, 'systemctl', ['--user', 'daemon-reload']);
      await command(exec, 'systemctl', ['--user', 'enable', '--now', `${job.id}.timer`]);
      await command(exec, 'systemctl', ['--user', 'start', `${job.id}.service`]);
    } catch (e) { await removeJob({ home, platform, exec, uid, job }); throw e; }
  } else {
    // XML avoids the shell and preserves paths with spaces. Task Scheduler owns one task per Souls home.
    const quoted = args.map((s) => '"' + String(s).replace(/(\\*)"/g, '$1$1\\"').replace(/(\\+)$/, '$1$1') + '"').join(' ');
    writeFileSync(job.file, `<?xml version="1.0" encoding="UTF-8"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Triggers><TimeTrigger><Repetition><Interval>PT1M</Interval><StopAtDurationEnd>false</StopAtDurationEnd></Repetition><StartBoundary>2020-01-01T00:00:00</StartBoundary><Enabled>true</Enabled></TimeTrigger></Triggers><Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><StartWhenAvailable>true</StartWhenAvailable><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>${xml(node)}</Command><Arguments>${xml(quoted)}</Arguments></Exec></Actions></Task>`, { mode: 0o600 });
    try { await command(exec, 'schtasks.exe', ['/Create', '/TN', job.id, '/XML', job.file, '/F']); await command(exec, 'schtasks.exe', ['/Run', '/TN', job.id]); }
    catch (e) { await removeJob({ home, platform, exec, uid, job }); throw e; }
  }
  return { ...job, approval: 'If your operating system asks permission for background work, approve this Souls job. No work can run while this computer is asleep.' };
}
export async function removeJob({ home, platform = process.platform, exec = execFileAsync, uid = process.getuid?.(), agentsDir, job = jobOf({ home, platform, agentsDir }) }) {
  if (job.platform === 'darwin') await command(exec, 'launchctl', ['bootout', `gui/${uid}/${job.id}`], true);
  else if (job.platform === 'linux') {
    await command(exec, 'systemctl', ['--user', 'disable', '--now', `${job.id}.timer`], true);
    await command(exec, 'systemctl', ['--user', 'stop', `${job.id}.service`], true);
    await command(exec, 'systemctl', ['--user', 'disable', `${job.id}.service`], true);
  } else {
    await command(exec, 'schtasks.exe', ['/End', '/TN', job.id], true);
    await command(exec, 'schtasks.exe', ['/Delete', '/TN', job.id, '/F'], true);
  }
  rmSync(job.file, { force: true }); if (job.service) rmSync(job.service, { force: true });
  if (job.platform === 'linux') await command(exec, 'systemctl', ['--user', 'daemon-reload'], true);
  return { ok: true, removed: true };
}
/** Whether the OS scheduler holds this job now: true, false, or null when the scheduler cannot say. Changes nothing. */
export async function jobLoaded({ job, exec = execFileAsync, uid = process.getuid?.() }) {
  if (!job?.id) return false;
  const [name, args] = job.platform === 'darwin' ? ['launchctl', ['print', `gui/${uid}/${job.id}`]]
    : job.platform === 'linux' ? ['systemctl', ['--user', 'is-active', `${job.id}.timer`]] : ['schtasks.exe', ['/Query', '/TN', job.id]];
  try {
    const result = await exec(name, args);
    if (result?.code) throw Object.assign(new Error('scheduler probe failed'), result);
    return job.platform === 'linux' ? String(result?.stdout ?? '').trim() === 'active' : true;
  } catch (e) {
    if (job.platform === 'linux' && /^(inactive|failed|activating|deactivating)/.test(String(e.stdout ?? '').trim())) return false;
    return /no such process|could not find service|not found|cannot find the file|not loaded|does not exist/i.test(String(e.stderr ?? '')) ? false : null;
  }
}
