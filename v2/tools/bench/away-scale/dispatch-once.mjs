// #5888: one away dispatch, as the OS job's launcher runs it (`away dispatch` of the served client), in a process of its
// own; prints one JSON line: the dispatcher's answer, its wall time, its peak memory and its CPU time.
//   node dispatch-once.mjs <home> <client souls.mjs>
// The dispatcher is that same client's (its src/away/away.mjs beside src/cli/souls.mjs; #7364), so nothing else loads.
import { pathToFileURL } from 'node:url';

const [home, script] = process.argv.slice(2), t0 = performance.now();
const { awayCommand } = await import(new URL('../away/away.mjs', pathToFileURL(script)).href);
let result;
try { result = await awayCommand(['dispatch'], { home, script, env: process.env }); }
catch (e) { result = { ok: false, code: e.code ?? 'dispatch-threw', say: String(e.message ?? e).slice(0, 300) }; }
const u = process.resourceUsage();
console.log(JSON.stringify({ result, ms: Math.round(performance.now() - t0), maxRssKb: u.maxRSS, cpuMs: Math.round((u.userCPUTime + u.systemCPUTime) / 1000) }));
