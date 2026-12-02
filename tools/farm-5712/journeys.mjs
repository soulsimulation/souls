// #5712 (work in progress, removed before the pull request is ready): the first-run, Follow and Broadcast journeys on
// old-page.mjs's local stack (the old page on a new-engine world of hello-hamlet; loopback, fake minds, its own folder),
// each a take of .claude/skills/proof/record.mjs: the release's first-day take a (card, arriving, your Souls, the camera
// follows the new Soul) and take b (#soul link, reload), then Broadcast (?broadcast=new) and Follow (view-steps.mjs).
// Writes everything under <out>: stack/ (the stack's folder), stack.log, <take>.log, <take>.mp4|.webm and its sidecar,
// shots/, steps.jsonl, table.json, summary.json. Stops the stack it started, through its own handle, at the end.
//   node tools/farm-5712/journeys.mjs <out>
import { spawn } from 'node:child_process';
import { appendFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
const ROOT = resolve(import.meta.dirname, '../..');
const OUT = resolve(process.argv[2]);
const say = (s) => console.log(`journeys ${new Date().toISOString()}: ${s}`);

const stack = spawn(process.execPath, [join(ROOT, 'tools/playtest/arena/new-engine/old-page.mjs'), '--dir', join(OUT, 'stack')],
  { cwd: ROOT, stdio: ['ignore', 'pipe', 'pipe'] });
stack.stderr.on('data', (d) => appendFileSync(join(OUT, 'stack.log'), d));
const stackEnded = new Promise((ok) => stack.on('exit', (code, signal) => ok({ code, signal })));
const ready = await new Promise((ok, no) => {
  let buf = '';
  const t = setTimeout(() => no(new Error('no ready line in 20 min')), 20 * 60_000);
  stack.stdout.on('data', (d) => {
    appendFileSync(join(OUT, 'stack.log'), d);
    buf += d;
    const page = buf.match(/^ready (\S+)$/m)?.[1], eng = buf.match(/^new engine (\S+)\s+directory (\S+)\s+gateway (\S+)/m);
    if (page && eng) { clearTimeout(t); ok({ page, engine: eng[1], directory: eng[2], gateway: eng[3] }); }
  });
  stackEnded.then(({ code, signal }) => { clearTimeout(t); no(new Error(`the stack ended before ready (${code ?? signal})`)); });
}).catch((e) => { say(e.message); return null; });

const takes = [];
const record = (name, url, steps, env) => new Promise((ok) => {
  say(`take ${name}: ${url}`);
  const p = spawn(process.execPath, [join(ROOT, '.claude/skills/proof/record.mjs'), '--url', url, '--time-of-day', 'keep',
    '--local-storage', 'sim.dev=Tess', '--steps', steps, '--out', join(OUT, `${name}.mp4`), '--viewport', 'desktop', '--max-seconds', '120'],
  { cwd: ROOT, env: { ...process.env, FIRST_DAY_OUT: OUT, ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
  p.stdout.on('data', (d) => appendFileSync(join(OUT, `${name}.log`), d));
  p.stderr.on('data', (d) => appendFileSync(join(OUT, `${name}.log`), d));
  p.on('exit', (code) => { takes.push({ name, code }); say(`take ${name} exit ${code}`); ok(code); });
});

if (ready) {
  say(`ready ${ready.page}`);
  const FIRST = join(ROOT, 'tools/release/first-day/steps.mjs'), VIEW = join(import.meta.dirname, 'view-steps.mjs');
  const base = `${ready.page}?hour=12:00`;
  // old-page.mjs registers the world in the directory under the page's slug (registerCreator), not run.sh's `dev`
  const WORLD = new URL(ready.page).pathname.match(/^\/w\/([^/]+)\//)?.[1] ?? 'dev';
  say(`world ${WORLD}`);
  await record('first-run-a', base, FIRST, { TAKE: 'a', WORLD, DIRECTORY: ready.directory, GATEWAY: ready.gateway, ADVERT: `${ready.engine}views/world.json`, NAME: 'Wren' });
  const soul = existsSync(join(OUT, 'table.json')) ? JSON.parse(readFileSync(join(OUT, 'table.json'), 'utf8')).soul : null;
  say(`soul ${soul ?? 'none'}`);
  if (soul) await record('first-run-b', `${base}#soul/${soul}`, FIRST, { TAKE: 'b', SOUL: soul });
  await record('broadcast', `${base}&broadcast=new`, VIEW, { TAKE: 'broadcast' });
  // 0.153 lane: since #5719 the new camera's Broadcast is the default, so the plain page (no broadcast query) is checked too
  await record('broadcast-plain', base, VIEW, { TAKE: 'broadcast-plain' });
  if (soul) await record('follow', `${base}#soul/${soul}`, VIEW, { TAKE: 'follow', SOUL: soul });
}

say('stopping the stack (SIGTERM to its own process)');
if (stack.exitCode === null && stack.signalCode === null) stack.kill('SIGTERM');
const ended = await Promise.race([stackEnded, new Promise((ok) => setTimeout(() => ok(null), 60_000))]);
say(`stack ${ended ? `ended (${ended.code ?? ended.signal})` : `pid ${stack.pid} still running after 60 s`}`);

const rows = existsSync(join(OUT, 'steps.jsonl')) ? readFileSync(join(OUT, 'steps.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [];
writeFileSync(join(OUT, 'summary.json'), JSON.stringify({ ready, takes, steps: rows }, null, 2));
for (const r of rows) console.log(`${r.pass ? 'PASS' : 'FAIL'} ${r.take ?? 'first-run'} ${r.step}  ${r.what}${r.shot ? `  [${r.shot}]` : ''}`);
console.log(`summary ${join(OUT, 'summary.json')}`);
