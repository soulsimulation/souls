#!/usr/bin/env node
// capture.mjs — one take of a world on the old page (#1963; 0.135 P3 on the new engine): the world's own canvas and the
// game's own sound, recorded together, uncut and at real speed.
//
//   node tools/launch-video/capture.mjs --url <local world url> --out <file.mp4> [--seconds 10] [--size 1080x1350]
//        [--fps 60] [--mbps 30] [--hour HH:MM] [--settle 6] [--music on|off] [--headed]
//        [--shot <shot.json> [--speed 1|2|4|8] [--step]] [--follow <soul id>]
//
// --shot:   a planned camera (`souls-shot/1`, apps/web/src/WorldShotTrack.ts). A range over the world's history
//           (fromTick..toTick, take ticks as `#t=` names them) is cued paused on its first frame and played at the
//           world's own speed, and the take lasts exactly the range. A live track (`live: true`, `seconds`) starts its
//           clock with the take. --speed plays a range faster (the page's own ×2, ×4, ×8), and the take is that much shorter.
// --follow: the camera follows that Soul (its id as the page's Souls have it, the new client's `s_…-n`), as a
//           person's Follow does.
// --hour:   the picture's light (`?hour=`); a world on the new engine keeps its own clock.
// --step:   (#6992) a range is played on the page's own clock stepped one output frame at a time (Playwright's clock:
//           the page's requestAnimationFrame, timers and performance.now), and each frame is read from the canvas
//           once it is drawn: every frame of the file is its own moment however slowly the page draws. No sound. The
//           proof default (scene.mjs); a live take (a live track, a cast) records on the wall clock as below.
//
// Unlike the proof recorder (a screencast of the whole page, no sound), this records the WebGL canvas alone
// (canvas.captureStream), so no interface is on screen, with the soundscape's own tap (`__edenSound.tap()`) as the
// audio track of the same MediaRecorder, so picture and sound stay in sync. Real Chrome on the GPU under the shared
// Chrome lease. Frame pacing is measured in the page and written to the sidecar (<out>.json). Local worlds only (fake
// minds); the canvas carries no URL, and name tags and speech bubbles (DOM, not canvas) are not in the picture. Never
// commit the output: write under .local/. `capture()` is the same as a function, for scene.mjs. LV_MIME names the
// recorder's format first (`video/webm;codecs=h264,opus`: the Mac's hardware encoder, which keeps 60 fps where VP9's
// software one drops frames), when the browser has it.
//
// Black frames (#5798): a stream taken from the world's WebGL canvas itself (canvas.captureStream) has about 1 frame
// in 30 all black, with or without a kept drawing buffer (measured on the farm's GPU). So the take records a 2D copy of
// the canvas, made after each frame the page draws, from a page whose WebGL buffer is kept (so the copy never reads a
// cleared one; as the god look page does; viewers are unchanged). The clip's black frames are counted
// (black-frames.mjs): a clip with any is refused. LV_LIT_CHECK=0 copies every frame without first testing that it is
// lit: the test reads the frame back, about 5 ms a frame at 1920x1080, which cost a page with seven walking Souls about
// 10 fps (measured on the farm's GPU); a black frame then still refuses the clip. The sidecar's `slowBySecond` says
// where in the take frames were slow; LV_CPU_PROFILE=<from>,<to> keeps the page's CPU profile for those seconds.
import { spawn, spawnSync } from 'node:child_process';
import { createWriteStream, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setEffects, setMusic } from '../browser/world-controls.mjs';
import { worldArrived } from '../playtest/lib/arrival.mjs';
import { isMain } from '../lib/is-main.mjs';
import { sidecar as describe } from '../recording-meta/meta.mjs';
import { blackFrames } from './black-frames.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** In the take's page before its own scripts: every WebGL context keeps its drawing buffer (#5798). */
const PRESERVE = () => { const orig = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (type, attrs) { if (/webgl/.test(String(type))) attrs = { ...(attrs || {}), preserveDrawingBuffer: true }; return orig.call(this, type, attrs); }; };

/** #6992: a stepped take's page draws its random numbers from one fixed seed (mulberry32), so the same range gives the
 *  same frames twice; the world's own randomness is the world's, already in its history. */
const SEEDED = () => { let a = 0x6992; Math.random = () => { a = (a + 0x6d2b79f5) | 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; };

/** The page's address for a take: `?hour=` for the light, `?track=` for a planned camera (served by the capture),
 *  `?camera-log=1` for the page's log of every drawn frame (apps/web/src/camera/log.ts), and `?sound=1` for a take that
 *  records the game's sound (#8133: the page keeps a dance floor's track silent under automation unless asked). */
export function takeUrl(url, { hour = null, shot = false, cameraLog = false, probe = false, sound = false } = {}) {
  const u = new URL(url);
  // one drawing-buffer pixel per canvas pixel throughout: the page's adaptive resolution would shrink the picture of a
  // busy scene mid-take (the copy then held a smaller frame in one corner)
  if (!u.searchParams.has('dpr')) u.searchParams.set('dpr', '1');
  if (hour) u.searchParams.set('hour', hour);
  if (shot) u.searchParams.set('track', '/__lv/shot.json');
  if (cameraLog) u.searchParams.set('camera-log', '1');
  if (probe) u.searchParams.set('renderStats', '1'); // the page's own GPU counters (RendererDiagnostics.ts), local pages only
  if (sound) u.searchParams.set('sound', '1');
  return u.href;
}

/** LV_PROBE=1: once a second while a take records, the page's JS heap and GPU geometries, textures and programs, logged
 *  as they come so a page that dies mid-take leaves its numbers (#5780). → stop() */
function probeMemory(page, log, cdp) {
  const t0 = Date.now(), s = () => ((Date.now() - t0) / 1000).toFixed(0);
  let answered = Date.now(), paused = false;
  const id = setInterval(() => {
    // a page that has not answered for 5 s: its JS stack, once (CDP pause); none in 10 s means it is stuck outside JS
    if (cdp && !paused && Date.now() - answered > 5000) {
      paused = true; log(`probe ${s()} s: no answer for 5 s; pausing the page for its stack`);
      const none = setTimeout(() => log('probe: no JS stack in 10 s: the page is stuck outside JS (GPU or native code)'), 10_000);
      cdp.once('Debugger.paused', (e) => { clearTimeout(none); log(`probe stack: ${e.callFrames.slice(0, 20).map((f) => `${f.functionName || '(anon)'} ${f.url.split('/').pop()}:${f.location.lineNumber + 1}:${f.location.columnNumber + 1}`).join(' < ')}`); void cdp.send('Debugger.resume').catch(() => {}); });
      void cdp.send('Debugger.pause').catch((e) => log(`probe: pause refused: ${e.message}`));
    }
    void page.evaluate(() => {
      const st = document.querySelector('output[data-renderer-stats]')?.dataset.rendererStats, r = st ? JSON.parse(st) : {};
      return { heapMB: performance.memory ? +(performance.memory.usedJSHeapSize / 2 ** 20).toFixed(1) : null, geometries: r.geometries ?? null, textures: r.textures ?? null, programs: r.programs ?? null };
    }).then((m) => { answered = Date.now(); log(`probe ${s()} s ${JSON.stringify(m)}`); }, (e) => log(`probe ${s()} s: ${String(e.message ?? e).split('\n')[0]}`));
  }, 1000);
  return () => clearInterval(id);
}
/** A take's length: a range's exactly (its ticks at its dt), a live track's its seconds, else the asked seconds. */
export const takeSeconds = (shot, seconds) => (shot && !shot.live ? (shot.toTick - shot.fromTick) * shot.dt : shot?.live ? shot.seconds : seconds);

/** A take's fields for tools/recording-meta (#5779). `meta`: what the caller knows ({kind, recording, world, place, and
 *  camera: more settings}); a range of history gives its take ticks; the wall span is from the recording's start to its
 *  stop. */
export function captureFields({ shot = null, follow = null, speed = 1, hour = null, playedAt = null, endedAt = null, meta = {} }) {
  return { tool: 'launch-video/capture', ...meta, wallTime: { from: playedAt, to: endedAt },
    worldTime: shot && !shot.live ? { from: shot.fromTick, to: shot.toTick, unit: 'tick' } : undefined,
    camera: { mode: shot ? 'shot' : follow ? 'follow' : 'page', move: shot?.move, live: shot ? !!shot.live : undefined, speed: shot && !shot.live ? speed : undefined, hour, ...meta.camera } };
}

/** Replaces the clip's frames `at` (indexes, none of them 0) by the frame before each, in place: the frames are dropped
 *  and the constant rate puts the one before in their place. → ffmpeg's result */
export function holdFrames(out, at, fps = 60, preset = 'slow') {
  const tmp = out.replace(/\.mp4$/, '') + '.held.mp4';
  const r = spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-i', out, '-vf', `select='not(${at.map((i) => `eq(n,${i})`).join('+')})',fps=${fps}`, '-c:v', 'libx264', '-crf', '14', '-preset', preset, '-pix_fmt', 'yuv420p', '-c:a', 'copy', '-movflags', '+faststart', tmp], { encoding: 'utf8' });
  if (r.status === 0) renameSync(tmp, out);
  return r;
}

/** Records one take. `onPlay()` is called as the recording starts (a staged scene's beats run from then). → the sidecar */
/** `remote`: a staged world on a real site (https), as rack-bay/staged.mjs films one; never a live public world. */
export async function capture({ url, out, seconds = 10, size = '1080x1350', fps = 60, mbps = 30, hour = null, settle = 6, music = false, headed = false, shot = null, follow = null, speed = 1, step = false, onReady = null, onPlay = null, until = null, preset = 'slow', remote = false, meta = {}, cameraLog = false, log = () => {} }) {
  if (![1, 2, 4, 8].includes(speed) || (speed > 1 && (!shot || shot.live))) throw Error('--speed: 1, 2, 4 or 8, for a range of history');
  if (step && (!shot || shot.live)) throw Error('--step: a range of history (a shot with fromTick and toTick)');
  if (!url || !(/^https?:\/\/(127\.0\.0\.1|localhost)[:/]/.test(url) || (remote && /^https:\/\//.test(url)))) throw Error('--url must be a local world URL');
  out = resolve(out);
  seconds = takeSeconds(shot, seconds) / speed;
  const [width, height] = size.split('x').map(Number);
  mkdirSync(dirname(out), { recursive: true });
  const chromium = createRequire(resolve(root, 'apps/web/package.json'))('@playwright/test').chromium;
  const { chromeLease } = await import(process.env.CHROME_LEASE_MODULE ?? '../god-skill/lib/chrome-lease.mjs');
  const release = await chromeLease('launch-video');
  const raw = out.replace(/\.mp4$/, '') + '.webm';
  let pacing = null, gpu = null, playedAt = null, endedAt = null; const errors = [];
  try {
    // LV_CHROME_ARGS: more launch words, space-separated (a headless Linux machine's card: tools/playtest/lib/platform.mjs)
    const args = ['--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required', ...(process.env.LV_CHROME_ARGS?.split(' ').filter(Boolean) ?? [])];
    const browser = await chromium.launch({ channel: 'chromium', headless: !headed, args }).catch(() => chromium.launch({ headless: !headed, args }));
    try {
      const page = await (await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 1, serviceWorkers: 'block' })).newPage();
      page.on('pageerror', (e) => errors.push(String(e).slice(0, 300)));
      await page.addInitScript(PRESERVE);
      if (process.env.LV_TAP === '1') await page.addInitScript((await import('./motion-tap.mjs')).MOTION_TAP);
      // #6992: the page's clock is Playwright's from the first script on; it runs as the wall clock until the take pauses it
      if (step) { await page.clock.install(); await page.addInitScript(SEEDED); }
      const probe = process.env.LV_PROBE === '1';
      if (probe) {
        page.on('pageerror', (e) => log(`page error: ${String(e).slice(0, 300)}`));
        page.on('console', (m) => { if (m.type() === 'error' || /webgl|context lost/i.test(m.text())) log(`page console ${m.type()}: ${m.text().slice(0, 300)}`); });
        page.on('crash', () => log('page crashed'));
        browser.on('disconnected', () => log('browser disconnected'));
      }
      const file = createWriteStream(raw); let pending = Promise.resolve();
      // the recorder's chunks come out as the page's own requests, in order, their bytes as they are: turning each into
      // base64 text on the page's thread (as before) held up a frame every chunk, a few each second
      await page.route((u) => u.pathname === '/__lv/chunk', (r) => { const b = r.request().postDataBuffer(); if (b) pending = pending.then(() => new Promise((ok) => file.write(b, ok))); return r.fulfill({ status: 204 }); });
      if (shot) await page.route((u) => u.pathname === '/__lv/shot.json', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(shot) }));
      await page.goto(takeUrl(url, { hour, shot: !!shot, cameraLog, probe, sound: !step }), { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(worldArrived, null, { timeout: 180_000 });
      // a real gesture loads the page's sound (#6854) and unlocks it: a key, not a click on the canvas, which would select
      // whatever Soul stands there and draw its selection ring through the take
      await page.keyboard.press('Shift');
      await page.waitForFunction(() => !!window.__edenSound, null, { timeout: 60_000 });
      // the sound as asked, where the page lets it be set: a page too busy to take the click (a loaded machine) is
      // recorded as it is, not lost
      try { await setEffects(page, true); await setMusic(page, music); } catch (e) { log(`audio left as it is: ${String(e.message ?? e).split('\n')[0]}`); }
      // the top bar takes some of the page: grow the window until the canvas itself is the asked size
      const drawn = await page.evaluate(() => { const c = document.querySelector('canvas[aria-label="Live 3D view of the world"]'); return c ? [c.clientWidth, c.clientHeight] : null; });
      if (drawn && (drawn[0] !== width || drawn[1] !== height)) await page.setViewportSize({ width: width + (width - drawn[0]), height: height + (height - drawn[1]) });
      await sleep(settle * 1000);
      if (follow) {
        await page.waitForFunction((id) => window.__soulsV2?.souls?.has?.(id), follow, { timeout: 60_000 }).catch(() => log(`follow: ${follow} is not among the page's Souls`));
        await page.evaluate((id) => window.dispatchEvent(new CustomEvent('sim:follow-soul', { detail: { soulId: id } })), follow);
        await sleep(1500);
      }
      if (shot) {
        await page.waitForFunction(() => !!window.__soulsShot, null, { timeout: 30_000 });
        if (!(await page.evaluate(() => window.__soulsShot.cue()))) throw Error('the shot\'s range is not in the world\'s history');
        if (!shot.live) await sleep(2500); // the first frame of the range, people drawn, camera on its first pose
        // faster than the world's own speed: the page's own button (K3: ×1, ×2, ×4, ×8), pressed as a viewer presses it
        // the button lives in the time panel (ViewerFrame.tsx), which opens from the time pill and is put away with Escape
        if (speed > 1) await page.locator('button.time-pill').click();
        for (let i = 0; speed > 1 && i < 4 && (await page.locator('button[title="Playback speed"]').textContent()) !== `×${speed}`; i++) await page.locator('button[title="Playback speed"]').click();
        if (speed > 1) { await page.keyboard.press('Escape'); await page.locator('.time-panel').waitFor({ state: 'detached' }); }
      }
      // `onReady`: the page shows the world and the take is about to start; it may name the moment to start it (ms)
      const startAt = await onReady?.();
      if (startAt) await sleep(Math.max(0, startAt - Date.now()));
      gpu = await page.evaluate(() => { const c = document.createElement('canvas').getContext('webgl2'), x = c?.getExtension('WEBGL_debug_renderer_info'); return x ? c.getParameter(x.UNMASKED_RENDERER_WEBGL) : null; });
      playedAt = Date.now(); onPlay?.();
      // `until`: a promise that ends the take early, once what it films is done (a trial's play), `seconds` at most
      until?.then(() => page.evaluate(() => window.__lvStop?.()).catch(() => {}));
      const cdp = probe ? await page.context().newCDPSession(page) : null;
      if (cdp) await cdp.send('Debugger.enable');
      const unprobe = probe ? probeMemory(page, log, cdp) : () => {};
      // LV_CPU_PROFILE=<from>,<to>: the page's CPU profile between those seconds of the take, kept as <out>.cpuprofile
      const profileAt = process.env.LV_CPU_PROFILE?.split(',').map(Number);
      const profiled = profileAt ? (async () => {
        const c = await page.context().newCDPSession(page); await c.send('Profiler.enable'); await c.send('Profiler.setSamplingInterval', { interval: 250 });
        await sleep(profileAt[0] * 1000); await c.send('Profiler.start'); await sleep((profileAt[1] - profileAt[0]) * 1000);
        writeFileSync(`${out}.cpuprofile`, JSON.stringify((await c.send('Profiler.stop')).profile));
      })().catch((e) => log(`cpu profile: ${e.message}`)) : null;
      if (step) pacing = await stepFrames(page, { seconds, fps, out, preset, log });
      else try { pacing = await page.evaluate(async ({ seconds, fps, mbps, want, litEvery }) => {
        const canvas = document.querySelector('canvas[aria-label="Live 3D view of the world"]');
        if (!canvas) throw Error('no world canvas');
        // the recorded picture is a 2D copy of the world's canvas, made after each frame it draws (#5798); a frame the
        // page drew with nothing lit is not copied, so the copy holds the frame before it (counted: `heldBlack`). Only
        // every `litEvery`-th frame is looked at: the look reads pixels back, which waits for the GPU to finish the
        // frame, and on Eden 2026 that wait each frame held the page to ~45 fps (the clip's own check still refuses a
        // black frame between looks)
        const copy = Object.assign(document.createElement('canvas'), { width: canvas.width, height: canvas.height }), copy2d = copy.getContext('2d', { alpha: false });
        const look = Object.assign(document.createElement('canvas'), { width: 16, height: 9 }).getContext('2d', { willReadFrequently: true });
        let heldBlack = 0, nth = 0; const blackAt = [], dts = [];
        // LV_LIT_CHECK=0 skips the test: its read of the frame cost about 5 ms a frame at 1920x1080, which a page busy with a
        // full cast cannot spare; a black frame then reaches the clip, and the clip is refused below (blackFrames)
        const litCheck = !want.noLit;
        const copyFrame = () => { if (!litCheck || nth++ % litEvery) return copy2d.drawImage(canvas, 0, 0); look.drawImage(canvas, 0, 0, 16, 9); const d = look.getImageData(0, 0, 16, 9).data; let lit = 0; for (let i = 0; i < d.length; i += 4) lit = Math.max(lit, d[i], d[i + 1], d[i + 2]); if (lit > 8) copy2d.drawImage(canvas, 0, 0); else { heldBlack++; if (blackAt.length < 40) blackAt.push(dts.length); } };
        copyFrame();
        // each copied frame is pushed to the recorder (`requestFrame`), not sampled at `fps`: a sampler out of step with the
        // page's frames missed some (about 1 in 25 at 60 fps)
        const stream = copy.captureStream(0), pushFrame = () => stream.getVideoTracks()[0]?.requestFrame?.(), sound = window.__edenSound.tap();
        for (const t of sound?.getAudioTracks() ?? []) stream.addTrack(t);
        const mime = [want.mime, 'video/webm;codecs=vp9,opus', 'video/webm;codecs=vp8,opus', 'video/webm'].find((m) => m && MediaRecorder.isTypeSupported(m));
        const rec = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: mbps * 1e6, audioBitsPerSecond: 256_000 });
        const sends = [];
        let chain = Promise.resolve();
        rec.ondataavailable = (e) => { if (e.data.size) { const d = e.data; chain = chain.then(() => fetch('/__lv/chunk', { method: 'POST', body: d })); sends.push(chain); } };
        let last = 0, on = true;
        const tick = (t) => { if (last) dts.push(t - last); last = t; copyFrame(); pushFrame(); if (on) requestAnimationFrame(tick); };
        rec.start(250); requestAnimationFrame(tick); window.__soulsShot?.play(); // a quarter second a chunk
        const t0 = performance.now();
        await new Promise((r) => { setTimeout(r, seconds * 1000); window.__lvStop = r; });
        seconds = Math.min(seconds, (performance.now() - t0) / 1000);
        on = false; const stopped = new Promise((r) => { rec.onstop = r; }); rec.stop(); await stopped;
        for (const s of sends) await s;
        // the slow frames by the second of the take they fell in, to tell a heavy moment from a steady cost
        const slowBySecond = {}; let at = 0; for (const d of dts) { at += d; if (d > 25) slowBySecond[Math.floor(at / 1000)] = (slowBySecond[Math.floor(at / 1000)] ?? 0) + 1; }
        dts.sort((a, b) => a - b); const q = (p) => +dts[Math.min(dts.length - 1, Math.floor(dts.length * p))].toFixed(2);
        return { shotTick: window.__soulsShot?.tick() ?? null, cameraShot: canvas.dataset.cameraShot ?? null, mime, audio: !!sound, canvas: [canvas.width, canvas.height], frames: dts.length, fps: +(dts.length / seconds).toFixed(1), ms: { p50: q(.5), p95: q(.95), p99: q(.99), max: q(1) }, over25ms: dts.filter((d) => d > 25).length, slowBySecond, heldBlack, blackAt };
      }, { seconds, fps, mbps, want: { mime: process.env.LV_MIME ?? null, noLit: process.env.LV_LIT_CHECK === '0' }, litEvery: 30 }); } finally { unprobe(); }
      endedAt = Date.now();
      await profiled;
      // `cameraLog`: every frame the page drew (its tick, the camera, each Soul's place and head on screen), for reshoot.mjs
      if (cameraLog) writeFileSync(`${out}.camera-log.json`, JSON.stringify(await page.evaluate(() => window.__soulsCameraLog?.drain() ?? null)));
      if (process.env.LV_TAP === '1') writeFileSync(`${out}.tap.json`, JSON.stringify(await page.evaluate(() => window.__lvTap ?? null)));
      await pending; await new Promise((r) => file.end(r));
    } finally { await browser.close(); }
  } finally { release(); }

  const ff = step ? { status: 0, stderr: '' } : spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-i', raw, '-r', String(fps), '-c:v', 'libx264', '-crf', '14', '-preset', preset, '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '256k', '-max_muxing_queue_size', '4096', '-movflags', '+faststart', out], { encoding: 'utf8' });
  const probe = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'stream=codec_type,width,height,nb_frames,avg_frame_rate,duration', '-of', 'json', out], { encoding: 'utf8' });
  const vol = spawnSync('ffmpeg', ['-i', out, '-af', 'volumedetect', '-vn', '-f', 'null', '-'], { encoding: 'utf8' }).stderr.match(/(mean|max)_volume: [-\d.]+ dB/g) ?? [];
  let black = ff.status === 0 ? blackFrames(out) : null;
  // LV_LIT_CHECK=0: the few black frames the page's test would have held are held here instead, each replaced by the
  // frame before it (as the test did), and counted; a clip with more than a few, or one that starts black, is refused
  if (black?.black && process.env.LV_LIT_CHECK === '0' && black.black <= 30 && !black.at.includes(0)) {
    const held = holdFrames(out, black.at, fps, preset);
    if (held.status !== 0) throw Error(`ffmpeg (holding black frames): ${held.stderr.slice(0, 300)}`);
    pacing = { ...pacing, heldBlack: (pacing?.heldBlack ?? 0) + black.black, blackAt: [...(pacing?.blackAt ?? []), ...black.at.map((i) => `clip ${i}`)] };
    black = blackFrames(out);
  }
  const sidecar = { size: [width, height], seconds, speed, step, shot: shot ? { move: shot.move, live: !!shot.live, fromTick: shot.fromTick ?? null, toTick: shot.toTick ?? null } : null, follow, fps, hour, music, gpu, pacing, blackFrames: black, volume: vol, streams: JSON.parse(probe.stdout || '{}').streams ?? [], pageErrors: errors, ffmpeg: ff.status === 0 ? 'ok' : ff.stderr.slice(0, 400) };
  writeFileSync(`${out}.json`, JSON.stringify(sidecar, null, 1));
  if (ff.status !== 0) throw Error(`ffmpeg: ${ff.stderr.slice(0, 300)}`);
  if (black.black) throw Error(`${black.black} of ${black.frames} frames are all black (at ${black.at.join(', ')}): the clip is refused (#5798)`);
  describe(out, captureFields({ shot, follow, speed, hour, playedAt, endedAt, meta }), { warn: log });
  return sidecar;
}

/** #6992: the take frame by frame. The page's clock is paused, the range played, and for each output frame the clock is
 *  run on by one frame's time (whole milliseconds, so frames land 16 or 17 ms apart and n frames are n/fps seconds), the
 *  frame the page drew read from its canvas (its drawing buffer is kept: PRESERVE) and piped to ffmpeg. → pacing */
export async function stepFrames(page, { seconds, fps, out, preset = 'slow', log = () => {} }) {
  const n = Math.round(seconds * fps), wall = [];
  const ff = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', String(fps), '-c:v', 'mjpeg', '-i', '-', '-c:v', 'libx264', '-crf', '14', '-preset', preset, '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out], { stdio: ['pipe', 'ignore', 'pipe'] });
  let err = ''; ff.stderr.on('data', (d) => { err += d; });
  const closed = new Promise((r) => ff.on('close', r));
  // ahead of the page's clock, which runs on while the call travels (a busy page answers late): further each time it was
  // already past. The range stays cued until play()
  for (let k = 1; ; k++) {
    try { await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 2000 * k); break; } catch (e) { if (k >= 5 || !/past/.test(e.message)) throw e; }
  }
  await page.evaluate(() => window.__soulsShot.play());
  const ticks = new Set(); let firstTick = null, lastTick = null, ran = 0, nudged = 0;
  for (let i = 0; i < n; i++) {
    const t0 = Date.now(), to = Math.round(((i + 1) * 1000) / fps);
    await page.clock.runFor(Math.max(1, to - ran)); ran = Math.max(to, ran + 1);
    const read = () => page.evaluate(() => { const c = document.querySelector('canvas[aria-label="Live 3D view of the world"]'); return { jpeg: c.toDataURL('image/jpeg', 0.95), tick: window.__soulsShot?.tick() ?? null }; });
    let f = await read();
    // a step whose frame the page had not drawn yet (its animation frame fell just past the step) shows the moment
    // before again: run on a millisecond at a time until it draws the next one (counted: `nudged`)
    for (let k = 0; k < 3 && f.tick !== null && f.tick === lastTick; k++) { await page.clock.runFor(1); ran += 1; nudged++; f = await read(); }
    if (!ff.stdin.write(Buffer.from(f.jpeg.slice(f.jpeg.indexOf(',') + 1), 'base64'))) await new Promise((r) => ff.stdin.once('drain', r));
    ticks.add(f.tick); firstTick ??= f.tick; lastTick = f.tick;
    wall.push(Date.now() - t0);
    if (i % (fps * 10) === 0) log(`step: frame ${i} of ${n}, tick ${f.tick}`);
  }
  ff.stdin.end();
  if ((await closed) !== 0) throw Error(`ffmpeg (stepped frames): ${err.slice(0, 300)}`);
  wall.sort((a, b) => a - b); const q = (p) => wall[Math.min(wall.length - 1, Math.floor(wall.length * p))];
  return { mode: 'step', frames: n, fps, audio: false, firstTick, lastTick, ticksShown: ticks.size, nudged, wallMsPerFrame: { p50: q(0.5), p95: q(0.95), max: q(1) } };
}

if (isMain(import.meta.url)) {
  const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i >= 0 ? process.argv[i + 1] : d; };
  const flag = (k) => process.argv.includes(`--${k}`);
  const sidecar = await capture({ url: arg('url'), out: arg('out', '.local/launch-video/take.mp4'), seconds: Number(arg('seconds', 10)), size: arg('size', '1080x1350'),
    fps: Number(arg('fps', 60)), mbps: Number(arg('mbps', 30)), hour: arg('hour', null), settle: Number(arg('settle', 6)), music: arg('music', 'off') === 'on', headed: flag('headed'),
    shot: arg('shot') ? JSON.parse(readFileSync(resolve(arg('shot')), 'utf8')) : null, follow: arg('follow', null), speed: Number(arg('speed', 1)), step: flag('step') });
  console.log(JSON.stringify(sidecar, null, 1));
}
