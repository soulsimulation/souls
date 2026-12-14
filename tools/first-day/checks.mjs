// Explicit checks on the page's own state, the secondary signal beside the screenshots. Every input is a snapshot that
// `pageState` (page.mjs) read from the page: what the page itself draws from, never what the agent or a client says.

/** Text on the page that means the world or the Soul is not working. */
export const BAD_BANNERS = [/stream is not available/i, /could not be prepared/i, /cannot open right now/i, /View unavailable/i, /Reconnecting/i,
  /not available/i, /frozen/i, /something went wrong/i];

/** How near (m) a step's named place the Soul must end. */
const NEAR_M = 8;
const dist2 = (a, b) => (a && b ? Math.hypot(a[0] - b[0], a[2] - b[2]) : null);

/** The person's Soul in a snapshot: by id, else by name. */
export function mine(state, { id = null, name = null } = {}) {
  const souls = state?.souls ?? [];
  return souls.find((s) => id && s.id === id) ?? souls.find((s) => name && s.name && s.name.toLowerCase() === name.toLowerCase()) ?? null;
}

/** The checks every step gets, then the step's own (`step.checks`). → [{check, ok, detail, severity}] */
export function checkStep(step, { before, after, trail = [], soul, consoleErrors = [] }) {
  const out = [], add = (check, ok, detail, severity = 'major') => out.push({ check, ok: !!ok, detail, severity });
  const b = mine(before, soul), a = mine(after, soul);
  const banners = BAD_BANNERS.filter((r) => r.test(after?.text ?? '')).map(String);
  add('no-bad-banner', !banners.length, banners.length ? `on the page: ${banners.join(', ')}` : 'none', 'major');
  add('no-console-errors', !consoleErrors.length, consoleErrors.length ? consoleErrors.slice(0, 3).join(' | ').slice(0, 300) : 'none', 'minor');
  if (!soul) return out;
  add('soul-visible', !!a?.p, a?.p ? `at ${a.p.map((v) => v.toFixed(1)).join(', ')}` : 'my Soul is not in the page\'s picture', 'blocker');
  add('soul-named', !!a?.name, a?.name ? `named ${a.name}` : 'no name', 'major');
  for (const c of step.checks ?? []) {
    if (c === 'moved') {
      // the farthest it got from where it started, up and down too: a Soul that goes upstairs, or around a building and
      // back, moved even when it ends above or at its starting spot
      const ds = [a, ...trail.map((t) => mine(t, soul))].filter((s) => s?.p && b?.p).map((s) => Math.hypot(s.p[0] - b.p[0], s.p[1] - b.p[1], s.p[2] - b.p[2]));
      const d = ds.length ? Math.max(...ds) : null;
      add('moved', d != null && d > 1.5, d == null ? 'no position' : `got ${d.toFixed(1)} m from where it started`);
    }
    if (c === 'far') { const d = dist2(b?.p, a?.p); add('far', d != null && d > 25, d == null ? 'no position' : `${d.toFixed(1)} m from the start`); }
    if (c === 'near' && step.near) { const d = a?.p ? Math.hypot(a.p[0] - step.near[0], a.p[2] - step.near[1]) : null; add('near-target', d != null && d < NEAR_M, d == null ? 'no position' : `${d.toFixed(1)} m from it`); }
    if (c === 'seated') { const any = [a, ...trail.map((t) => mine(t, soul))].some((s) => s?.doing === 'seated' || s?.seatHeight != null); add('seated', any, `doing ${a?.doing ?? '?'}, seat ${a?.seatHeight ?? 'none'}`); }
    if (c === 'spoke') { const said = [after, ...trail].flatMap((t) => t?.speech ?? []).filter((w) => w.soul === a?.id || w.who === a?.name); const doing = [a, ...trail.map((t) => mine(t, soul))].some((s) => s?.doing === 'speaking'); add('spoke', said.length || doing, said.length ? `said "${String(said.at(-1).text ?? '').slice(0, 80)}"` : (doing ? 'speaking' : 'no words from my Soul')); }
    if (c === 'held') { const held = [a, ...trail.map((t) => mine(t, soul))].find((s) => s?.prop); add('held-item', !!held, held ? `holding ${held.prop}` : 'nothing in hand'); }
    if (c === 'rose') { const top = Math.max(...[a, ...trail.map((t) => mine(t, soul))].filter((s) => s?.p).map((s) => s.p[1])); add('rose', b?.p && top - b.p[1] > 2, b?.p ? `highest ${(top - b.p[1]).toFixed(1)} m above the start` : 'no position'); }
    if (c === 'activity') { const acts = [...new Set([a, ...trail.map((t) => mine(t, soul))].map((s) => s?.activity).filter((x) => x && !['idle', 'walk', 'posture'].includes(x)))]; add('activity', acts.length, acts.length ? acts.join(', ') : `only ${[...new Set(trail.map((t) => mine(t, soul)?.activity))].join(', ') || 'nothing'}`); }
    if (c === 'facing' && step.near && a?.p && a.yaw != null) {
      // yaw is a heading from atan2(dz, dx) (apps/web/src/v2-engine/takes.ts)
      const want = Math.atan2(step.near[1] - a.p[2], step.near[0] - a.p[0]), off = Math.abs(Math.atan2(Math.sin(a.yaw - want), Math.cos(a.yaw - want)));
      add('facing', off < Math.PI / 3, `${Math.round(off * 180 / Math.PI)} degrees off the target`, 'minor');
    }
  }
  return out;
}

/** #8228: how long (ms) a Soul on its way may gain no ground before it counts as a pause (the walk's own measure of a
 *  Soul that stands, `settled`), and how long it may be drawn as anything but walking. */
export const PAUSE_MS = 3000, FLICKER_MS = 1000;
/** Whether the page showed the Soul on its way from `from` (ms) without a pause until it stopped, from the trail of page
 *  states: walking within PAUSE_MS of `from`, gaining ground, then not walking again. → {stop (ms) or null, why} */
export function onItsWay(trail, soul, from) {
  const no = (why) => ({ stop: null, why }), sec = (ms) => `${(ms / 1000).toFixed(1)} s`;
  const seen = trail.map((t) => ({ at: t.at, m: mine(t, soul) })).filter((s) => s.m?.p);
  const first = seen.findLast((s) => s.at <= from) ?? seen[0];
  if (!first) return no('it was not seen on the page');
  let mark = { at: from, p: first.m.p }, going = false, off = null;
  for (const { at, m } of seen) {
    if (at <= from) continue;
    if (m.doing !== 'walking') {
      if (!going && at - from > PAUSE_MS) return no(`it was not walking ${sec(PAUSE_MS)} after the reply`);
      if (going) off ??= at;
      continue;
    }
    if (off != null && at - off > FLICKER_MS) return no(`it paused on the way, ${sec(off - from)} after the reply`);
    off = null; going = true;
    const gained = dist2(m.p, mark.p), ms = at - mark.at;
    // the page is not read while a still is taken: ground gained over such a gap must be a walk's
    if (ms > PAUSE_MS && gained / (ms / 1000) < 0.7) return no(`it stood still on the way, ${sec(mark.at - from)} after the reply`);
    if (gained >= 0.3) mark = { at, p: m.p };
  }
  if (!going) return no('it was not seen walking after the reply');
  return off == null ? no('it was not seen to stop') : { stop: off, why: null };
}

/** #8228: whether a reply says, in plain words, that the Soul is still on its way, and nowhere that it is done. What is
 *  yet to come ("when it arrives", "will be there") claims nothing. A reply that says neither does not count. */
export function saysOnItsWay(reply) {
  const t = String(reply ?? '').replace(/[\u2018\u2019]/g, "'").replace(/[*_`]/g, '');
  const now = t.replace(/\b(?:when|once|until|till|as soon as|before|after|if|by the time|will|should|would|not)\b[^.,;:!?\n]*|\w*(?:'ll|n't)\b[^.,;:!?\n]*/gi, ' ');
  const done = /\b(?:arrived|reached|got there|made it|finished|done|completed?|sat|walked (?:over |up )?to|went (?:over |up )?to|stands|sits)\b|(?:\b(?:is|are|it's|he's|she's|they're)|'s)\s+(?:(?:now|already|right|back|all)\s+)*(?:there|here|at|by|beside|next to|standing|sitting|seated)\b/i.test(now);
  return !done && /\b(?:walking|heading|headed|strolling|making (?:its|his|her|their) way|on (?:its|his|her|their|the) way|en route|under way|underway)\b/i.test(now);
}

/** `seen-done`: the picture settles within 30 s of the agent's reply. #8228: when the reply says the Soul is on its way
 *  and the page showed just that from the reply until it stopped, the 30 s run from that stop. Only a step that says
 *  where the Soul must end (`near`, or seated) has such a stop, and only when it ended there: without that, a Soul that
 *  stopped short could not be told from one that arrived. `replyAt`, `lastMove`: ms; `stillGoing`: at the end. */
export function seenDone(step, { trail, after, soul, reply, replyAt, lastMove, stillGoing, settleSec }) {
  const out = (ok, detail) => ({ check: 'seen-done', ok, detail, severity: 'major' });
  if (stillGoing) return out(false, `the page still showed it moving ${settleSec} s after the agent said it was done`);
  const lag = Math.max(0, (lastMove - replyAt) / 1000), said = `the picture settled ${Math.round(lag)} s after the agent's reply`;
  if (lag <= 30) return out(true, said);
  const ends = [step.near && 'near', step.checks?.includes('seated') && 'seated'].filter(Boolean);
  if (!ends.length) return out(false, said);
  if (!saysOnItsWay(reply)) return out(false, `${said}, which did not say it was still on its way`);
  const way = onItsWay(trail, soul, replyAt);
  if (way.stop == null) return out(false, `${said}: ${way.why}`);
  const a = mine(after, soul), d = step.near && a?.p ? Math.hypot(a.p[0] - step.near[0], a.p[2] - step.near[1]) : null;
  if (step.near && !(d < NEAR_M)) return out(false, `${said}: it stopped ${d == null ? 'out of sight' : `${d.toFixed(1)} m short`}`);
  if (ends.includes('seated') && a?.doing !== 'sitting' && a?.seatHeight == null) return out(false, `${said}: it stopped and did not sit`);
  const rest = Math.max(0, (lastMove - way.stop) / 1000);
  return out(rest <= 30, `on its way without a pause from the agent's reply, it stopped ${Math.round((way.stop - replyAt) / 1000)} s after it; the picture settled ${Math.round(rest)} s later`);
}

/** The kind a thing is drawn as, from its definition's name in the page's model: `core-park-bench@2` or `core/park-bench@2`
 *  (the library's), or `v2-<family>-park-bench-<revision>@1` (a kind's own shape or its box: creator-kinds.ts `kindDef`)
 *  is `park_bench`. Null for none. */
export const kindOf = (def) => String(def ?? '').replace(/@[^@]*$/, '').replace(/^v2-[^-]+-(.+)-[0-9a-f]{12}(?:-box)?$/, '$1').replace(/^(?:core|eden)[-/:]/, '').replace(/-/g, '_') || null;

/** #8228: W3's checks of what was placed, from the world's own model on the page (`found`: page.mjs `thingsOnPage`, read
 *  as the still is taken): one of the things is of a kind that was asked for, and the page draws it in the middle of the
 *  picture (its middle third each way). → the checks, and that thing's `id` and its `kind` in plain words, or null */
export function placedChecks(found, { asked, kinds }) {
  const things = found.map((x) => ({ ...x, kind: kindOf(x.def) }));
  const one = things.find((x) => kinds.includes(x.kind)) ?? null, names = [...new Set(things.map((x) => x.kind ?? 'a thing of no known kind'))].join(', ');
  const middle = !!one?.drawn && !!one.at && one.at.every((v) => Math.abs(v) <= 1 / 3);
  return { id: one?.id ?? null, kind: one ? one.kind.replace(/_/g, ' ') : null, checks: [
    { check: 'placed-kind', ok: !!one, detail: one ? `a ${one.kind} at ${one.p?.map((v) => v.toFixed(1)).join(', ') ?? 'no place'}` : things.length ? `asked for a ${asked}, got: ${names}`.slice(0, 200) : 'the new thing is gone from the page', severity: 'major' },
    ...(one ? [{ check: 'placed-in-picture', ok: middle, detail: !one.drawn ? 'the page does not draw it' : one.at ? `drawn at ${one.at.map((v) => `${Math.round(v * 100)} %`).join(', ')} from the middle of the picture` : 'behind the camera', severity: 'major' }] : []),
  ] };
}

/** The checks after approval (playbook step 6). */
export function arrivalChecks(state, soul) {
  const out = [], add = (check, ok, detail, severity = 'major') => out.push({ check, ok: !!ok, detail, severity });
  const s = mine(state, soul);
  add('soul-in-world', !!s?.p, s?.p ? `at ${s.p.map((v) => v.toFixed(1)).join(', ')}` : 'not in the page\'s picture', 'blocker');
  add('soul-named', !!s?.name, s?.name ?? 'no name', 'major');
  add('in-navbar', (state?.navbar ?? []).some((l) => s?.name && l.includes(s.name)), (state?.navbar ?? []).length ? state.navbar.join(', ') : 'the navbar lists no Souls of yours', 'major');
  const cam = state?.camera?.pivot, d = s?.p && cam ? Math.hypot(cam[0] - s.p[0], cam[2] - s.p[2]) : null;
  add('camera-on-soul', state?.chip?.followSoul === s?.id || (d != null && d < 10), d != null ? `camera ${d.toFixed(1)} m from it${state?.chip?.camera ? `, chip ${state.chip.camera}` : ''}` : 'no camera reading', 'major');
  add('card-connected', state?.card?.statusKey === 'connected', state?.card ? `card: ${state.card.name ?? '?'} / ${state.card.status ?? 'no status'}` : 'no card open', 'major');
  return out;
}

/** A finding, written as text ready to file as a task. */
export function finding({ step, title, expected, seen, screenshot, severity, repro }) {
  return { step, title, expected, seen, screenshot, severity, repro };
}

/** The Soul clocks from a trail of page states (each with `at`, ms), from `t0` (the paste): when the owner's Soul was
 *  first in the page's state, when it was first 1.5 m from there (as `moved`, up and down too), when it first did an
 *  activity other than idle, walk or posture (as `activity`). `soul` picks it out (`{id}`/`{name}`), or `fresh(state)`
 *  finds it. → {tVisible, tMoving, tActing, soul} in seconds, null when not seen */
export function soulClocks(trail, t0, { soul = null, fresh = null } = {}) {
  let who = soul, start = null;
  const out = { tVisible: null, tMoving: null, tActing: null, soul: null };
  for (const st of trail) {
    if (!who) { const f = fresh?.(st); if (f) who = { id: f.id, name: f.name }; }
    const m = who ? mine(st, who) : null;
    if (!m?.p) continue;
    const sec = Math.round((st.at - t0) / 100) / 10;
    if (out.tVisible == null) { out.tVisible = sec; start = m.p; out.soul = { id: m.id, name: m.name }; }
    if (out.tMoving == null && Math.hypot(m.p[0] - start[0], m.p[1] - start[1], m.p[2] - start[2]) > 1.5) out.tMoving = sec;
    if (out.tActing == null && m.activity && !['idle', 'walk', 'posture'].includes(m.activity)) out.tActing = sec;
  }
  return out;
}
