#!/usr/bin/env node
// Observation only. This never invokes an owner agent or sends a Soul action.
import { appendFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';
import { pinnedFixture } from './smoke.mjs';
import { outputFolder } from './run.mjs';
import { pressureSampler } from './pressure.mjs';
import { speechCursor } from './multi.mjs';
export const evidenceLine = row => JSON.stringify(row, (_key, value) => typeof value === 'bigint' ? value.toString() : value) + '\n';
export const publicPose = node => Object.fromEntries(['id', 'kind', 'parent', 'slot', 'pos', 'rot', 'at', 'soul', 'name'].filter(k => node[k] !== undefined).map(k => [k, node[k]]));

export async function observe({ session, quietWindow = false, unmeasured = false, signal }) {
  if (!quietWindow && !unmeasured) throw Error('Confirm the quiet window, or explicitly choose unmeasured inspection.');
  const out = outputFolder(join(resolve(session, '..'), unmeasured ? 'readiness-camera' : 'measured')), s = JSON.parse(readFileSync(session)), f = pinnedFixture(s.artifactManifest);
  const shared = p => import(pathToFileURL(join(f.checkout, p)).href);
  const [{ openBrowser }, { streamViewer, closeViewers }] = await Promise.all([shared('tools/playtest/observer/browser.mjs'), shared('tools/playtest/observer/new-engine/stream.mjs')]);
  process.env.PLAYWRIGHT_BROWSERS_PATH = f.browsers;
  const write = row => appendFileSync(join(out, 'observations.jsonl'), evidenceLine(row), { mode: 0o600 });
  let browser, viewer, camera, startedAt, pressureFree = true, failure = null;
  const samplePressure = pressureSampler();
  const speech = s.multi ? speechCursor() : null;
  const captureSpeech = () => { if (speech) for (const row of speech.take(viewer.said())) write({ type: 'public-utterance', observedAt: Date.now(), ...row }); };
  try {
    viewer = await streamViewer({ world: s.world, pkg: f.pkg });
    browser = await openBrowser({ serverRoot: f.checkout });
    camera = await browser.openCamera({ base: s.page, name: s.scene, kind: 'wide', record: { dir: join(out, 'film'), start: 'arrival' }, arrivalTimeoutMs: 120_000 });
    await camera.page.screenshot({ path: join(out, 'page-start.png') });
    startedAt = Date.now();
    writeFileSync(join(out, 'film-ready.json'), JSON.stringify({ startedAt, measured: quietWindow && !unmeasured, camera: await camera.state() }), { mode: 0o600 });
    console.log('FILM READY uncut real speed; public-stream observer active.');
    const lineage = id => { const rows = [], seen = new Set(); let n = viewer.node(id); while (n && !seen.has(n.id)) { rows.push(publicPose(n)); seen.add(n.id); n = n.parent ? viewer.node(n.parent) : null; } return rows; };
    let nextPressure = 0;
    const deadline = startedAt + 2 * 3600_000;
    while (!existsSync(join(out, 'stop-film')) && Date.now() < deadline) {
      signal?.throwIfAborted();
      const at = Date.now();
      write({ type: 'public-stream', at, played: viewer.played, parts: viewer.parts, errors: viewer.errors.length, target: lineage(s.seats[0].body), dinner: lineage(s.bindings.dinner), hall: lineage(s.bindings.hall) });
      if (s.multi) {
        captureSpeech();
        write({ type: 'directed-public-bodies', at, owners: s.multi.owners.map(owner => ({ ownerIndex: owner.index, souls: owner.souls.map(soul => ({ ...soul, lineage: lineage(soul.body) })) })) });
      }
      if (at >= nextPressure) { const p = samplePressure(); pressureFree &&= p.pressureFree; write({ type: 'pressure', ...p }); nextPressure = at + 5000; }
      await new Promise(ok => setTimeout(ok, 1000));
    }
    await camera.page.screenshot({ path: join(out, 'page-end.png') });
    captureSpeech();
    write({ type: 'public-speech', at: Date.now(), words: viewer.said() });
    browser.markComplete();
  } catch (e) { failure = String(e.stack); writeFileSync(join(out, 'error.log'), failure, { mode: 0o600 }); throw e; }
  finally {
    if (browser) await browser.close();
    closeViewers();
    writeFileSync(join(out, 'observer-result.json'), JSON.stringify({ startedAt: startedAt ?? null, endedAt: Date.now(), measured: quietWindow && !unmeasured && !failure && pressureFree, pressureFree, failed: !!failure, streamErrors: viewer?.errors.length ?? null, scores: 'UNKNOWN until evidence is checked' }), { mode: 0o600 });
  }
}
if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), k = args.indexOf('--session');
  if (k < 0 || !args[k + 1]) throw Error('--session is required.');
  const controller = new AbortController();
  for (const s of ['SIGINT', 'SIGTERM']) process.once(s, () => controller.abort(Error('Observer cancelled.')));
  observe({ session: resolve(args[k + 1]), quietWindow: args.includes('--quiet-window'), unmeasured: args.includes('--unmeasured'), signal: controller.signal }).catch(() => { console.error('Observer failed; no score granted.'); process.exitCode = 1; });
}
