// What the thin command waits for once a request is sent (part of the thin command, souls.mjs, moved here by #6098):
// an act's end (`act --wait`), `listen`, and a carry's next step.

import { clearNext, nextStep } from '../carry/carry.mjs';
import { STREAM_FATAL } from '../daemon/stream-lines.mjs';

/** How long a command waits for its daemon's answer before it says daemon-not-answering: on a busy machine a daemon
 *  answered after 9 to 25 s (first day, 26 Nov), which had read as every command failing. */
export const DAEMON_PATIENCE_MS = 30_000;
/** D1: how long `act --wait` waits for a receipt's final phase before it says the act is still running. */
export const ACT_WAIT_MS = 60_000;
/** 0.135: an act that declares how long it lasts (`act dance for=<seconds>`) is waited for that long and this much more. */
export const ACT_WAIT_MARGIN_MS = 15_000;
/** The most a repeated move goes on, s (`skills::form_runner::FOR_MOST_S`): an act that asks for it is held. */
export const FOR_MOST_S = 3600;
/** The longest `act --wait` waits, however long the act: past it, the answer says when the act ends and returns. */
export const ACT_WAIT_LONGEST_MS = 300_000;

/** How long `act --wait` waits for `req`: ACT_WAIT_MS, or an act's declared `for=<seconds>` and a margin when longer,
 *  at most ACT_WAIT_LONGEST_MS. */
export function actWaitMs(req) {
  const declared = (req?.acts ?? []).map((a) => /^for=(\d+)$/.exec(String(a))?.[1]).find((n) => n !== undefined);
  return declared === undefined ? ACT_WAIT_MS : Math.min(ACT_WAIT_LONGEST_MS, Math.max(ACT_WAIT_MS, Number(declared) * 1000 + ACT_WAIT_MARGIN_MS));
}

/** An answer that ends an intent: anything but `accepted` (in progress, intents.md rule 8). */
const ENDED = (a) => a !== undefined && a.answer !== 'accepted';

/**
 * D1: the act's answer, once its receipt has its final phase: `done` (a receipt), `refused` with the reason, or a
 * joint move's `resolved` with its outcome. Still going after `ms`, the answer says so and how to check. An act not
 * sent (refused here) is returned as it is. `ask` is the daemon's; the receipt op reads the answers it already holds.
 * #5670: an owner's message that arrives while the act runs ends the wait at once, the act still running, so the
 * agent can change its mind (`mail: false`, a step of a command of several steps, waits to its end as before).
 */
export async function actEnd(ask, sent, { ms = ACT_WAIT_MS, every = 200, mail = true, now = Date.now, sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  if (!sent || sent.ok !== true || sent.sequence === undefined) return sent;
  const until = now() + ms;
  // An activity whose moves keep up longer than this wait (`lasts_s`, the daemon's: a dance held until the next act,
  // an hour at most, or a long `for=`) is said once the world has it under way, with when the world ends it at the
  // latest. Any other act (a walk, a sit, whose deadline may be long) is waited for as before.
  const outlastsWait = sent.lasts_s !== undefined && sent.lasts_s * 1000 + ACT_WAIT_MARGIN_MS > ms;
  // #5670: the open messages at the first read (the daemon lists them on a quiet read and takes none: `pending` and
  // `listen` still have them). One open then, or one this act serves (`--for`), never ends the wait, unless the daemon
  // says it was given it after the act was sent (`since_act`: it came before the first read).
  let open = null;
  for (;;) {
    const polled = await ask({ op: 'receipt', sequence: sent.sequence, quiet: true }, DAEMON_PATIENCE_MS);
    const last = polled?.ok ? polled.receipt.answers.at(-1) : undefined;
    const listed = mail && Array.isArray(polled?.mail) ? polled.mail : null;
    const message = listed ? listed.find((m) => !m.serving && (m.since_act === true || (open && !open.has(m.id)))) : undefined;
    if (listed && !open) open = new Set(listed.map((m) => m.id));
    const outlasts = outlastsWait && last?.answer === 'accepted';
    const over = now() >= until || outlasts;
    if (ENDED(last) || over || message) {
      // The last read closes the answer as any command does: the copy's version and what changed since the act.
      const r = await ask({ op: 'receipt', sequence: sent.sequence, part: true }, DAEMON_PATIENCE_MS);
      const end = r?.ok ? r.receipt.answers.at(-1) : last;
      if (ENDED(end)) {
        const phase = end.answer === 'receipt' ? 'done' : end.answer;
        return { ...sent, ...r, ok: phase !== 'refused' && phase !== 'unread', phase, ...(end.reason ? { reason: end.reason } : {}),
          ...(phase === 'refused' || phase === 'unread' ? { code: end.reason ?? phase } : {}),
          // The world's own words for why (`together.too-far`: how far apart, how far its move reaches).
          // K49: none or one bare word, the client's own help for the same act (the daemon's `formHelp`)
          ...(phase === 'refused' && (r?.receipt?.detail ?? end.detail) ? { detail: r?.receipt?.detail ?? end.detail } : {}),
          // D7: which of the ranked targets holds the body now (a seat a fallback took), when one does.
          ...(r?.receipt?.held ? { held: r.receipt.held } : {}),
          // 0.133: a walk's end, how far from its target it stood, metres
          ...(r?.receipt?.away_m != null ? { away_m: r.receipt.away_m } : {}),
          // A2-4: done as near as the crowd allows, the other body nearest its point
          ...(r?.receipt?.held_off_by ? { held_off_by: r.receipt.held_off_by } : {}),
          // #5063: a look or a point at a thing seen beyond its reach, made from afar: the world's words for it
          ...(r?.receipt?.from_afar ? { from_afar: r.receipt.from_afar } : {}),
          // #5152 follow-up: a sit by kind from the open ground: the seat taken, the place that holds it, how far it was
          ...(r?.receipt?.sat_in ? { sat_in: r.receipt.sat_in } : {}),
          // First-day round 4: aboard a balloon, when it takes off (done) or when this Soul can get off (refused).
          ...(r?.receipt?.aboard ? { aboard: r.receipt.aboard } : {}),
          // #5946: a walk to a place, whether this Soul is in it now
          ...(typeof r?.receipt?.in_place === 'boolean' ? { in_place: r.receipt.in_place } : {}),
          // R1b: refused, one offer of the same thing that would work instead; #5946: not in a raised place, its way up.
          ...((phase === 'refused' || r?.receipt?.in_place === false) && r?.receipt?.try ? { try: r.receipt.try } : {}),
          // A walk that could not get there: what it waited for, as the world's ladder named it (daemon stuck.mjs);
          // #5946: or why a raised place has no way up on foot.
          ...((phase === 'refused' || r?.receipt?.in_place === false) && r?.receipt?.why ? { why: r.receipt.why } : {}) };
      }
      if (message) {
        return { ...sent, ...(r?.ok ? r : {}), phase: 'running', stillRunning: true, message: { id: message.id, text: String(message.text), at: message.at },
          detail: `a new message from your owner came while this act runs: the act goes on unless your next act replaces it or \`stop ${sent.sequence}\` ends it; serve the message with \`act <act> --for ${message.id}\`` };
      }
      if (outlasts) {
        const held = sent.lasts_s >= FOR_MOST_S;
        return { ...sent, ...(r?.ok ? r : {}), phase: 'running', stillRunning: true, ...(last.ends_by ? { ends_by: last.ends_by } : {}),
          detail: `running: ${held ? 'it goes on until your next act' : `it goes on ${sent.lasts_s} s, or until your next act`} or \`stop ${sent.sequence}\`${last.ends_by ? `; the world ends it by ${last.ends_by} at the latest` : ''}` };
      }
      return { ...sent, ...(r?.ok ? r : {}), phase: end ? 'running' : 'sent', stillRunning: true,
        detail: `still running after ${Math.round(ms / 1000)} s: check with \`receipt ${sent.sequence}\`, or \`stop ${sent.sequence}\` to end it` };
    }
    await sleep(every);
  }
}

/**
 * First day (28 Nov): an act sent with `--wait` while this Soul sits or lies is refused `resource-held`, and the daemon's
 * own hint says to rise first (`try: {act: '<ns>:rise', then, from}`). The client follows that hint once, in the same
 * call: rise, wait for it to be done, send the same act again, and answer with that second act's end and
 * `rose: {from, sequence}`. A rise that is refused (aboard a balloon away from its stop) is the answer, as before; any
 * other refusal is returned unchanged. Never more than one rise. `end` waits for an act's end (actEnd).
 * An act the daemon's own check knows would be refused so (`rise-first`, not sent: the copy shows the body seated, the
 * act a walk or a sit elsewhere) rises first the same way, so its first send is never refused for it.
 */
export async function riseFirst(ask, req, answer, { ms = ACT_WAIT_MS, end = actEnd } = {}) {
  const hint = answer?.try;
  // Refused by the world, or not sent: the daemon's copy shows it seated and its check would refuse the act (`rise-first`).
  const held = (answer?.phase === 'refused' && answer.reason === 'resource-held') || (answer?.code === 'rise-first' && answer.sent === false);
  if (!held || !/^[^\s:]+:rise$/.test(String(hint?.act ?? '')) || !hint.then) return answer;
  // #5670: the rise waits to its end whatever arrives, so the act asked is always sent; that act's wait may end early.
  const rose = await end(ask, await ask({ op: 'act', acts: [hint.act], part: true }, DAEMON_PATIENCE_MS), { ms: ACT_WAIT_MS, mail: false });
  if (rose?.phase !== 'done') return rose;
  const again = await end(ask, await ask({ ...req, rise: undefined, part: true }, DAEMON_PATIENCE_MS), { ms });
  return again && typeof again === 'object' ? { ...again, rose: { from: hint.from ?? null, sequence: rose.sequence } } : again;
}

/** What an agent does with an owner's message (the skill's "serve each open message in one call"). */
const SERVE = (id) => `act <act> --for ${id}, or ack ${id} "<reply>" --close done|failed`;

/**
 * D2: the owner's messages, one line each: those open now, else the next to arrive; with `follow`, each as it
 * arrives until stopped. A message is printed once. A daemon that ended (quit, a crash) is started again by the next
 * ask, and its open messages are read again from the start, so none is missed.
 */
export async function listen(ask, print, { follow = false, seconds = 60, pause = (ms) => new Promise((ok) => setTimeout(ok, ms)) } = {}) {
  const printed = new Set(), failed = new Set();
  let since, daemon;
  for (;;) {
    let got;
    try { got = await ask({ op: 'listen', seconds, ...(since !== undefined ? { since } : {}) }, seconds * 1000 + DAEMON_PATIENCE_MS); } catch (e) { got = { ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200) }; }
    if (got?.ok !== true) {
      if (!follow) return print(got);
      // #5921: a failure is a line, once per code, and a fatal one ends it: a dead Soul never looks like a quiet one.
      const code = String(got?.code ?? 'failed'), fatal = STREAM_FATAL.has(code);
      if (!failed.has(code)) { failed.add(code); print({ ok: false, kind: 'error', code, detail: got?.detail ?? null, fatal }); }
      if (fatal) return;
      [since, daemon] = [undefined, undefined];
      await pause(1000);
      continue;
    }
    failed.clear();
    // Another daemon than the last (it was restarted): its cursor means nothing here, so read its open messages.
    const same = daemon === undefined || got.daemon === daemon;
    [since, daemon] = [same ? got.cursor : undefined, got.daemon];
    for (const m of got.mail) {
      if (printed.has(m.id)) continue;
      printed.add(m.id);
      print({ ok: true, kind: 'mail', id: m.id, text: m.text, at: m.at, serve: SERVE(m.id) });
    }
    // R5: a wake the owner's rules fired, one line each (its rule, why, how many times since the last).
    for (const w of got.wakes ?? []) print({ ok: true, kind: 'wake', rule: w.rule, why: w.why, count: w.count, ...(w.untrusted ? { untrusted: true } : {}) });
    if (!follow && (printed.size || got.wakes?.length || got.timedOut)) return printed.size || got.wakes?.length ? undefined : print({ ok: true, mail: [], timedOut: true });
  }
}

/**
 * A carry step's `next` (the daemon's `nextStep`), made true to how it ended: none for a refused step (its refusal
 * says what to do); for a part seated in a bay, the bay as it stands now (`inspect`'s slots: built, or what is left).
 */
export async function nextOf(ask, req, answer) {
  if (!answer || typeof answer !== 'object') return;
  if (answer.ok !== true || answer.stillRunning) { delete answer.next; const n = await clearNext(req, answer, (r) => ask(r, 15_000)); if (n) answer.next = n;
    // #5377: a take of a part another crew holds can never go through: the one command left is to leave this crew
    if (req.kind === 'part' && req.do === 'take' && answer.code === 'part.held-by-another') { delete answer.try; delete answer.receipt?.try; answer.next = `another crew holds it, so this crew has nothing to carry: leave it, then look: \`carry leave ${req.crew}\``; }
    // #5377: a take refused because the front (the Soul that takes, its crew's leader) stands past its reach: the world
    // names the point to stand at; the walk to its place in the crew can stop at the same spot again
    const reach = req.kind === 'part' && req.do === 'take' && answer.code === 'part.grip-out-of-reach' && /^the front stands .*next: stand at \((-?\d+), (-?\d+)\) mm/.exec(String(answer.detail ?? ''));
    if (reach) { delete answer.receipt?.try; answer.try = `walk ${Number(reach[1]) / 1000},${Number(reach[2]) / 1000} --wait`; }
    // #5377 (#5528): a put refused because one of this crew's own holders stands where the part goes: the world's next
    // is the crew's walk to its places at the slot, then the put again
    const why = String(answer.detail ?? answer.receipt?.answers?.at(-1)?.detail ?? '');
    if (req.kind === 'part' && req.do === 'put' && (answer.code ?? answer.receipt?.answers?.at(-1)?.reason) === 'site.occupied' && req.slot && / holds .* would stand where it goes/.test(why) && /next: carry to /.test(why)) {
      delete answer.try; delete answer.receipt?.try; answer.next = `one of this crew stands where it goes: the crew walks to its places at the slot, then seats it: \`carry to ${req.crew} ${req.into} ${req.slot}\``;
    }
    return; }
  if (req.do === 'offer' && answer.crew) answer.next = nextStep({ ...req, crew: answer.crew });
  // A walk that ended while the crew holds nothing: the carry broke off on the way, and the load lies where it was.
  if (req.do === 'to' && req.kind !== 'part') {
    const crew = (await ask({ op: 'carry', do: 'list' }, 15_000).catch(() => null))?.crews?.find((c) => c.id === (answer.crew ?? req.crew));
    if (crew && !crew.holds.length) {
      answer.carry = 'broke off';
      answer.next = 'the crew holds nothing now: the carry broke off and the load was set down on the way (`wait` shows set-down and why; carriers-apart: a carrier fell more than 1 m from its place). Take it again; the front\'s carry to walks the whole crew';
    }
  }
  if (req.kind === 'part' && req.do === 'put' && /^[0-9a-f]{32}-\d+$/.test(String(req.into ?? ''))) {
    const bay = await ask({ op: 'inspect', this: req.into }, 15_000).catch(() => null);
    if (bay?.ok && bay.built) answer.next = nextStep(req, { bay });
  }
}

/** 0.135 C: the crew an offer made, a crew in the copy that was not there before it and that this Soul fronts (two
 *  Souls offering at once each see both new crews), or the only new one: `{crew}`, or a note. */
export async function newCrew(ask, before, { tries = 25, sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  for (let i = 0; i < tries; i++) {
    const listed = await ask({ op: 'carry', do: 'list' }, DAEMON_PATIENCE_MS);
    const fresh = (listed?.crews ?? []).filter((c) => !before.includes(c.id));
    const made = fresh.find((c) => (c.with ?? []).some((m) => m.name === 'you' && m.role === 'front')) ?? (fresh.length === 1 ? fresh[0] : null);
    if (made) return { crew: made.id };
    await sleep(200);
  }
  return { crew: null, note: 'the crew is not in the copy yet: `carry list` names it' };
}
