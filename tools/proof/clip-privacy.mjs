// What a proof clip must never show, shared by the recorder (.claude/skills/proof/record.mjs), which watches for it
// during a take, and upload.mjs, which refuses a take that showed it (#1238).
//
// A Soul's card prints the world's URL and the Soul's id in the Reconnect box and the start prompt, whenever the Soul
// reads as disconnected. On a local world that is a device detail in a published video. The sidecar keeps the kind and
// the second of each hit and never the text, and stays unpublished in any case (it holds local paths).
//
// Limits: this reads text, so it can't see a URL inside a picture, and it polls, so something on screen for less than
// the sidecar's `maxGapSec` can pass between two reads. It reads the top page only, not iframes (the app has none).

// The wording, pinned to the app's own sentences by clip-privacy.test.mjs.
const WORDING = [['reconnect-box', /by prompting your agent/i], ['start-prompt', /carry on with my Soul/i]];
// The live site prints its own name, which is no device detail. Everywhere else the page's host is one.
const PUBLIC_HOST = /(^|\.)soul\.game$/i;

/** The kinds of private thing in a page's visible text. `hostname` also catches the same machine on another port. */
export function pageTextHits(text, hostname) {
  const hits = WORDING.filter(([, re]) => re.test(text)).map(([kind]) => kind);
  if (hostname && !PUBLIC_HOST.test(hostname) && text.toLowerCase().includes(hostname.toLowerCase())) hits.push('page-host');
  return hits;
}

/** Runs in the page: the text a viewer can see, including fields' values, which innerText leaves out. A piece of text
 *  counts when it is rendered (its element passes checkVisibility: not display:none, not visibility:hidden) and any of
 *  its boxes lies in the viewport, which is what a take records. So the off-screen line for agents (index.html's
 *  #for-agents, at x = -10000, which prints the world's address) is not read, and anything drawn is read as before:
 *  text clipped inside the viewport (overflow, a 1px box) or at opacity 0 still counts, which errs towards a hit.
 *  Self-contained: Playwright sends it to the page as source. */
export const readPageText = () => {
  const w = innerWidth, h = innerHeight;
  const inView = (rects) => [...rects].some(r => r.width > 0 && r.height > 0 && r.right > 0 && r.bottom > 0 && r.left < w && r.top < h);
  const shown = (el) => el.checkVisibility({ visibilityProperty: true });
  const parts = [], range = document.createRange();
  const walk = document.createTreeWalker(document.body ?? document.documentElement, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const el = n.parentElement;
    if (!el || !shown(el)) continue;
    if (!n.data.trim()) { parts.push(' '); continue; }   // spacing between inline pieces; nothing to see in it
    range.selectNodeContents(n);
    if (inView(range.getClientRects())) parts.push(n.data);
  }
  const fields = [...document.querySelectorAll('input,textarea,select')].filter(e => shown(e) && inView(e.getClientRects()));
  const value = (e) => (e.tagName === 'SELECT' ? [...e.selectedOptions].map(o => o.text).join(' ') : e.value);
  return { hostname: location.hostname, text: [parts.join('').replace(/\s+/g, ' '), ...fields.map(value)].join('\n') };
};

/** Polls `read` from now until stop(), which reads once more and returns the sidecar's `privacy` record. `sinceSec()` is
 *  the take's clock. A take with no good read is a hit of kind `not-watched`: nobody looked, so nothing is known. */
export function watchTake({ read, sinceSec, everyMs = 500, stopTimeoutMs = 5000 }) {
  const hits = new Map();
  let polls = 0, missed = 0, lastAt = null, maxGapSec = 0, stopped = false, timer = null, running = null;
  const poll = async () => {
    const at = +sinceSec().toFixed(2);
    try {
      const { text, hostname } = await read();
      polls++;
      if (lastAt != null) maxGapSec = Math.max(maxGapSec, +(at - lastAt).toFixed(2));
      lastAt = at;
      for (const kind of pageTextHits(text, hostname)) {
        const hit = hits.get(kind) ?? { kind, firstSec: at, lastSec: at, polls: 0 };
        hit.lastSec = at; hit.polls++; hits.set(kind, hit);
      }
    } catch { missed++; }                              // a navigation in progress, or the page has gone
  };
  const tick = () => { running = poll().then(() => { if (!stopped) timer = setTimeout(tick, everyMs); }); };
  tick();
  return {
    async stop() {
      stopped = true; clearTimeout(timer);
      let wait;                                        // a stalled page must not hang the recorder
      await Promise.race([running.then(poll), new Promise(r => { wait = setTimeout(r, stopTimeoutMs); })]);
      clearTimeout(wait);
      return { everyMs, polls, missed, maxGapSec, hits: polls ? [...hits.values()] : [{ kind: 'not-watched', firstSec: 0, lastSec: +sinceSec().toFixed(2), polls: 0 }] };
    },
  };
}

/** The hits a clip's sidecar records; none for a clip without a sidecar or from before the watcher. */
export const clipPrivacyHits = sidecar => (Array.isArray(sidecar?.privacy?.hits) ? sidecar.privacy.hits : []);

/** One line of kinds and seconds for a person. Holds no page text. */
export const hitSummary = hits => hits.map(h => `${h.kind} at ${h.firstSec}-${h.lastSec} s`).join(', ');
