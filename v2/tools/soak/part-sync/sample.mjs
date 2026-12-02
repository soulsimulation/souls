// The stream-part-sync measurement's sampler (2 Dec 2026; not for merge): a JSON line every 5 s to <run>/samples.jsonl.
//
//   node tools/soak/part-sync/sample.mjs <run folder> <worldd pid>
//
// Each line: the world's threads' CPU ticks by name (/proc/<pid>/task/*/stat, utime + stime; the stream's
// `public-stream`, the part writer's `stream-files`, all threads summed), health.json's stream fields
// (stream_behind_ms, stream_files, stream_io, stream_queue) and tick counters (ticks.count, over_budget), the stream's
// profile lines printed since the last sample (`public-stream profile:` in worldd.log), the 1-minute load average,
// and once a minute the farm's job list by lane name. Ends with its process (SIGTERM from measure.sh).
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const [dir, pid] = process.argv.slice(2);
const out = path.join(dir, 'samples.jsonl');
const log = path.join(dir, 'worldd.log');
const read = (f) => { try { return fs.readFileSync(f, 'utf8'); } catch { return null; } };
let logAt = 0, n = 0;
const threads = () => {
  const o = { all: 0 };
  let tasks = [];
  try { tasks = fs.readdirSync(`/proc/${pid}/task`); } catch { return null; }
  for (const t of tasks) {
    const s = read(`/proc/${pid}/task/${t}/stat`);
    if (!s) continue;
    const name = s.slice(s.indexOf('(') + 1, s.lastIndexOf(')'));
    const f = s.slice(s.lastIndexOf(')') + 2).split(' ');
    const ticks = Number(f[11]) + Number(f[12]);
    o.all += ticks;
    o[name] = (o[name] ?? 0) + ticks;
  }
  return o;
};
const profile = () => {
  let size = 0;
  try { size = fs.statSync(log).size; } catch { return []; }
  if (size <= logAt) return [];
  const fd = fs.openSync(log, 'r');
  const b = Buffer.alloc(size - logAt);
  fs.readSync(fd, b, 0, b.length, logAt);
  fs.closeSync(fd);
  const text = b.toString('utf8');
  const end = text.lastIndexOf('\n') + 1;
  logAt += Buffer.byteLength(text.slice(0, end));
  return text.slice(0, end).split('\n').filter((l) => l.startsWith('public-stream profile: ')).map((l) => {
    const m = l.match(/wall ([\d.]+)s cpu ([\d.]+)s staged (\d+)ms records (\d+) parts (\d+)/);
    return m ? { wall: +m[1], cpu: +m[2], staged: +m[3], records: +m[4], parts: +m[5] } : { raw: l.slice(0, 200) };
  });
};
const farm = () => {
  try {
    return execFileSync('bash', ['-c', 'ps -eo args | grep "^bash bin/farm-exec " | cut -d" " -f3 | sort | uniq -c'], { encoding: 'utf8' }).trim();
  } catch { return null; }
};
const tick = () => {
  let h = null;
  try { h = JSON.parse(read(path.join(dir, 'w', 'health.json'))); } catch {}
  const line = {
    t: Date.now(),
    threads: threads(),
    behindMs: h?.stream_behind_ms ?? null,
    files: h?.stream_files ?? null,
    io: h?.stream_io ?? null,
    queue: h?.stream_queue ?? null,
    ticks: h?.ticks?.count ?? null,
    overBudget: h?.over_budget ?? null,
    stream: h?.stream ?? null,
    profile: profile(),
    load: Number((read('/proc/loadavg') ?? '').split(' ')[0]),
  };
  if (n % 12 === 0) line.farm = farm();
  n += 1;
  fs.appendFileSync(out, JSON.stringify(line) + '\n');
};
tick();
setInterval(tick, 5000);
