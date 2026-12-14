#!/usr/bin/env node
// The conference programme end to end (#8135): the world's creator posts content/programmes/conference.json in one edit
// (`event --programme`) and five policy seats, each in its own body preset, hold it: two talks with slides, one
// question taken from the audience in the first, a panel of two with a moderator, then the break.
//
//   node tools/playtest/activities/conference.mjs [--minutes <per part, default 3>] [--no-shots]
//
// The local Eden of measure.mjs (`startEden`). Each seat reads `whatson` and joins what its `next` names, as in
// programme.mjs; CAST says which role it asks for in each part, and a refused role is logged, then joined plainly, so a
// part the world cannot hold is seen as it is. Nothing here moves a body: every command is the served client's.
// Writes `<run>/run.json`, `<run>/table.md`, `<run>/commands.jsonl` and stills from the part's cameras (`<run>/shots/`), with what the
// world says each Soul is doing then. Fake minds, loopback only; the run folder is `.local/activities/conference-<time>/`
// (private: local addresses).
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { shortened } from './programme.mjs';

/** Who asks for which role in each part, by the part's place in the file (null: a plain join), and the body it wears:
 *  medium presets, which the classroom's chairs have room for (a giant one finds nowhere to stand by them). */
export const CAST = [
  { name: 'Ama', body: 'pip', roles: ['speaker', null, 'speaker', null] },
  { name: 'Bea', body: 'ada', roles: [null, 'speaker', 'speaker', null] },
  { name: 'Cai', body: 'verdelis', roles: [null, null, 'moderator', 'cook'] },
  { name: 'Dov', body: 'kweku', roles: [null, null, null, null], asks: 0 },
  { name: 'Eli', body: 'ghost', roles: [null, null, null, null] },
];
export const SLIDES = [
  ['How a town remembers | Every act is written down | Anyone can read it back', 'What we keep | Who did it | Where, and when', 'Questions? | Ask at the stand'],
  ['Gardens that last | Soil first | Then water, then patience', 'One season on | What grew | What did not'],
];
export const QUESTION = 'Who decides what is worth keeping?';
export const ANSWER = 'Nobody does: the world keeps every act, and each of us chooses what to read.';
const TALK = [['We build so that the next person can change it.', 'And I build so that they never need to.'], ['Then who looks after it in winter?', 'Whoever still uses it.']];
/** The cameras: the talks' room from the back, its front with the slide, and the audience's faces; the panel from its
 *  audience, and from behind it. */
const CAMERAS = {
  'talk-back': { from: [42, 6, 1.5], at: [43.5, 1, -12], fov: 62 }, 'talk-speaker': { from: [44.3, 2.7, -8.8], at: [47.2, 1.7, -16], fov: 55 },
  'talk-audience': { from: [44.5, 3.4, -17.2], at: [42, 0.6, -7.5], fov: 72 },
  'panel-front': { from: [-12.4, 2.3, -13.4], at: [-14, 0.8, -8.5], fov: 52 }, 'panel-side': { from: [-7.2, 2.9, -9.6], at: [-13.6, 0.4, -11.2], fov: 62 }, 'panel-audience': { from: [-10.2, 3, -4.6], at: [-14, 0.6, -12.5], fov: 62 },
};
/** When in a part the stills are taken (share of the part). */
const STILLS_AT = [0.45, 0.65, 0.85];

/** What a seat does to be in the part on now: nothing when it is there in the role it asks for, else leave, then join. */
export function moveFor(seat, next, role) {
  const id = /^join (\S+)/.exec(String(next ?? '').trim())?.[1];
  if (!id || (seat.in === id && (seat.asked ?? null) === role)) return [];
  return [...(seat.in ? [String(seat.toGo ?? `leave ${seat.in}`).split(' ')] : []), ['join', id, ...(role ? [role] : [])]];
}

/** The run's table: a row per part, with what the world answered. */
export function markdownOf(parts) {
  const cell = (s) => String(s ?? '-').replaceAll('|', '/');
  return ['| part | place | asked for, and the answer | what happened | commands | refusals |', '|---|---|---|---|---|---|',
    ...parts.map((p) => `| ${cell(p.title)} | ${cell(p.place)} | ${cell(p.joins.map((j) => `${j.seat} ${j.role ?? 'plain'}: ${j.code ?? `joined${j.as ? ` as ${j.as}` : ''}`}`).join('; '))} | ${cell(p.did.join('; ') || 'nothing')} | ${p.commands} | ${cell(Object.entries(p.refusals).map(([c, n]) => `${c} x${n}`).join(', ') || 'none')} |`)].join('\n');
}

const codeOf = (a) => (a?.ok === false ? (a.code ?? a.reason ?? 'refused') : (a?.receipt?.answers ?? []).find((x) => x.answer === 'refused')?.reason ?? null);

async function main() {
  const argv = process.argv.slice(2), opt = (n) => { const k = argv.indexOf(n); return k >= 0 ? argv[k + 1] : undefined; };
  const minutes = Number(opt('--minutes') ?? 3);
  const dir = join(REPO_ROOT, '.local/activities', `conference-${new Date().toISOString().replace(/[:.]/g, '-')}`);
  mkdirSync(join(dir, 'shots'), { recursive: true });
  const t0 = Date.now(), log = (s) => console.error(`conference: [${Math.round((Date.now() - t0) / 1000)} s] ${s}`);
  const { startEden, browserFor } = await import('./measure.mjs');
  const eden = await startEden({ dir, n: CAST.length, named: CAST.map((c) => c.body), log });
  const run = { startedAt: new Date(t0).toISOString(), client: eden.release.version ?? null, minutes, parts: [], stills: [] };
  const save = () => writeFileSync(join(dir, 'run.json'), JSON.stringify(run, null, 1));
  let browser = null;
  try {
    const programme = shortened(JSON.parse(readFileSync(join(REPO_ROOT, 'content/programmes/conference.json'), 'utf8')), minutes);
    const file = join(dir, 'conference.json');
    writeFileSync(file, JSON.stringify(programme));
    run.parts = programme.parts.map((p) => ({ title: p.title, place: p.place, joins: [], did: [], commands: 0, refusals: {} }));
    const tabs = {};
    if (!argv.includes('--no-shots')) {
      browser = await browserFor(eden.world.page, log);
      for (const [name, camera] of Object.entries(CAMERAS)) tabs[name] = browser.open(camera);
      await Promise.all(Object.values(tabs).map((t) => t.ready));
    }
    run.posted = await eden.god('event', '--programme', file);
    log(`creator: event --programme -> ${run.posted.ok ? 'posted' : `REFUSED ${JSON.stringify(run.posted).slice(0, 300)}`}`);
    if (!run.posted.ok) throw Error('the programme was not posted');
    const from = Date.now(), partMs = minutes * 60_000, end = from + programme.parts.length * partMs;
    const partNow = () => Math.min(programme.parts.length - 1, Math.floor((Date.now() - from) / partMs));
    const left = (k) => from + (k + 1) * partMs - Date.now();
    const said = {};  // what the cast shares by speaking: the floor of a talk, a question asked and answered

    const seats = eden.seats.map((seat, k) => ({ seat, ...CAST[k], in: null, asked: null, as: null, toGo: null }));
    const doIt = async (me, k, ...words) => {
      const a = await me.seat.cli(...words), code = codeOf(a), part = run.parts[k];
      part.commands++;
      if (code) part.refusals[code] = (part.refusals[code] ?? 0) + 1;
      return { a, code };
    };
    /** An act at the thing, again while another Soul's act holds it (`thing-reserved`: "wait until it is free"). */
    const actAt = async (me, k, ...words) => {
      for (let i = 0; ; i++) {
        const r = await doIt(me, k, 'act', ...words, '--wait');
        if (r.code !== 'thing-reserved' || i >= 19) return r;
        await sleep(2000);
      }
    };
    const did = (k, line) => { run.parts[k].did.push(line); log(`${run.parts[k].title}: ${line}`); save(); };

    /** The talk, from the lectern: each slide, a line said with it, then the question, answered aloud. */
    const talk = async (me, k) => {
      const slides = SLIDES[k] ?? [];
      for (const [i, slide] of slides.entries()) {
        const { code } = await actAt(me, k, `show_slide:${me.in}`, `slide=${slide}`);
        did(k, `${me.name} shows slide ${i + 1}: ${code ?? 'shown'}`);
        await doIt(me, k, 'say', slide.split(' | ')[0]);
        await sleep(0.12 * partMs);
      }
      said[`open-${k}`] = true;
      for (const until = Date.now() + 0.25 * partMs; CAST.some((c) => c.asks === k) && !said[`asked-${k}`] && Date.now() < until;) await sleep(1000);
      if (said[`asked-${k}`]) {
        // the stand as this seat's client holds it can be a moment behind the asker's receipt
        let { a } = await doIt(me, k, 'inspect', said.stand);
        for (let i = 0; !a.state?.words && i < 8; i++) { await sleep(1000); ({ a } = await doIt(me, k, 'inspect', said.stand)); }
        const { code } = await doIt(me, k, 'say', ANSWER);
        did(k, `${me.name} reads "${a.state?.words ?? '(no words)'}" at the stand and answers: ${code ?? 'said'}`);
        said[`answered-${k}`] = !code;
      }
      while (left(k) > 12_000) await sleep(1000);
      const { code } = await doIt(me, k, ...String(me.toGo ?? `leave ${me.in}`).split(' '));
      did(k, `${me.name} steps down: ${code ?? 'done'}`);
      Object.assign(me, { in: null, asked: null, as: null, toGo: null });
      while (partNow() === k && Date.now() < end) await sleep(500);
    };
    const ask = async (me, k) => {
      const { a: at } = await doIt(me, k, 'find', 'conference', 'question');
      const stand = [...(at.found ?? []), ...(at.near ?? [])].find((f) => f.kind === 'eden:conference_question');
      if (!stand) return did(k, `${me.name} finds no question stand`);
      said.stand = stand.id;
      const post = await actAt(me, k, `post_question:${stand.id}`, `words=${QUESTION}`);
      did(k, `${me.name} posts a question: ${post.code ?? 'posted'}`);
      if (post.code) return;
      said[`asked-${k}`] = true;
      for (const until = Date.now() + 60_000; !said[`answered-${k}`] && Date.now() < until;) await sleep(1000);
      const mark = await actAt(me, k, `mark_answered:${stand.id}`);
      const clear = await actAt(me, k, `withdraw_question:${stand.id}`);
      did(k, `${me.name} marks it answered: ${mark.code ?? 'marked'}, and clears the stand: ${clear.code ?? 'cleared'}`);
    };
    /** A panellist's turns: take the floor, speak, yield; the moderator opens it between the rounds. */
    const panel = async (me, k, at) => {
      for (const [round, lines] of TALK.entries()) {
        while (Date.now() < from + k * partMs + (0.4 + round * 0.25 + at * 0.1) * partMs) await sleep(500);
        const take = await actAt(me, k, `take_the_floor:${me.in}`);
        await doIt(me, k, 'say', lines[at]);
        did(k, `${me.name} takes the floor: ${take.code ?? 'taken'}`);
        if (at === 0) { await sleep(0.04 * partMs); const y = await actAt(me, k, `yield_the_floor:${me.in}`); did(k, `${me.name} yields it: ${y.code ?? 'yielded'}`); }
      }
    };
    const moderate = async (me, k) => {
      await doIt(me, k, 'say', 'Welcome to the panel. One at a time, please.');
      for (const at of [0.62, 0.88]) {
        while (Date.now() < from + (k + at) * partMs) await sleep(500);
        const o = await actAt(me, k, `open_the_floor:${me.in}`);
        did(k, `${me.name} opens the floor: ${o.code ?? 'opened'}`);
      }
    };

    const follow = async (me) => {
      const done = new Set();
      me.seat.phase = 'follow';
      while (Date.now() < end) {
        const k = partNow();
        me.seat.scenario = programme.parts[k].title;
        const role = me.roles[k];
        // a talk that ends stands its audience up and out of it: a seat that is up on its feet joins again
        if (me.in && /^standing/.test((await doIt(me, k, 'look')).a.doing ?? '')) Object.assign(me, { in: null, asked: null, as: null, toGo: null });
        const { a: on } = await doIt(me, k, 'whatson');
        for (const words of moveFor(me, on.next, role)) {
          let { a, code } = await doIt(me, k, ...words);
          // not-joined: the world or the client had taken it out already
          if (words[0] !== 'join') { if (!code || code === 'not-joined') Object.assign(me, { in: null, asked: null, as: null, toGo: null }); continue; }
          const note = (r, c, ans) => { const row = { seat: me.name, role: r, code: c, as: ans.role ?? null, detail: c ? ans.detail ?? ans.says ?? null : null }; if (!run.parts[k].joins.some((j) => JSON.stringify(j) === JSON.stringify(row))) run.parts[k].joins.push(row); };
          note(role, code, a);
          // a role the thing does not offer, or has no place left for: the plain join, so the seat still takes part
          if (code && role && run.parts[k].joins.filter((j) => j.seat === me.name && j.role === role).length && Date.now() > from + (k + 0.25) * partMs) {
            ({ a, code } = await doIt(me, k, 'join', words[1]));
            note(null, code, a);
          }
          if (!code) Object.assign(me, { in: words[1], asked: role, as: a.role ?? null, toGo: a.to_go ?? null });
          save();
        }
        if (me.in && !done.has(k)) {
          if (me.as === 'speaker' && SLIDES[k]) { done.add(k); await talk(me, k); continue; }
          if (me.asks === k && said[`open-${k}`]) { done.add(k); await ask(me, k); }
          const panellists = seats.filter((s) => s.roles[2] === 'speaker');
          if (k === 2 && me.as === 'speaker') { done.add(k); await panel(me, k, panellists.indexOf(me)); }
          if (k === 2 && me.as === 'moderator') { done.add(k); await moderate(me, k); }
        }
        await sleep(3000);
      }
      if (me.in) await doIt(me, programme.parts.length - 1, ...String(me.toGo ?? `leave ${me.in}`).split(' '));
    };
    const still = async (k, s) => {
      await sleep(Math.max(0, from + (k + s) * partMs - Date.now()));
      const name = `${k + 1}-${programme.parts[k].title.toLowerCase().replace(/\W+/g, '-')}-${Math.round(s * 100)}`;
      const shots = Object.fromEntries(await Promise.all(Object.entries(tabs).filter(([c]) => c.startsWith(k === 2 ? 'panel' : 'talk')).map(async ([c, t]) => [c, (await t.still(join(dir, 'shots', `${name}-${c}.png`))).failed ?? 'saved'])));
      const world = await Promise.all(seats.map(async (me) => { const l = await me.seat.probe('look'); return { seat: me.name, as: me.as, doing: l.doing ?? l.code ?? null, sits: l.seat?.id ?? null, in: l.in ?? null }; }));
      run.stills.push({ name, shots, world }); save();
    };
    await Promise.all([...seats.map(follow), ...programme.parts.flatMap((_, k) => STILLS_AT.map((s) => still(k, s)))]);
    const table = markdownOf(run.parts);
    writeFileSync(join(dir, 'table.md'), table + '\n');
    console.log(table);
    log(`run ${dir}`);
  } finally {
    save();
    await browser?.close().catch(() => {});
    await eden.stop();
  }
  return 0;
}

if (isMain(import.meta.url)) main().then((c) => process.exit(c), (e) => { console.error(`conference: ${e.stack ?? e.message}`); process.exit(1); });
