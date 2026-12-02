import { execFileSync } from 'node:child_process';
import { cpus, loadavg } from 'node:os';
const totals = () => cpus().reduce((a, c) => ({ idle: a.idle + c.times.idle, all: a.all + Object.values(c.times).reduce((x, y) => x + y, 0) }), { idle: 0, all: 0 });
export function pressureSampler({ ps = execFileSync } = {}) {
  let before = totals(), observer = process.cpuUsage();
  return () => {
    const after = totals(), own = process.cpuUsage(), delta = after.all - before.all;
    // Inspect executable names only, never arguments or environments. Generic
    // runtimes cannot establish whether a test is running: retain that limit.
    const commands = ps('ps', ['-axo', 'comm='], { encoding: 'utf8', timeout: 5000 }).split('\n');
    const builds = commands.filter(s => /(?:^|\/)(?:cargo|rustc|rust-lld|clang|cc1|vite)(?:\s|$)/.test(s)).length;
    const tests = commands.filter(s => /(?:^|\/)(?:vitest|jest|cargo-nextest)(?:\s|$)/.test(s)).length;
    const runtimes = commands.filter(s => /(?:^|\/)(?:node|bun|deno)(?:\s|$)/.test(s)).length;
    const row = { at: Date.now(), load: loadavg(), hostCpuBusyFraction: delta > 0 ? 1 - (after.idle - before.idle) / delta : null,
      observerCpuMicros: own.user + own.system - observer.user - observer.system, competingBuilds: builds, namedTestExecutables: tests, genericRuntimes: runtimes,
      detection: 'Executable names only; generic runtimes may include tests. Quiet agreement is also required.', pressureFree: builds === 0 && tests === 0 };
    before = after; observer = own; return row;
  };
}
