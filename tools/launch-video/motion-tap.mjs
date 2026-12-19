// #8706 measurement (WIP, not for merge): with LV_TAP=1 a take's page keeps, passively, (1) every snapshot and part the
// stream reader's worker posts (the world's published nodes and body samples, as received, with the page's clock), and
// (2) every chunk the page built from them (its per-tick body tracks), each time a chunk is (re)made. Written beside the
// take as <out>.tap.json. Nothing is rewritten: the listener copies what the worker posted.
export function MOTION_TAP() {
  const tap = { parts: [], chunks: [], failures: [] };
  window.__lvTap = tap;
  const Original = window.Worker;
  const keep = (n) => { const o = {}; for (const k of ['id', 'kind', 'parent', 'slot', 'pos', 'rot', 'at', 'soul', 'body']) if (n[k] !== undefined) o[k] = n[k]; return o; };
  class TappedWorker extends Original {
    constructor(...args) {
      super(...args);
      this.addEventListener('message', (e) => {
        try {
          const m = e.data, p = m?.t === 'snapshot' ? m.s : m?.t === 'part' ? m.p : null;
          if (!p) return;
          tap.parts.push({ type: m.t, receivedAt: performance.now(), from: p.from ?? null, to: p.to ?? null,
            samples: (p.samples ?? []).map((s) => Array.from(s)), nodes: (p.nodes ?? []).map(keep), removed: p.removed ?? [],
            moves: (p.moves ?? []).map((x) => ({ body: x.body, name: x.name, start: x.start, end: x.end })) });
        } catch (err) { if (tap.failures.length < 20) tap.failures.push(String(err)); }
      });
    }
  }
  window.Worker = TappedWorker;
  // the film's time 0 on the page's clock: when the take's recorder starts
  const start = MediaRecorder.prototype.start;
  MediaRecorder.prototype.start = function (...a) { tap.recordStartedAt ??= performance.now(); return start.apply(this, a); };
  // the page's frames and the camera log's clock origin
  tap.frames = []; const frame = (t) => { tap.frames.push([t, window.__soulsEntity?.depictedTick ?? null]); requestAnimationFrame(frame); }; requestAnimationFrame(frame);
  const seen = new Map();
  setInterval(() => {
    try {
      for (const c of window.__soulsV2?.takes?.chunks ?? []) {
        if (seen.get(c.fromTick) === c) continue;
        seen.set(c.fromTick, c);
        tap.chunks.push({ fromTick: c.fromTick, at: performance.now(), tracks: JSON.parse(JSON.stringify(c.take.tracks ?? {})) });
      }
    } catch (err) { if (tap.failures.length < 20) tap.failures.push(String(err)); }
  }, 100);
}
