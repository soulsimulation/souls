// Test farm filming for #5820 (job branch only, removed before ready). The same 70 s three-Soul scene as #5807's take
// (pip, verdelis, monster), filmed with capture.mjs as it is. In the take's page, before its own scripts, a probe:
//   - counts, for the world's canvas, every WebGL draw, clear, blit and invalidate on the canvas's own framebuffer and
//     every change of the canvas's size, inside and outside animation frames;
//   - after each frame (a message posted from a frame callback runs once the frame is done), reads the canvas at 16x9,
//     as the take does; a frame with nothing lit is logged with the last 4 frames' records;
//   - every 3 s, each drawn body's lowest and highest point and its root (three's devtools hook gives the scenes).
// Writes <out>/<name>/diag.jsonl and bodies.jsonl beside the take; prints the take's summary.
//   node tools/launch-video/farm-5820-film.mjs <out> <bodies catalogue> <name> [seconds]
import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { stage } from './scene.mjs';

const [out, bodies, name = 'take', secondsArg = '70'] = process.argv.slice(2);
const seconds = Number(secondsArg);
const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const dir = join(out, name);
mkdirSync(dir, { recursive: true });
const diagFile = join(dir, 'diag.jsonl'), bodyFile = join(dir, 'bodies.jsonl');

const PROBE = (opt = {}) => {
  const T0 = performance.now();
  const S = new WeakMap(), CS = new WeakMap();
  let inRaf = 0;
  const fresh = () => ({ drawFB0: 0, drawRT: 0, outDraw: 0, clears: [], blitFB0: 0, invFB0: 0, sizes: [], r3: [] });
  let lg = null, ls = null;
  const st = (gl) => {
    if (gl === lg) return ls;
    let s = S.get(gl);
    if (!s) { s = { gl, fb: null, cc: [0, 0, 0, 0], scissor: false, f: fresh() }; S.set(gl, s); if (gl.canvas) CS.set(gl.canvas, s); }
    lg = gl; ls = s; return s;
  };
  // D5820_NOAA=1: every WebGL canvas without its own multisampling (the look pass multisamples its own target);
  // D5820_AA=1: every WebGL canvas with it, as the page made the world's canvas before #5820 (the control arm)
  if (opt.noaa || opt.aa) { const gc = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (type, attrs) { if (/webgl/.test(String(type))) attrs = { ...(attrs || {}), antialias: !opt.noaa }; return gc.call(this, type, attrs); }; }
  const ORAF = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (cb) => ORAF((t) => { inRaf++; try { return cb(t); } finally { inRaf--; } });
  const draw = (s) => { if (s.fb === null) { s.f.drawFB0++; if (!inRaf) s.f.outDraw++; } else s.f.drawRT++; };
  for (const P of [WebGLRenderingContext.prototype, WebGL2RenderingContext.prototype]) {
    const o = {};
    for (const k of ['drawArrays', 'drawElements', 'drawArraysInstanced', 'drawElementsInstanced', 'drawRangeElements', 'clear', 'clearColor', 'bindFramebuffer', 'blitFramebuffer', 'invalidateFramebuffer', 'enable', 'disable']) o[k] = P[k];
    P.drawArrays = function (a, b, c) { draw(st(this)); return o.drawArrays.call(this, a, b, c); };
    P.drawElements = function (a, b, c, d) { draw(st(this)); return o.drawElements.call(this, a, b, c, d); };
    if (o.drawArraysInstanced) P.drawArraysInstanced = function (a, b, c, d) { draw(st(this)); return o.drawArraysInstanced.call(this, a, b, c, d); };
    if (o.drawElementsInstanced) P.drawElementsInstanced = function (a, b, c, d, e) { draw(st(this)); return o.drawElementsInstanced.call(this, a, b, c, d, e); };
    if (o.drawRangeElements) P.drawRangeElements = function (a, b, c, d, e, f) { draw(st(this)); return o.drawRangeElements.call(this, a, b, c, d, e, f); };
    P.clear = function (m) { const s = st(this); if (s.fb === null && s.f.clears.length < 8) s.f.clears.push({ m, cc: s.cc.map((x) => +x.toFixed(3)), scissor: s.scissor, raf: !!inRaf, t: +(performance.now() - T0).toFixed(1) }); return o.clear.call(this, m); };
    P.clearColor = function (r, g, b, a) { st(this).cc = [r, g, b, a]; return o.clearColor.call(this, r, g, b, a); };
    P.bindFramebuffer = function (target, fb) { if (target === 0x8D40 || target === 0x8CA9) st(this).fb = fb; return o.bindFramebuffer.call(this, target, fb); };
    if (o.blitFramebuffer) P.blitFramebuffer = function (a, b, c, d, e, f, g, h, i, j) { const s = st(this); if (s.fb === null) s.f.blitFB0++; return o.blitFramebuffer.call(this, a, b, c, d, e, f, g, h, i, j); };
    if (o.invalidateFramebuffer) P.invalidateFramebuffer = function (a, b) { const s = st(this); if (s.fb === null) s.f.invFB0++; return o.invalidateFramebuffer.call(this, a, b); };
    const getExtension = P.getExtension;
    P.getExtension = function (n) {
      const x = getExtension.call(this, n), gl = this;
      if (x && n === 'WEBGL_multi_draw' && !x.__d5820) { x.__d5820 = true; for (const k of Object.keys(Object.getPrototypeOf(x))) if (typeof x[k] === 'function' && k.startsWith('multiDraw')) { const f = x[k]; x[k] = function (...a) { draw(st(gl)); return f.apply(this, a); }; } }
      return x;
    };
    P.enable = function (c) { if (c === 0x0C11) st(this).scissor = true; return o.enable.call(this, c); };
    P.disable = function (c) { if (c === 0x0C11) st(this).scissor = false; return o.disable.call(this, c); };
  }
  for (const k of ['width', 'height']) {
    const d = Object.getOwnPropertyDescriptor(HTMLCanvasElement.prototype, k);
    Object.defineProperty(HTMLCanvasElement.prototype, k, { ...d, set(v) { const s = CS.get(this); if (s && s.f.sizes.length < 8) s.f.sizes.push([k, this[k], v, !!inRaf, +(performance.now() - T0).toFixed(1)]); d.set.call(this, v); } });
  }
  const scenes = (window.__d5820scenes = []);
  const dt = new EventTarget();
  // each renderer.render call on the world canvas: its target, camera and scene (three's devtools hook gives the renderers)
  const fin = (m) => { for (const v of m.elements) if (!Number.isFinite(v)) return false; return true; };
  const R3 = (window.__d5820r3 = { frame: [], r: null });
  const hook = (r) => {
    const render = r.render;
    r.render = function (scene, camera) {
      const s = CS.get(r.domElement), rt = r.getRenderTarget();
      if (s && !rt && scene?.isScene) R3.last = { r, scene, camera };
      if (s && s.f.r3.length < 12) {
        s.f.r3.push({ rt: rt ? rt.width + 'x' + rt.height + ':' + rt.samples : 'canvas', cam: camera?.type, fin: !!camera && fin(camera.projectionMatrix) && fin(camera.matrixWorldInverse) && fin(camera.projectionMatrixInverse), near: camera?.near, far: camera?.far, aspect: camera?.aspect && +camera.aspect.toFixed(3), scene: scene?.isScene ? scene.children.length : null, bg: scene?.background ? (scene.background.isColor ? 'color' : 'tex') : null, vis: scene?.visible });
        if (rt && s.f.r3.length <= 4) { R3.r = r; if (!R3.frame.includes(rt)) R3.frame.push(rt); }
      }
      const res = render.call(this, scene, camera);
      // D5820_AFTER=1: the canvas read at 9 points straight after each draw into it, in the same task (a GPU wait per frame)
      if (opt.after && s && !rt) { const gl = s.gl, px = new Uint8Array(4), pb = gl.getParameter(0x88ED); if (pb) gl.bindBuffer(0x88EB, null); let lit = 0; for (let j = 1; j <= 3; j++) for (let i = 1; i <= 3; i++) { gl.readPixels(Math.floor(i * gl.drawingBufferWidth / 4), Math.floor(j * gl.drawingBufferHeight / 4), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); lit = Math.max(lit, px[0], px[1], px[2]); } if (pb) gl.bindBuffer(0x88EB, pb); s.f.after = lit; }
      return res;
    };
  };
  dt.addEventListener('observe', (e) => { if (e.detail?.isScene) scenes.push(new WeakRef(e.detail)); if (e.detail?.isWebGLRenderer) hook(e.detail); });
  window.__THREE_DEVTOOLS__ = dt;
  addEventListener('webglcontextlost', () => console.log('[d5820] lost ' + (performance.now() - T0).toFixed(0)), true);
  addEventListener('webglcontextrestored', () => console.log('[d5820] restored ' + (performance.now() - T0).toFixed(0)), true);
  const look = document.createElement('canvas'); look.width = 16; look.height = 9;
  const lc = look.getContext('2d', { willReadFrequently: true });
  // the canvas's own drawing buffer, read through WebGL at the same 16x9 points (the take's buffer is kept): lit there
  // but black through drawImage means the copy, not the page's drawing, was black
  const glLit = (gl) => {
    try {
      const rf = gl.getParameter(0x8CAA), pb = gl.getParameter(0x88ED), px = new Uint8Array(4), W = gl.drawingBufferWidth, H = gl.drawingBufferHeight;
      gl.bindFramebuffer(0x8CA8, null); if (pb) gl.bindBuffer(0x88EB, null);
      let lit = 0;
      for (let j = 0; j < 9; j++) for (let i = 0; i < 16; i++) { gl.readPixels(Math.floor((i + 0.5) * W / 16), Math.floor((j + 0.5) * H / 9), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); lit = Math.max(lit, px[0], px[1], px[2]); }
      gl.bindFramebuffer(0x8CA8, rf); if (pb) gl.bindBuffer(0x88EB, pb);
      return lit;
    } catch (e) { return String(e).slice(0, 80); }
  };
  // the look pass's own targets (the scene's colour, the occlusion, its blur), read at 16x9 points
  const rtLit = (targets) => targets.map((t) => { try { const px = new Uint8Array(4); let lit = 0; for (let j = 0; j < 9; j++) for (let i = 0; i < 16; i++) { R3.r.readRenderTargetPixels(t, Math.floor((i + 0.5) * t.width / 16), Math.floor((j + 0.5) * t.height / 9), 1, 1, px); lit = Math.max(lit, px[0], px[1], px[2]); } return t.width + 'x' + t.height + ':' + t.samples + '=' + lit; } catch (e) { return String(e).slice(0, 60); } });
  const lit2d = (c) => { lc.drawImage(c, 0, 0, 16, 9); const d = lc.getImageData(0, 0, 16, 9).data; let lit = 0; for (let i = 0; i < d.length; i += 4) lit = Math.max(lit, d[i], d[i + 1], d[i + 2]); return lit; };
  const labels = () => { const out = []; for (const ref of scenes) { const sc = ref.deref(); if (sc) sc.traverse((o) => { if (o.isCSS2DObject && o.visible && o.element?.textContent) { o.updateWorldMatrix(true, false); const e = o.matrixWorld.elements; out.push({ text: (o.element?.textContent ?? '').slice(0, 24), p: [+e[12].toFixed(3), +e[13].toFixed(3), +e[14].toFixed(3)] }); } }); } return out; };
  window.__d5820labels = labels;
  // on a black frame: the GL state the composite left (it is the last draw of the frame), its texture units against the
  // textures it should sample, then the composite drawn again as it is, and again after three's state is reset
  const glState = (gl) => {
    try {
      const P = (p) => { const v = gl.getParameter(p); return v && typeof v === 'object' && 'length' in v ? Array.from(v) : (typeof v === 'object' && v !== null ? true : v); };
      const out = { err: gl.getError(), lost: gl.isContextLost(), vp: P(gl.VIEWPORT), blend: P(gl.BLEND), cull: P(gl.CULL_FACE), front: P(gl.FRONT_FACE), cullMode: P(gl.CULL_FACE_MODE), mask: P(gl.COLOR_WRITEMASK), depth: P(gl.DEPTH_TEST), stencil: P(gl.STENCIL_TEST), scissor: P(gl.SCISSOR_TEST), discard: P(gl.RASTERIZER_DISCARD), fb: P(gl.FRAMEBUFFER_BINDING), drawBuf: P(gl.DRAW_BUFFER0), vao: P(gl.VERTEX_ARRAY_BINDING), prog: P(gl.CURRENT_PROGRAM) };
      const L = R3.last, R = L?.r, mat = L?.scene?.children?.[0]?.material, prog = gl.getParameter(gl.CURRENT_PROGRAM);
      const want = (t) => (R && t ? R.properties.get(t).__webglTexture : null);
      const tex = { tColor: want(mat?.uniforms?.tColor?.value), tAo: want(mat?.uniforms?.tAo?.value) };
      const at = (name) => { try { const loc = prog && gl.getUniformLocation(prog, name); return loc ? gl.getUniform(prog, loc) : 'none'; } catch (e) { return 'e'; } };
      out.uniforms = { tColor: at('tColor'), tAo: at('tAo'), uStrength: at('uStrength'), uDebug: at('uDebug') };
      out.matIsComposite = !!mat?.uniforms?.tColor;
      const active = gl.getParameter(gl.ACTIVE_TEXTURE);
      out.units = [];
      for (let u = 0; u < 4; u++) { gl.activeTexture(gl.TEXTURE0 + u); const b = gl.getParameter(gl.TEXTURE_BINDING_2D); out.units.push({ u, is: b === tex.tColor ? 'tColor' : b === tex.tAo ? 'tAo' : b ? 'other' : 'none', sampler: !!gl.getParameter(gl.SAMPLER_BINDING) }); }
      gl.activeTexture(active);
      if (R && L) {
        const prev = R.getRenderTarget();
        R.setRenderTarget(null); R.render(L.scene, L.camera); out.replayLit = glLit(gl); out.replayErr = gl.getError();
        R.resetState(); R.setRenderTarget(null); R.render(L.scene, L.camera); out.resetLit = glLit(gl);
        R.setRenderTarget(prev);
      }
      return out;
    } catch (e) { return { error: String(e).slice(0, 120) }; }
  };
  let main = null, frames = 0, black = 0, noDraw = 0, last = 0, controls = 0;
  const hist = [], dts = [];
  const mc = new MessageChannel();
  mc.port1.onmessage = () => {
    main ??= document.querySelector('canvas[aria-label="Live 3D view of the world"]');
    const s = main && CS.get(main);
    if (!s) return;
    const f = s.f; s.f = fresh();
    const rts = R3.frame; R3.frame = [];
    if (!window.__lvStop) return; // only while the take records
    const now = performance.now();
    if (last) dts.push(now - last);
    last = now; frames++;
    const lit = lit2d(main);
    if (!f.drawFB0 && !f.blitFB0) noDraw++;
    const rec = { t: +(now - T0).toFixed(1), lit, ...f, w: main.width, h: main.height };
    hist.push(rec); if (hist.length > 4) hist.shift();
    if (lit <= 8 && black < 6) console.log('[d5820] state ' + JSON.stringify({ n: black + 1, ...glState(s.gl) }));
    if (lit <= 8) { black++; const gl = glLit(s.gl), again = lit2d(main); console.log('[d5820] black ' + JSON.stringify({ n: black, frames, glLit: gl, drawImageAgain: again, targets: rtLit(rts), r3: f.r3, dpr: window.__soulsAdaptive?.pixelRatio ?? null, adaptiveLog: window.__soulsAdaptive?.log?.slice(-3) ?? null, vis: document.visibilityState, hist })); }
    else if (frames % 300 === 0 && controls++ < 12) console.log('[d5820] control ' + JSON.stringify({ t: rec.t, lit, glLit: glLit(s.gl), targets: rtLit(rts), r3: f.r3 }));
  };
  const loop = () => { mc.port2.postMessage(0); ORAF(loop); };
  ORAF(loop);
  window.__d5820sum = () => { const s = [...dts].sort((a, b) => a - b), q = (p) => s.length ? +s[Math.min(s.length - 1, Math.floor(s.length * p))].toFixed(2) : null; return { aa: (main && CS.get(main)?.gl.getContextAttributes()?.antialias) ?? null, frames, black, noDraw, ms: { p50: q(0.5), p95: q(0.95), p99: q(0.99) } }; };
  setInterval(() => { if (window.__lvStop) console.log('[d5820] sum ' + JSON.stringify({ t: +(performance.now() - T0).toFixed(0), ...window.__d5820sum() })); }, 10_000);
};

/** Each body in the page's scenes: model, its lowest and highest drawn point, its root's place (world metres). */
const BODIES = () => {
  const out = [];
  const corner = (e, x, y, z) => e[1] * x + e[5] * y + e[9] * z + e[13];
  for (const ref of window.__d5820scenes ?? []) {
    const sc = ref.deref(); if (!sc) continue;
    sc.traverse((o) => {
      const model = o.userData?.bodyModel; if (!model) return;
      o.updateWorldMatrix(true, true);
      let lo = Infinity, hi = -Infinity, meshes = 0, shown = true;
      for (let p = o; p; p = p.parent) if (!p.visible) shown = false;
      o.traverse((m) => {
        if (!m.isMesh) return;
        let bb = null;
        if (m.isSkinnedMesh) { m.computeBoundingBox(); bb = m.boundingBox; } else { if (!m.geometry.boundingBox) m.geometry.computeBoundingBox(); bb = m.geometry.boundingBox; }
        if (!bb) return; meshes++;
        const e = m.matrixWorld.elements;
        for (const x of [bb.min.x, bb.max.x]) for (const y of [bb.min.y, bb.max.y]) for (const z of [bb.min.z, bb.max.z]) { const wy = corner(e, x, y, z); lo = Math.min(lo, wy); hi = Math.max(hi, wy); }
      });
      const r = o.matrixWorld.elements;
      out.push({ model, entity: o.userData.entity ?? o.name, shown, meshes, lo: +lo.toFixed(3), hi: +hi.toFixed(3), root: [+r[12].toFixed(3), +r[13].toFixed(3), +r[14].toFixed(3)] });
    });
  }
  return { bodies: out, labels: window.__d5820labels?.() ?? null };
};

// capture.mjs launches Chromium from the same @playwright/test module: every context it makes gets the probe
const { chromium } = createRequire(resolve(root, 'mars/viewer/package.json'))('@playwright/test');
const launch = chromium.launch.bind(chromium);
let bodyTimer = null;
chromium.launch = async (...a) => {
  const browser = await launch(...a);
  const newContext = browser.newContext.bind(browser);
  browser.newContext = async (...c) => {
    const ctx = await newContext(...c);
    await ctx.addInitScript(PROBE, { after: process.env.D5820_AFTER === '1', noaa: process.env.D5820_NOAA === '1', aa: process.env.D5820_AA === '1' });
    ctx.on('page', (page) => {
      page.on('console', (m) => { const t = m.text(); if (t.startsWith('[d5820] ')) appendFileSync(diagFile, t.slice(8) + '\n'); });
      const t0 = Date.now();
      bodyTimer = setInterval(() => {
        page.evaluate(() => window.__lvStop ? null : 'idle').then((idle) => idle ? null : page.evaluate(BODIES)).then((b) => { if (b) appendFileSync(bodyFile, JSON.stringify({ s: Math.round((Date.now() - t0) / 1000), b }) + '\n'); }).catch(() => {});
      }, 3000);
      page.on('close', () => clearInterval(bodyTimer));
    });
    return ctx;
  };
  return browser;
};

const scene = {
  name, seconds, hour: '17:30', size: '1280x720',
  world: { template: 'worlds/templates/hello-hamlet.json', add: [{ op: 'place', def: 'core/bench@1', name: 'meadow-bench', p: [24, 0, -2], r: 1.2 }] },
  souls: [{ id: 'ada', body: 'pip' }, { id: 'bo', body: 'verdelis' }, { id: 'cy', body: 'monster' }],
  setup: [{ souls: '*', do: ['act', '?bench', '--wait'] }],
  beats: [
    { at: 0, souls: ['ada'], do: ['act', '?meadow-bench'] }, { at: 3, souls: ['bo'], do: ['act', '?meadow-bench'] }, { at: 6, souls: ['cy'], do: ['act', '?meadow-bench'] },
    { at: 30, souls: ['ada', 'bo', 'cy'], stagger: 2, do: ['act', '?bench'] }, { at: 50, souls: ['ada', 'bo', 'cy'], stagger: 2, do: ['act', '?meadow-bench'] },
  ],
  camera: { follow: 'ada' },
};
let refused = null;
try { await stage(scene, { out, bodies }); } catch (e) { refused = e.message.split('\n')[0]; }
clearInterval(bodyTimer);
const clip = join(dir, `${name}.mp4`);
const side = existsSync(`${clip}.json`) ? JSON.parse(readFileSync(`${clip}.json`, 'utf8')) : null;
const video = side?.streams?.find((s) => s.codec_type === 'video');
const diag = existsSync(diagFile) ? readFileSync(diagFile, 'utf8').trim().split('\n') : [];
const catalogue = readdirSync(bodies).filter((f) => f.endsWith('.json')).flatMap((f) => { try { const j = JSON.parse(readFileSync(join(bodies, f), 'utf8')); return Array.isArray(j?.bodies) ? j.bodies.filter((b) => ['pip', 'verdelis', 'monster'].includes(b.preset)).map(({ preset, size, height, hover, legacy }) => ({ preset, size, height, hover, legacy })) : []; } catch { return []; } });
console.log(JSON.stringify({ name, refused, gpu: side?.gpu, size: video ? [video.width, video.height] : null, fps: side?.fps, frames: video?.nb_frames, seconds: video?.duration,
  pageFps: side?.pacing?.fps, frameMs: side?.pacing?.ms, over25ms: side?.pacing?.over25ms, heldBlack: side?.pacing?.heldBlack, blackClip: side?.blackFrames?.black ?? null,
  probeBlackLines: diag.filter((l) => l.startsWith('black ')).length, lastSum: diag.filter((l) => l.startsWith('sum ')).at(-1) ?? null, catalogue }));
process.exit(refused ? 2 : 0);
