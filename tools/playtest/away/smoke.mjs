#!/usr/bin/env node
// Readiness only. Never counted as a measured scene or a director result.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { outputFolder } from './run.mjs';
import { artifacts } from './plumbing.mjs';

export function pinnedFixture(file) {
  const f = JSON.parse(readFileSync(file, 'utf8'));
  if (f.schema !== 'away-fixture/1' || !/^[a-f0-9]{40}$/.test(f.revision ?? '')) throw Error('A fixture with an explicit revision is required.');
  const head = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: f.checkout, encoding: 'utf8' }).trim();
  const dirty = execFileSync('git', ['status', '--porcelain', '--untracked-files=no'], { cwd: f.checkout, encoding: 'utf8' }).trim();
  if (head !== f.revision || dirty) throw Error('Fixture source does not match its pinned clean revision.');
  artifacts(f);
  const sha = file => createHash('sha256').update(readFileSync(file)).digest('hex');
  for (const name of ['worldd', 'gatewayd', 'directoryd', 'testworld', 'assets-check', 'register-world']) if (sha(join(f.bin, name)) !== f.hashes?.[name]) throw Error('An engine artifact differs from the fixture.');
  if (sha(join(f.pkg, 'replica_bg.wasm')) !== f.hashes?.replica) throw Error('Replica artifact differs from the fixture.');
  for (const [name, folder] of [['webIndex', f.web], ['productIndex', f.productWeb]]) if (sha(join(folder, 'index.html')) !== f.hashes?.[name]) throw Error('A built page differs from the fixture.');
  for (const [name, leaf] of [['servedClient', 'eden.mjs'], ['servedSkill', 'skill.md']]) {
    const served = join(dirname(resolve(file)), 'served', leaf);
    if (!existsSync(served) || sha(served) !== f.hashes?.[name]) throw Error('A served client or skill differs from the fixture.');
  }
  return f;
}

export async function smoke({ fixture, out, productPage = false, signal = null } = {}) {
  const f = pinnedFixture(fixture);
  out = outputFolder(out);
  const shared = path => import(pathToFileURL(join(f.checkout, path)).href);
  const [{ startWorld, stopWorld }, { pairSeat }, { streamViewer, closeViewers }] = await Promise.all([
    shared('tools/playtest/arena/new-engine/world.mjs'), shared('tools/playtest/arena/new-engine/seat.mjs'), shared('tools/playtest/observer/new-engine/stream.mjs'),
  ]);
  const checks = [], seats = [], journal = r => appendFileSync(join(out, 'smoke.jsonl'), JSON.stringify(r) + '\n');
  const check = (name, pass, detail) => { const r = { name, status: pass ? 'PASS' : 'FAIL', detail }; checks.push(r); console.log(JSON.stringify(r)); };
  let world, old, browser, viewer;
  try {
    if (productPage) {
      if (!f.browsers || !existsSync(join(f.productWeb, 'index.html')) || !existsSync(join(f.marsWeb, 'modular/humanoid/kit.json'))) throw Error('Pinned product page and camera artifacts are missing.');
      process.env.PLAYWRIGHT_BROWSERS_PATH = f.browsers;
      const { startOldPage } = await shared('tools/playtest/arena/new-engine/old-page.mjs');
      old = await startOldPage({ checkout: f.checkout, bin: f.bin, pkg: f.pkg, marsWeb: f.marsWeb, template: f.template, dir: join(out, 'page'), pinnedArtifacts: true, timeoutMs: 240_000, signal, log: line => journal({ type: 'startup', line }) });
      world = old.world;
    } else world = await startWorld({ checkout: f.checkout, template: f.template, dir: join(out, 'world'), readyMs: 180_000, env: { V2_BIN: f.bin, V2_REPLICA_PKG: f.pkg, V2_WEB: f.web, BRAIN_MODE: 'fake' }, signal });
    journal({ type: 'world', page: old?.page ?? world.page, directory: world.directory, gateway: world.gateway, pid: world.pid });
    viewer = await streamViewer({ world, pkg: f.pkg });
    for (let i = 0; i < 8; i++) {
      signal?.throwIfAborted();
      const s = await pairSeat({ world, dir: join(out, 'seats'), label: `smoke-${i}`, pkg: f.pkg });
      seats.push(s); const joined = await s.join();
      if (!joined.body) throw Error('A test Soul did not join.');
    }
    check('eight public bodies', await viewer.until(v => seats.every(s => v.node(s.info().body)), 30_000), 'Eight isolated test Souls must be visible in the public stream.');
    if (productPage) {
      const { openBrowser } = await shared('tools/playtest/observer/browser.mjs');
      browser = await openBrowser({ serverRoot: f.checkout });
      const videos = join(out, 'film'); mkdirSync(videos, { recursive: true });
      const camera = await browser.openCamera({ base: old.page, name: 'away-smoke', kind: 'wide', record: { dir: videos, start: 'arrival' }, arrivalTimeoutMs: 120_000 });
      await camera.page.screenshot({ path: join(out, 'page-start.png') });
      journal({ type: 'camera-open', state: await camera.state() });
      browser.smokeCamera = camera;
    }
    for (const s of seats) {
      const words = `away readiness ${s.label}`;
      await s.cli('say', words);
      check(`public words ${s.label}`, await viewer.until(v => v.said().some(r => r.speaker === s.info().body && r.words === words), 15_000), 'The matching public body must say its assigned marker.');
    }
    const first = seats[0], from = viewer.node(first.info().body)?.pos;
    const found = await first.cli('find', 'bench');
    journal({ type: 'bench-search', found });
    const target = (found.found ?? []).find(r => !r.kind?.startsWith('souls:body'));
    const moved = target ? await first.cli('act', target.id, '--wait') : null;
    journal({ type: 'walk-answer', moved });
    check('public movement', await viewer.until(v => { const to = v.node(first.info().body)?.pos; return to && from && Math.hypot(to[0] - from[0], to[2] - from[2]) > 500_000; }, 20_000), 'Public-stream body position must change by at least half a metre; receipt alone is insufficient.');
    if (browser) {
      await browser.smokeCamera.page.screenshot({ path: join(out, 'page-end.png') });
      journal({ type: 'camera-close', state: await browser.smokeCamera.state() });
      browser.markComplete();
    }
    if (viewer.errors.length) check('public stream errors', false, 'The public stream reported errors; local diagnostics retained.');
  } catch (error) { check('readiness runtime', false, 'Readiness failed; local diagnostics retained.'); journal({ type: 'error', error: String(error?.stack ?? error) }); }
  finally {
    if (browser) {
      try { const recordings = await browser.close(); journal({ type: 'recordings', recordings }); }
      catch (error) { check('camera cleanup', false, 'Camera close failed; local diagnostics retained.'); journal({ type: 'cleanup-error', error: String(error) }); }
    }
    closeViewers();
    for (const seat of seats) await seat.stop();
    if (old) await old.stop(); else if (world) await stopWorld(world);
  }
  const report = { schema: 'away-smoke/1', revision: f.revision, measured: false, directors: 0, souls: seats.length, productPage, checks, pass: checks.length > 0 && checks.every(c => c.status === 'PASS') };
  writeFileSync(join(out, 'smoke.json'), JSON.stringify(report, null, 2) + '\n');
  return report;
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), opt = key => args[args.indexOf(`--${key}`) + 1];
  if (!args.includes('--fixture') || !args.includes('--out')) throw Error('--fixture and --out are required. This is an unmeasured readiness run.');
  const controller = new AbortController();
  for (const s of ['SIGINT', 'SIGTERM']) process.once(s, () => controller.abort(Error('Readiness cancelled.')));
  smoke({ fixture: opt('fixture'), out: opt('out'), productPage: args.includes('--product-page'), signal: controller.signal }).then(r => { console.log(JSON.stringify(r)); process.exitCode = r.pass ? 0 : 1; }).catch(() => { console.error('Pinned fixture validation failed; no readiness world started.'); process.exitCode = 1; });
}
