// The directed session's parts on the new engine (0.135 P2): what `playtest.mjs direct <cast> --engine v2` hands
// director/swarm/run.mjs in place of the old world's (its `modules` hook), each with the same calls:
//
//   provision  the cast's genesis, a committed template, served by v2/tools/dev/run.sh (world.mjs), its owner's mailbox on
//   seat       a scripted-owner seat: paired as v2/client/served/e2e pairs one, named and joined; it reads its owner's
//              messages with the new client (`pending`), answers each by its script's rule, and closes it (`ack`)
//   owner      the cast's owners: a message to a Soul goes to the directory's mailbox (`/v1/mailbox/put`, the dev
//              sign-in's test person), and its card is the mailbox's own record of it (`/v1/mailbox/read`)
//   swarmTruth what the world shows: each Soul's body in the public stream (observer/new-engine/stream.mjs), where it
//              is (its frames' place names) and what it said
//
// Only model-free seats: a cast with a live seat is refused (no model runs on this path). The scripts' words are the
// cast's own; a step in the old client's words is read in the new client's (`newWords`).
import { appendFileSync, mkdirSync, readFileSync } from 'node:fs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { join } from 'node:path';
import { startWorld as startV2, stopWorld as stopV2, healthz as healthV2, ENGINE } from './world.mjs';
export { ENGINE };
import { pairSeat } from './seat.mjs';
import { streamViewer, closeViewers, pageKey } from '../../observer/new-engine/stream.mjs';
import { matchRule, stepArgs, stepOptions, bindPrev } from '../adapters/scripted-owner.mjs';
import { sleep } from '../../lib/clock.mjs';

/** The directory's key for a client's Soul id (`s_<hex>-<n>` → `soul-<hex>-<n>`). */
export const mailboxSoul = (soul) => String(soul).replace(/^s_/, 'soul-');

/** The old client's verbs the new client has no form of yet: a step of one is listed and skipped, not re-made. */
export const NO_NEW_FORM = { 'walk-to': 'a walk to a point' };

/** An old-client step in the new client's words: `act "walk to <words>"` or `act walk:<id>` → `act ?<words>` (found in
 *  the Soul's copy); `--wait <n>` → `--wait`; `{{prev.found[i].act}}` → `!` and the found thing's id, read as that
 *  thing's own offer (`offerOf`: the new client's `find` names things, not acts, and an id alone is a walk there). Every
 *  act waits for its ending: the old client's `act` answered with the world's verdict, the new one's only sends it
 *  unless it waits, and a scripted seat closes its owner's message by that answer. `sit-ground:here` → the body's own
 *  `sit_down` (where it stands). A `plan` of acts → `{ steps }`, each act in turn (#6639). A verb with no new-engine
 *  form → `{ skip }`. */
export function newWords(step) {
  const w = [...step];
  const verb = w[0] === 'act' ? String(w[1] ?? '').split(':')[0] : w[0];
  if (NO_NEW_FORM[verb]) return { skip: `${verb}: ${NO_NEW_FORM[verb]} has no new-engine form` };
  if (w[0] === 'plan') {
    let acts = null; try { acts = JSON.parse(w[1]); } catch { /* not a list */ }
    if (!Array.isArray(acts) || !acts.every((a) => typeof a === 'string')) return { skip: 'plan: not a list of acts' };
    const steps = acts.map((a) => newWords(['act', a]));
    return steps.find((x) => x.skip) ?? { steps };
  }
  if (verb === 'sit-ground') w[1] = 'sit_down';
  // `find … --verb <v>`: the new client's verbs are its forms' names (`play_music`, not the old `play-music`)
  const v = w[0] === 'find' ? w.indexOf('--verb') : -1;
  if (v >= 0 && typeof w[v + 1] === 'string') w[v + 1] = w[v + 1].replaceAll('-', '_');
  if (w[0] === 'act' && typeof w[1] === 'string') {
    const to = /^walk to (.+)$/i.exec(w[1]) ?? /^walk:(.+)$/.exec(w[1]);
    if (to) w[1] = `?${to[1].replace(/\/.*$/, '')}`;
  }
  const i = w.indexOf('--wait');
  if (i >= 0 && /^\d+$/.test(w[i + 1] ?? '')) w.splice(i + 1, 1);
  if (w[0] === 'act' && !w.includes('--wait')) w.push('--wait');
  return w.map((x) => String(x).replace(/\{\{prev\.found\[(\d+)\]\.act\}\}/g, '!{{prev.found[$1].id}}'));
}

/** How many times a scripted seat sends an act still running after its wait again (about four minutes of walking). */
export const RESEND_LONG = 4;

/** The act a thing offers of its own, as the old `find` gave it (`sit:<id>` for a bench): the offer named `verb` when
 *  the find that named the thing asked for one (`find eat --verb eat`: its `eat`, not its first offer `take`), else the
 *  first of `inspect`'s offers that is not a plain walk there; the id alone (a walk) when it offers nothing else. */
export async function offerOf(v2, id, verb = null) {
  const offers = (await v2.cli('inspect', id)).offers ?? [];
  return (verb && offers.find((o) => o.name === verb && o.act)?.act) ?? offers.find((o) => o.name !== 'walk' && o.act)?.act ?? id;
}

/** A calendar entry's kind (`eden:calendar_entry@…`, content/kinds/calendar/entry.json). */
export const calendarKind = (k) => /:calendar_entry(@|$)/.test(String(k ?? ''));

/** A place path from a node's frames: the place names of its parents, innermost first. */
export function placePathOf(nodes, id) {
  const out = [];
  for (let n = nodes.get(id), d = 0; n && d < 32; n = n.parent ? nodes.get(n.parent) : null, d++) if (n.id !== id && n.placeName) out.push(n.placeName);
  return out;
}

/** The most rows the client's `find` gives at once (`--limit` is 1 to 50: soul's `findLimit`). */
export const FIND_MOST = 50;

/** Where "walk to <words>" goes in a Soul's own copy: the first thing found for the words (not a body); a building is
 *  gone into, to its first room (a walk to a building's id ends at its door, outside). The room lookup asks no more
 *  than the client gives (#8722: `--limit 80` was refused `find.limit`, so no room was ever found); a refused lookup
 *  stops the step with its reason, never reads as "no room". */
export async function placeIn(v2, words) {
  const found = ((await v2.cli('find', ...words.split(/\s+/))).found ?? []).filter((r) => !r.kind?.startsWith('souls:body'));
  const there = found[0] ?? null;
  if (!there?.name) return there;
  const asked = await v2.cli('find', 'room', '--limit', String(FIND_MOST));
  if (asked?.ok === false) throw new Error(`placeIn: find room refused ${asked.code ?? ''}: ${asked.detail ?? asked.error ?? ''}`.trim());
  const rooms = (asked.found ?? []).filter((r) => r.kind?.endsWith(':room') && String(r.in ?? '').split(', ').includes(there.name));
  return rooms[0] ?? there;
}

/** A body's posture field, by its number in the body's entry (content/kinds/body/humanoid.json `state.posture.n`). */
const POSTURE_FIELD = JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/body/humanoid.json'), 'utf8')).state.posture.n;
/** `seated` while the body is in a slot or its posture is `sit` (the body's own `sit_down`, where it stands). */
export const postureOf = (body) => (body.slot != null || /(^|:)sit$/.test(String(body.fields?.[POSTURE_FIELD] ?? '')) ? 'seated' : 'standing');

const Q = 2 ** 30;
const rotate = ([w, x, y, z], [vx, vy, vz]) => {
  const tx = 2 * (y * vz - z * vy), ty = 2 * (z * vx - x * vz), tz = 2 * (x * vy - y * vx);
  return [vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz), vz + w * tz + (x * ty - y * tx)];
};
/** A stream node's world position in metres: its pose composed up its frames (a slot adds its point, mm), as the page's
 *  world-state.ts `placedOf` composes one; null when a frame is not in view. `nodes`: the viewer's, by stream id. */
export function worldAt(nodes, id) {
  let p = [0, 0, 0];
  for (let n = nodes.get(id), depth = 0; ; depth++) {
    if (!n?.pos || depth > 32) return null;
    const q = (n.rot ?? [Q, 0, 0, 0]).map((v) => v / Q), r = rotate(q, p);
    p = [n.pos[0] + r[0], n.pos[1] + r[1], n.pos[2] + r[2]];
    if (n.parent == null) break;
    const up = nodes.get(n.parent), s = n.slot != null ? up?.slots?.find((x) => x[0] === n.slot) : undefined;
    if (s) p = [p[0] + s[1] * 1000, p[1] + s[2] * 1000, p[2] + s[3] * 1000];
    n = up;
  }
  return p.map((v) => v / 1e6);
}

export function newEngineModules({ log = () => {} } = {}) {
  let world = null, viewer = null;
  const sent = new Map(); // soul → [message ids], newest last
  const bodies = new Map(); // soul → its body's client id, as its own copy has it
  const names = new Map(); // soul → its name

  const provision = {
    /** `facts`: an already exported genesis (the template's facts with things added), seeded instead of `genesis`. */
    async startWorld({ genesis, facts = null, dataDir, log: logFile, onSpawn }) {
      world = await startV2({ template: genesis, facts, dir: join(dataDir, 'v2'), log: logFile });
      onSpawn?.({ pid: world.pid });
      viewer = await streamViewer({ world });
      log(`new engine: ${world.page}`);
      return { kind: 'v2', engine: ENGINE, base: world.page.replace(/\/$/, ''), pid: world.pid, build: null, page: world.page, directory: world.directory };
    },
    describeWorld: async () => ({}),
    healthz: async () => (world ? healthV2(world) : { ok: false }),
    async stopWorld() { closeViewers(); if (world) await stopV2(world); return { stopped: true }; },
  };

  const owner = {
    async sendCard({ soulId, identity, text }) {
      const r = await fetch(new URL('/v1/mailbox/put', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: mailboxSoul(soulId), text, test_person: identity }) });
      const b = await r.json().catch(() => null);
      if (!r.ok || !b?.id) throw Object.assign(new Error(`mailbox put → ${r.status} ${b?.refused ?? ''}`), { status: r.status });
      sent.set(soulId, [...(sent.get(soulId) ?? []), b.id]);
      return { messageId: b.id, sentAt: new Date().toISOString(), state: 'sent', inbox: null };
    },
    async cardView({ soulId, identity }) {
      const messages = [];
      for (const id of (sent.get(soulId) ?? []).slice(-5)) {
        const r = await fetch(new URL('/v1/mailbox/read', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ id, test_person: identity }) });
        const m = await r.json().catch(() => null);
        if (m?.id) messages.push({ id: m.id, text: m.text, state: m.state ?? null, outcome: m.outcome ?? null, result: m.state === 'done' || m.state === 'failed' ? (m.outcome ?? m.state) : null });
      }
      return { latest: messages.at(-1) ?? null, messages };
    },
  };

  const seat = {
    async createSeat({ runDir, seat: s }) {
      if (s.adapter !== 'scripted-owner') throw new Error(`seat ${s.id}: only scripted-owner seats run on the new engine here (no model runs); ${s.adapter ?? 'a live seat'} is refused`);
      const dir = join(runDir, 'seats', s.id);
      mkdirSync(dir, { recursive: true });
      const info = { id: s.id, soulName: s.soulName ?? s.id, adapter: s.adapter, soulId: null, ownerIdentity: s.id, body: null };
      let v2 = null, looping = false, stopped = false;
      const handled = new Set(), transcript = join(dir, 'turns.jsonl'), skipped = [];
      const note = (rec) => appendFileSync(transcript, JSON.stringify({ t: new Date().toISOString(), ...rec }) + '\n');
      /** One script step in the new client's words, run: → {skipped} | {error} | {words, answer, refused}. */
      async function runStep(step, prev = null, message = null) {
        let words = newWords(stepArgs(step));
        if (words.skip) { note({ message, step: stepArgs(step), skipped: words.skip }); skipped.push(words.skip); return { skipped: words.skip }; }
        if (words.steps) {   // a plan: each act in turn, until one is refused
          let r = null;
          for (const st of words.steps) { r = await runStep(st, prev, message); if (r.error || r.refused) break; prev = r.answer; }
          return r;
        }
        if (message) words = words.map((x) => x.replaceAll('{id}', message));
        const bound = bindPrev(words, prev);
        // #7806: a find that found nothing is the step's failure, said in the client's own words, not a binding error
        const empty = bound.error && Array.isArray(prev?.found) && !prev.found.length ? `find found nothing${prev.note ? `: ${prev.note}` : ''}` : null;
        if (bound.error) { note({ message, step: words, error: empty ?? bound.error }); return { error: empty ?? bound.error }; }
        // the verb the find this act follows asked for (`--verb`), read as the found thing's offer of that name
        const asked = prev?.askedVerb ?? null;
        words = await Promise.all(bound.args.map(async (w) => (w.startsWith('?') ? (await placeIn(v2, w.slice(1)))?.id ?? w : w.startsWith('!') ? offerOf(v2, w.slice(1), asked) : w)));
        // a walk longer than one wait (60 s), or one not arrived yet (the client since 0.6): sent again, as an agent resends one still running (the old client's script
        // waited on with `wait`), so the act's own end is what the step answers, up to RESEND_LONG times
        const send = async (ws, more = {}) => {
          let a = await v2.cli(...ws);
          note({ message, step: ws, answer: a, ...more });
          for (let k = 0; k < RESEND_LONG && ws[0] === 'act' && ws.includes('--wait') && a?.stillRunning && !a.message && /^(still running after|not arrived yet)/.test(a.detail ?? ''); k++) {
            a = await v2.cli(...ws);
            note({ message, step: ws, answer: a, resent: k + 1, ...more });
          }
          return a;
        };
        const no = (a) => a?.ok === false || a?.phase === 'refused';
        let answer = await send(words);
        // #7395: a refused act whose answer says what to do first (`try`: pick a book up before `read`, take a bowl before
        // `eat`) is done as it says, once, as an agent reads it: its act, then its `then` or the refused act again
        const first = words[0] === 'act' && no(answer) && typeof answer?.try?.act === 'string' ? answer.try : null;
        if (first) {
          const did = await send(['act', ...first.act.split(/\s+/), '--wait'], { tried: true });
          if (!no(did) && !did?.stillRunning) {
            words = typeof first.then === 'string' ? ['act', ...first.then.split(/\s+/), '--wait'] : words;
            answer = await send(words, { tried: true });
          }
        }
        // a find that asked for a verb hands it on to the act that follows it (`offerOf`)
        if (words[0] === 'find' && words.includes('--verb') && answer && typeof answer === 'object') answer = { ...answer, askedVerb: words[words.indexOf('--verb') + 1] };
        return { words, answer, refused: answer?.ok === false || answer?.phase === 'refused' };
      }
      /** One owner's message, answered by the script's first matching rule. */
      async function serve(m) {
        const rule = matchRule(s.script, m.text);
        note({ message: m.id, text: m.text, rule: rule?.match ?? null });
        if (!rule) { await v2.cli('ack', m.id, s.script.unmatched ?? 'no scripted response', '--close', 'failed'); return; }
        await v2.cli('ack', m.id, rule.ack ?? 'On it.');
        let ok = true, prev = null;
        for (const step of rule.do ?? []) {
          const r = await runStep(step, prev, m.id);
          if (r.skipped) continue;
          if (r.error) { ok = false; break; }
          prev = r.answer;
          if (r.refused && (stepOptions(step)?.onRefused ?? 'fail') !== 'continue') { ok = false; break; }
        }
        if (rule.close !== 'open') await v2.cli('ack', m.id, (rule.result ?? (ok ? 'Done' : 'Could not')).slice(0, 140), '--close', ok ? 'done' : 'failed');
      }
      const self = {
        info, dir, rails: null, budgetRefused: null, skipped, commands: () => join(dir, s.id, 'commands.jsonl'),
        /** The thin command with this seat's Soul, outside its script (another Soul's own step in an item). */
        cli: (...words) => v2.cli(...words),
        /** One step in a script's words (old-client words read in the new client's, as a rule's are), outside its script:
         *  an item's other Soul's `steps` and `poke`. → {skipped} | {error} | {words, answer, refused} */
        step: (step) => runStep(step),
        async onboard() {
          v2 = await pairSeat({ world, dir, label: s.id, owner: s.id, name: info.soulName });
          info.body = (await v2.join()).body; info.soulId = v2.soul; bodies.set(v2.soul, info.body); names.set(v2.soul, info.soulName);
          note({ onboard: true, soul: v2.soul, body: info.body });
          return { ok: !!info.body, soulId: v2.soul, soulName: info.soulName };
        },
        /** Starts the loop that serves the owner's messages (once); → true while it runs, as the run log reports it. */
        wakeLoop() {
          if (looping) return looping; looping = true;
          (async () => {
            while (!stopped) {
              const p = await v2.cli('pending').catch(() => null);
              for (const m of p?.open ?? []) if (!handled.has(m.id)) { handled.add(m.id); await serve(m).catch((e) => note({ message: m.id, error: e.message })); }
              await sleep(1500);
            }
          })();
          return looping;
        },
        chat: async () => ({ ok: true, skipped: 'a scripted seat takes its owner\'s messages only' }),
        status: async () => ({ ok: true, data: { paired: !!info.soulId } }),
        save() {},
        async stop() { stopped = true; await v2?.stop(); },
      };
      return self;
    },
  };

  const swarmTruth = () => ({
    /** A stream node by a client id (`<scope>-<n>`). */
    node: (id) => viewer?.node(id) ?? null,
    async soul(soulId) {
      if (!viewer) return { soulId, ok: false };
      const body = bodies.has(soulId) ? viewer.node(bodies.get(soulId)) : null;
      if (!body) return { soulId, ok: false };
      const placePath = placePathOf(viewer.nodes, body.id);
      const speech = viewer.said().filter((x) => x.speaker === bodies.get(soulId) && !x.private && x.words)
        .map((x) => ({ atMs: Math.round(x.at / 1000), tick: null, text: x.words, channel: 'say', pos: null, posSource: null }));
      return { soulId, ok: true, place: placePath[0] ?? null, placePath, posture: postureOf(body), activity: null, speech, pos: [body.pos[0] / 1e6, body.pos[2] / 1e6], posSource: 'stream' };
    },
    /** The world's live picture as measure.mjs `judge` reads it (`said`, `near`), from the public stream: each seat's Soul
     *  where its body is ({id, name, at: [x, z] metres, its frames composed}), and each public line a seat's body said
     *  ({soul, at: the local ms this viewer first played it, words}). */
    live() {
      if (!viewer) return { souls: [], speech: [] };
      const soulOfBody = new Map([...bodies].map(([soul, body]) => [body, soul]));
      const souls = [...bodies].map(([id, body]) => { const p = worldAt(viewer.nodes, pageKey(body)); return { id, name: names.get(id) ?? null, at: p ? [p[0], p[2]] : null }; });
      const speech = viewer.said().filter((x) => !x.private && x.words && soulOfBody.has(x.speaker)).map((x) => ({ soul: soulOfBody.get(x.speaker), at: x.seenAt, words: x.words }));
      return { souls, speech };
    },
    /** The calendar as the public stream shows it: each posted notice (a calendar entry with a poster) and who is
     *  coming (its `interested` links), each end named by the seat's Soul id when it is a seat's Soul or body. */
    calendar() {
      if (!viewer) return [];
      const soulOf = (end) => [...bodies].find(([soul, body]) => body === end || mailboxSoul(soul) === `soul-${end}`)?.[0] ?? end;
      return [...viewer.nodes.values()].filter((x) => calendarKind(x.kind)).map((x) => {
        const id = x.id.replace(/\.(\d+)$/, '-$1'), links = viewer.links(id);
        return { id, poster: links.filter((l) => l.type.endsWith(':poster')).map((l) => soulOf(l.end))[0] ?? null,
          interested: links.filter((l) => l.type.endsWith(':interested')).map((l) => ({ soulId: soulOf(l.end) })) };
      }).filter((it) => it.poster);
    },
  });

  return { provision, seat, owner, swarmTruth, truth: null, browser: null, world: () => world, track: (soul, body, name = null) => { bodies.set(soul, body); if (name) names.set(soul, name); } };
}
