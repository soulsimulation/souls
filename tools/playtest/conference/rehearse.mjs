#!/usr/bin/env node
// A conference is a composition of the existing lecture, questions, introductions and applause.
// This rehearsal sends the same served-client commands an agent uses; it never changes a body or pose directly.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { pathToFileURL } from 'node:url';
import { startOldPage } from '../arena/new-engine/old-page.mjs';
import { servedRun } from '../lib/served-run.mjs';
import { exportFacts } from '../arena/new-engine/world.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { defOf } from '../../entry/look.mjs';

const exec = promisify(execFile);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex');
const names = ['Presenter', 'Cedar', 'Maple', 'Willow', 'Birch'];

/** Retain shipped revisions; compile this rehearsal's lecture from the screen lecture's entry (#5766: its own entry, so
 *  Eden's classroom lecture keeps its bytes; the screen 3.2 m behind would not fit that room). */
export function rehearsalTemplate(eden) {
  const wanted = ['core-hall_lecture', 'core-conference_question'];
  const definitions = eden.batches.flatMap((batch) => batch.ops).filter((op) =>
    op.op === 'define' && wanted.includes(op.def.name));
  assert.deepEqual(definitions.map((op) => op.def.name).sort(), [...wanted].sort(), 'existing furniture definitions');
  const lecture = JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/hall/screen_lecture.json'), 'utf8'));
  assert.equal(lecture.kind, 'eden:screen_lecture', 'canonical lecture entry');
  const current = defOf(lecture);
  assert(current?.make, 'canonical lecture picture is required');
  const localLecture = { op: 'define', def: current };
  // A seated body faces its seat's way and the world never turns it there, so each bench is placed facing the
  // speaker's standing place (the lectern's slot, turned with the lectern): a placement's yaw turns its +z to
  // (sin r, cos r) on x and z, as the facts' export composes it.
  const lectern = { p: [0, 0, 4], r: Math.PI }, [sx, , sz] = lecture.slots.lectern.at_mm.map((n) => n / 1000);
  const speaker = [lectern.p[0] + sx * Math.cos(lectern.r) + sz * Math.sin(lectern.r), lectern.p[2] - sx * Math.sin(lectern.r) + sz * Math.cos(lectern.r)];
  const facing = (p) => Math.round(Math.atan2(speaker[0] - p[0], speaker[1] - p[2]) * 1e6) / 1e6;
  const bench = (name, p) => ({ op: 'place', def: 'core/bench@1', name, p, r: facing(p) });
  return {
    schema: 'genesis/1', name: 'Presentation rehearsal', description: 'A lectern and four audience seats.',
    constants: { extent: 50, ground: 'land' },
    batches: [{ group: 'conference-rehearsal', ops: [...definitions, localLecture,
      { op: 'place', def: `core/screen_lecture@${current.version}`, name: 'presentation-lectern', ...lectern },
      { op: 'place', def: 'core/conference_question@1', name: 'question-stand', p: [3, 0, 3] },
      bench('audience-left', [-1.4, 0, 0]),
      bench('audience-right', [1.4, 0, 0]),
    ] }],
  };
}

export function completed(answer, label) {
  assert.equal(answer.ok, true, `${label}: ${answer.code ?? 'not accepted'}`);
  assert.equal(answer.phase, 'done', `${label}: ${answer.phase ?? 'no terminal receipt'}`);
  assert(answer.receipt?.answers?.some((row) => row.answer === 'receipt'), `${label}: terminal receipt`);
  return answer;
}

/** Check what an ordinary agent can learn before running the fixed-sequence diagnostic below. */
export async function discoverConference({ seat, lecture, question, record = () => {} }) {
  const read = async (...words) => {
    const answer = await seat.cli(...words);
    record({ person: seat.label, words, answer });
    assert.equal(answer.ok, true, `discovery ${words.join(' ')}`);
    return answer;
  };
  await read('help');
  await read('look');
  const activities = (await read('together', 'kinds')).activities;
  for (const word of ['screen-lecture', 'speaker-introduction', 'round-of-applause']) {
    assert(activities?.some((a) => a.word === word && a.card), `${word} has an ordinary activity card`);
  }
  const lectern = await read('inspect', lecture), stand = await read('inspect', question);
  assert(stand.card?.includes('withdraw'), 'the question card explains how the author frees the stand');
  const form = (thing, name) => {
    const offer = thing.offers?.find((o) => o.name === name);
    assert(offer?.usage, `${name} exposes its ordinary command usage`);
    return offer;
  };
  assert(form(lectern, 'take_the_lectern').params?.place?.of?.includes('lectern'), 'the lectern names its standing place');
  assert.equal(form(lectern, 'attend').params?.seat?.type, 'slot', 'attending names the required seat argument');
  for (const name of ['step_down', 'leave']) form(lectern, name);
  assert.equal(form(stand, 'post_question').params?.words?.type, 'text', 'posting names the words argument');
  for (const name of ['mark_answered', 'withdraw_question']) {
    assert.deepEqual(form(stand, name).who, { link: 'asker' }, `${name} names its author-only permission`);
  }
  return { activities: 3, lectern: lectern.offers, question: stand.offers };
}

function conferenceCommands(record) {
  const command = async (seat, ...words) => {
    const answer = await seat.cli(...words);
    record({ person: seat.label, words, answer });
    return answer;
  };
  const act = async (seat, form, target, ...args) => completed(await command(seat, 'act', `${form}:${target}`, ...args, '--wait'), form);
  const body = async (seat, form, ...args) => completed(await command(seat, 'act', form, ...args, '--wait'), form);
  const parent = async (seat) => (await command(seat, 'inspect', seat.body)).parent;
  const offer = async (leader, activity, others) => {
    completed(await command(leader, 'together', 'offer', activity, ...others.map((seat) => seat.body)), `offer ${activity}`);
    for (const other of others) completed(await command(other, 'together', 'accept', activity), `accept ${activity}`);
  };
  const leave = async (seat, activity) => completed(await command(seat, 'together', 'leave', activity), `leave ${activity}`);
  return { command, act, body, parent, offer, leave };
}

export async function assembleConference({ seats, lecture, benches, record = () => {}, observe = async () => {} }) {
  assert.equal(seats.length, 5, 'one speaker and four listeners');
  const [speaker, ...listeners] = seats, { act, offer } = conferenceCommands(record);
  // Forms take their places first. Offering first binds the same links, so taking a place then can refuse link-full.
  await observe('assembly-start', { seat: speaker, listeners });
  await act(speaker, 'take_the_lectern', lecture, 'place=lectern');
  await observe('lectern-ready', { seat: speaker });
  for (let index = 0; index < listeners.length; index++) {
    const seat = listeners[index], bench = benches[Math.floor(index / 2)];
    // Mark before the command starts: a terminal receipt alone cannot witness sit entry.
    await observe('attend-start', { seat, bench });
    await act(seat, 'attend', lecture, `seat=${bench}/${index % 2 ? 'right' : 'left'}`);
    await observe('attend-done', { seat, bench });
  }
  await offer(speaker, 'screen-lecture', listeners);
  await observe('lecture-ready', { seat: speaker, listeners });
}

/** #5766: three slides a speaker can show, a line ending at each `|` (the page's slide.ts). */
export const SLIDES = [
  'How a rack goes up | Two bays, two storeys | Frames first, then the beams | Each step can be undone',
  'Who does what | One Soul holds a frame steady | Two raise it or move it | The world runs the steps',
  'Questions? | Ask at the stand | I answer from the lectern',
];

export async function explainConference({ speaker, lecture, question, record = () => {}, storyRepeats = 1, interruptStory = false, slides = [], observe = async () => {} }) {
  assert(Number.isSafeInteger(storyRepeats) && storyRepeats >= 1 && storyRepeats <= 4, 'one to four ordinary story actions per presentation');
  assert(Array.isArray(slides) && slides.length <= 3, 'at most three slides: before the story, before the point and after it');
  const { command, act, body, parent } = conferenceCommands(record);
  assert.equal(await parent(speaker), lecture, 'speaker is at the lectern');
  // #5766: the speaker shows each slide from the lectern, an ordinary form of the lecture; the screen shows its words.
  const showSlide = async (index) => {
    if (slides[index] === undefined) return;
    await observe('slide-start', { seat: speaker, index });
    await act(speaker, 'show_slide', lecture, `slide=${slides[index]}`);
    const shown = await command(speaker, 'inspect', lecture);
    assert(typeof shown.state?.slide === 'string' && shown.state.slide.length, 'the lecture holds the shown slide');
    assert.equal(await parent(speaker), lecture, 'showing a slide keeps the lectern');
    await observe('slide-on', { seat: speaker, index });
  };
  await showSlide(0);
  // Each native action remains four seconds; repeated ordinary actions expose the global-clock phrase cycle.
  for (let repeat = 0; repeat < storyRepeats; repeat++) {
    await observe('story-start', { seat: speaker, repeat });
    await body(speaker, 'tell_story');
    await observe('story-complete', { seat: speaker, repeat });
  }
  assert.equal(await parent(speaker), lecture, 'story gesture preserves the lectern');
  let interrupted;
  if (interruptStory) {
    interrupted = await command(speaker, 'act', 'tell_story');
    assert(interrupted.ok === true && interrupted.sequence !== undefined, 'ordinary story was sent');
    for (const until = Date.now() + 2000;;) {
      const receipt = await command(speaker, 'receipt', String(interrupted.sequence));
      const end = receipt.receipt?.answers?.at(-1);
      assert(receipt.ok && (!end || end.answer === 'accepted'), 'story must still be running before interruption');
      // I10: progress is emitted in the form run-start tick; sending an intent alone proves no start.
      if (end?.answer === 'accepted' && receipt.receipt.going === true) break;
      assert(Date.now() < until, 'story run-start progress missing');
      await sleep(50);
    }
    await observe('tell-story', { seat: speaker, sequence: interrupted.sequence });
    await sleep(250); // Real-speed demonstration interval after the observed native start.
  }
  if (!interrupted) await showSlide(1);
  await body(speaker, 'point', `toward=${question}`);
  assert.equal(await parent(speaker), lecture, 'aimed point preserves the lectern');
  if (!interrupted) await showSlide(2);
  if (interrupted) {
    const receipt = await command(speaker, 'receipt', String(interrupted.sequence));
    const end = receipt.receipt?.answers?.at(-1);
    assert(end?.answer === 'refused' && end.reason === 'left', 'story replacement must end with native refused:left');
    await observe('point', { seat: speaker });
    await body(speaker, 'clap', 'for=1');
    assert.equal(await parent(speaker), lecture, 'next gesture preserves the lectern');
    await observe('settled', { seat: speaker });
  }
  return { interrupted: Boolean(interrupted), storyActions: storyRepeats };
}

/** Current ordinary look: body motion is `doing`; native activity membership lines are `in`. */
export function conferenceMemberships(look) {
  assert.equal(look.ok, true, 'conference activity read succeeds');
  assert(look.room && typeof look.room === 'object', 'conference activity copy unavailable');
  assert(look.in === undefined || Array.isArray(look.in) && look.in.every(line => typeof line === 'string'), 'conference activity membership lines malformed');
  return look.in ?? [];
}

export async function closeConference({ speaker, listeners, lecture, benches, record = () => {}, observe = async () => {} }) {
  const { act, body, parent, leave } = conferenceCommands(record);
  // Successful permission-checked step_down also proves the speaker link survived the gestures.
  await observe('departure-start', { seat: speaker, listeners });
  // Leaving an activity may itself release a seat. Observe before that command as well as any explicit rise.
  const seated = [];
  for (const listener of listeners) if (benches.includes(await parent(listener))) {
    seated.push(listener); await observe('rise-start', { seat: listener });
  }
  await act(speaker, 'step_down', lecture);
  for (const listener of listeners) await leave(listener, 'screen-lecture');
  await leave(speaker, 'screen-lecture');
  for (const listener of seated) {
    if (benches.includes(await parent(listener))) await body(listener, 'rise');
    await observe('rise-done', { seat: listener });
  }
}

export async function performConference({ seats, lecture, benches, question, record = () => {}, storyRepeats = 1, interruptStory = false, interruptFirstOnly = false, slides = [], observe = async () => {} }) {
  assert.equal(seats.length, 5, 'one speaker and four listeners');
  const [presenter, next] = seats;
  let interruptedStories = 0;
  const { command, act, body, parent, offer, leave } = conferenceCommands(record);
  const assemble = (speaker, listeners) => assembleConference({ seats: [speaker, ...listeners], lecture, benches, record, observe });
  // #5766: the first presenter shows the slides; stepping down clears the screen.
  const explain = async speaker => { const result = await explainConference({ speaker, lecture, question, record, storyRepeats, interruptStory: interruptStory && (!interruptFirstOnly || speaker === presenter), slides: speaker === presenter ? slides : [], observe }); interruptedStories += Number(result.interrupted); };
  const closeLecture = (speaker, listeners) => closeConference({ speaker, listeners, lecture, benches, record, observe });
  await assemble(presenter, seats.slice(1));
  await explain(presenter);
  const audienceBench = await parent(next);
  assert(benches.includes(audienceBench), 'questioner begins in an audience seat');
  await observe('seated-wave-start', { seat: next });
  await body(next, 'wave', 'for=1');
  assert.equal(await parent(next), audienceBench, 'audience gesture preserves its seat');
  await observe('seated-wave-done', { seat: next });
  await observe('rise-start', { seat: next });
  await body(next, 'rise');
  await observe('rise-done', { seat: next });
  await observe('question-start', { seat: next });
  await act(next, 'post_question', question, 'words=How do the parts fit together?');
  await observe('question-posted', { seat: next });
  const readQuestion = async () => {
    const answer = await command(next, 'inspect', question);
    assert(answer.ok && answer.id === question && answer.kind?.split('@')[0] === 'eden:conference_question',
      'ordinary question readback identifies the original stand');
    assert(answer.state && typeof answer.state === 'object', 'ordinary question state is available');
    return answer.state;
  };
  const flag = (value, wanted) => value === wanted || value === Number(wanted);
  const original = await readQuestion();
  // inspect shows a text field's words as the world gave them (#5789, client/daemon/shown.mjs).
  assert(typeof original.words === 'string' && original.words.length && flag(original.pending, true) && flag(original.answered, false),
    'the first question has a pending, unanswered text identity');
  const occupied = await command(next, 'can', `post_question:${question}`, 'words=Another question');
  assert.equal(occupied.ok, true, 'ordinary can read succeeds');
  assert(['yes', 'no', 'unknown'].includes(occupied.can), 'ordinary can exposes its actual verdict');
  let refused = occupied;
  if (occupied.can === 'no' && occupied.current === true) {
    assert.equal(occupied.reason, 'already_linked', 'the local refusal names the occupied question link');
  } else {
    // The current client cannot locally establish link admission. Unknown (or yes) must reach the world.
    refused = await command(next, 'act', `post_question:${question}`, 'words=Another question', '--wait');
    const terminal = refused.receipt?.answers?.at(-1);
    assert(refused.ok === false && refused.phase === 'refused' && terminal?.answer === 'refused',
      'duplicate question needs a terminal native refusal');
    assert(refused.sequence !== undefined && refused.receipt.sequence === refused.sequence,
      'duplicate refusal identifies the submitted command');
    assert.equal(terminal.reason, 'already_linked', 'the native refusal names the occupied question link');
    assert.equal(refused.reason, terminal.reason, 'ordinary terminal answer retains its native reason');
  }
  const unchanged = await readQuestion();
  for (const field of ['words', 'pending', 'answered']) assert.deepEqual(unchanged[field], original[field],
    `duplicate refusal preserves the original question ${field}`);
  await observe('question-refused', { seat: next, answer: refused });
  await body(presenter, 'tell_story');
  await act(next, 'mark_answered', question);
  const answered = await readQuestion();
  assert(answered.words === original.words && flag(answered.pending, true) && flag(answered.answered, true),
    'only the author marks the original pending question answered');
  await act(next, 'withdraw_question', question);
  const cleared = await readQuestion();
  assert(cleared.words === null && flag(cleared.pending, false) && flag(cleared.answered, false),
    'author withdrawal clears the question');
  await act(next, 'post_question', question, 'words=Another question');
  const recovered = await readQuestion();
  assert(typeof recovered.words === 'string' && recovered.words.length && recovered.words !== original.words &&
    flag(recovered.pending, true) && flag(recovered.answered, false), 'successful new post proves recovery');
  await act(next, 'withdraw_question', question);
  const empty = await readQuestion();
  assert(empty.words === null && flag(empty.pending, false) && flag(empty.answered, false), 'recovery leaves the stand free');
  await observe('question-recovered', { seat: next });
  await closeLecture(presenter, seats.slice(1));
  if (slides.length) {
    assert.equal((await command(presenter, 'inspect', lecture)).state?.slide, null, 'stepping down clears the screen');
    await observe('screen-cleared', { seat: presenter });
  }
  await observe('introduction-start', { seat: presenter, guest: next });
  await offer(presenter, 'speaker-introduction', [next]);
  // Observe its actual end, including the walk to its places, before attempting the next activity.
  for (const until = Date.now() + 30000;;) {
    const look = await command(next, 'look');
    if (!conferenceMemberships(look).some((line) => line.includes('speaker-introduction'))) break;
    assert(Date.now() < until, 'the introduction must finish before the next presentation');
    await sleep(200);
  }
  await observe('introduction-done', { seat: presenter, guest: next });
  // The first speaker walks off the lectern's standing place, to the bench it sits on next, before the next speaker
  // takes it: the world refuses a step onto a place another body stands on (seat-way-taken, #5409).
  await observe('speaker-walk-off-start', { seat: presenter });
  await body(presenter, `walk:${benches[0]}`);
  await observe('speaker-walk-off-done', { seat: presenter });
  const listeners = [presenter, ...seats.slice(2)];
  await assemble(next, listeners);
  await explain(next);
  await closeLecture(next, listeners);
  await observe('applause-start', { seat: next, listeners });
  await offer(next, 'round-of-applause', listeners);
  await sleep(3500);
  // Every participant leaves; no background activity is kept running after the demonstration.
  for (const seat of [...listeners, next]) await leave(seat, 'round-of-applause');
  for (const seat of seats) {
    const look = await command(seat, 'look');
    assert.equal(look.ok, true, 'conference cleanup read succeeds');
    assert(!conferenceMemberships(look).some(line => /screen-lecture|speaker-introduction|round-of-applause/.test(line)),
      'conference activities must end after all participants leave');
  }
  await observe('conference-clean', { seats });
  return { people: seats.length, presentations: 2, question: 'posted-refused-answered-withdrawn-reposted-withdrawn', handover: true, interruptedStories, ...(slides.length ? { slides: slides.length } : {}) };
}

/** Separate component concern: this never substitutes for the full two-presenter meeting. */
export async function performSlotPointComponent({ seats, lecture, benches, question, record = () => {}, observe = async () => {} }) {
  assert.equal(seats.length, 5, 'slot-point component requires five participants');
  const [speaker, ...listeners] = seats;
  const { command, act } = conferenceCommands(record);
  const parent = async seat => {
    const answer = await command(seat, 'inspect', seat.body);
    assert(answer.ok === true && Object.hasOwn(answer, 'parent') && (answer.parent === null || typeof answer.parent === 'string'),
      'component authoritative parent read unavailable');
    return answer.parent;
  };
  await assembleConference({ seats, lecture, benches, record, observe });
  const explanation = await explainConference({ speaker, lecture, question, record, observe, storyRepeats: 1, interruptStory: true });
  await closeConference({ speaker, listeners, lecture, benches, record, observe });
  assert.notEqual(await parent(speaker), lecture, 'component departure releases the lectern');
  await observe('component-exited', { seat: speaker });
  await observe('component-reentry-start', { seat: speaker });
  await act(speaker, 'take_the_lectern', lecture, 'place=lectern');
  assert.equal(await parent(speaker), lecture, 'component reentry reaches the original lectern');
  await observe('component-reentry-ready', { seat: speaker });
  await observe('departure-start', { seat: speaker, listeners: [] });
  await act(speaker, 'step_down', lecture);
  assert.notEqual(await parent(speaker), lecture, 'component final departure releases the lectern');
  for (const seat of seats) {
    const look = await command(seat, 'look');
    assert(!conferenceMemberships(look).some(line => /screen-lecture|speaker-introduction|round-of-applause/.test(line)),
      'component activities must end after ordinary departure');
  }
  await observe('component-clean', { seats });
  return { concern: 'conference-slot-point-component', people: 5, presentations: 1, slotEntries: 2,
    interruptedStories: Number(explanation.interrupted), fullMeetingComplete: false };
}

/** #5766 (also fixed): each Soul in turn, in whatever body it wears, takes the lectern, shows a slide and steps down;
 *  the world's own answers say it was in the lectern and then out of it, with the screen cleared. */
export async function lecternTurns({ seats, lecture, slide = SLIDES[0], record = () => {} }) {
  const { command, act, parent } = conferenceCommands(record);
  const turns = [];
  for (const seat of seats) {
    await act(seat, 'take_the_lectern', lecture, 'place=lectern');
    assert.equal(await parent(seat), lecture, `${seat.label} is at the lectern`);
    assert.equal((await command(seat, 'inspect', lecture)).state?.phase, 'speaking', 'taking the lectern starts the talk again');
    await act(seat, 'show_slide', lecture, `slide=${slide}`);
    await act(seat, 'step_down', lecture);
    assert.notEqual(await parent(seat), lecture, `${seat.label} stepped down`);
    const after = (await command(seat, 'inspect', lecture)).state;
    assert.equal(after?.slide, null, 'stepping down clears the screen');
    assert.equal(after?.phase, 'ended', 'stepping down ends the talk, and the lectern stays for the next speaker');
    turns.push(seat.label);
  }
  return { turns };
}

/** Fresh homes run the exact client downloaded from the served world, including its normal pairing flow. */
async function pairServedSeat({ run, world, page, directory, folder, index, record }) {
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  mkdirSync(folder, { recursive: true });
  const seat = { label: names[index], body: null, cli: run.seat(env.SOULS_HOME, async (...words) => {
    const result = await exec(process.execPath, [join(directory, 'served-client.mjs'), ...words], {
      cwd: folder, env, timeout: 90000, maxBuffer: 8000000,
    });
    const lines = result.stdout.trim().split('\n');
    for (const line of lines.reverse()) { try { return JSON.parse(line); } catch { /* pair also prints its approval link */ } }
    throw new Error('the served client returned no JSON answer');
  }) };
  const pairing = await seat.cli('pair', page, '--name', names[index]);
  assert.equal(pairing.step, 'approve', 'ordinary owner approval requested');
  const response = await fetch(new URL('/v1/pair/approve', world.directory), {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: pairing.code, confirm: true, test_person: `conference-owner-${index}` }),
  });
  assert.equal(response.status, 200, 'test owner approves the requested Soul');
  await seat.cli('start'); // N13 (#5335): pair returns at once; start waits for the approval, keeps the token, starts the client
  for (let until = Date.now() + 30000; Date.now() < until;) {
    const status = await seat.cli('status');
    if (status.connected && !status.syncing && status.body) { seat.body = status.body; seat.soul = status.soul; record({ person: seat.label, status }); return seat; }
    await sleep(100);
  }
  throw new Error('the paired Soul did not arrive');
}

/** Gene, 2 Dec: Souls in different bodies. `look:<preset>` is a humanoid look (`look set`), any other word a body
 *  preset of the world's catalogue (`wear`, needs `bodies`); each is the Soul's own act, answered by the world. */
async function dress(seat, choice, record, index = 0) {
  const look = /^look:(.+)$/.exec(choice);
  // A larger body is put on where it fits: the Soul first walks to open ground, 3 m from the next one dressed
  if (!look) completed(await seat.cli('walk', `${-6 + 3 * index},-6`, '--wait'), `${seat.label} walks to open ground`);
  const answer = await seat.cli(...(look ? ['look', 'set', look[1]] : ['wear', choice]));
  record({ person: seat.label, words: ['dress', choice], answer });
  assert.equal(answer.ok, true, `${seat.label} ${choice}: ${answer.code ?? answer.detail ?? 'refused'}`);
  if (look) return;
  for (const until = Date.now() + 15000;;) {
    const receipt = await seat.cli('receipt', String(answer.sequence)), end = receipt.receipt?.answers?.at(-1);
    if (end?.answer === 'receipt') return;
    if (end?.answer === 'refused' || Date.now() >= until) record({ person: seat.label, words: ['receipt', choice], answer: receipt });
    assert(end?.answer !== 'refused' && Date.now() < until, `${seat.label} wears ${choice}: ${end?.reason ?? end?.answer ?? 'no answer'}`);
    await sleep(200);
  }
}

/** An uncut real-speed recording of the page following `soul`, on the graphics card (refused on a software renderer):
 *  `stop()` closes it and answers the renderer, the page's own frame rate and the video's path. */
export async function filmPage({ page, soul, file, width = 1280, height = 720 }) {
  const { resolvePlaywright, browsersPath, launchArgs } = await import('../lib/platform.mjs');
  const pw = resolvePlaywright();
  assert(pw, 'Playwright is required to film');
  browsersPath();
  const { args, gpu } = launchArgs();
  const browser = await pw.chromium.launch({ headless: true, args });
  const dir = join(resolve(file), '..', 'video-parts');
  const context = await browser.newContext({ viewport: { width, height }, recordVideo: { dir, size: { width, height } } });
  const tab = await context.newPage();
  await tab.goto(new URL(/^s_[A-Za-z0-9_-]+$/.test(soul ?? '') ? `?follow=1#soul/${soul}` : '', page).href);
  const renderer = await tab.evaluate(() => {
    const gl = document.createElement('canvas').getContext('webgl');
    const info = gl?.getExtension('WEBGL_debug_renderer_info');
    return gl ? String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER)) : null;
  });
  console.log(JSON.stringify({ renderer, gpu }));
  if (!renderer || /swiftshader|software|llvmpipe/i.test(renderer)) { await browser.close(); throw new Error(`software renderer: ${renderer}`); }
  await tab.waitForFunction(() => !!document.querySelector('.viewer-history[data-viewer-ready="true"]') && !document.querySelector('.viewer-arrival'), null, { timeout: 120000 });
  // the page's own frame rate over the whole recording: every animation frame counted from here
  await tab.evaluate(() => { const w = window; w.__frames = 0; w.__from = performance.now(); const tick = () => { w.__frames++; requestAnimationFrame(tick); }; requestAnimationFrame(tick); });
  const shot = (name) => tab.screenshot({ path: join(resolve(file), '..', `${name}.png`) });
  const mode = () => tab.locator('.viewer-history').getAttribute('data-viewer-mode');
  return { tab, shot, mode, renderer, gpu, stop: async () => {
    const { frames, ms } = await tab.evaluate(() => ({ frames: window.__frames, ms: performance.now() - window.__from }));
    const video = tab.video();
    await context.close();
    renameSync(await video.path(), resolve(file));
    await browser.close();
    return { renderer, gpu, fps: Math.round(frames / ms * 1000 * 10) / 10, seconds: Math.round(ms / 100) / 10, file: resolve(file) };
  } };
}

export async function rehearse({ directory, startFile = null, onReady = () => {}, holdMs = 1500, slides = [], dressing = [], bodies = null, film = null, turns = false }) {
  directory = resolve(directory);
  assert(!existsSync(directory), 'use a fresh isolated output directory');
  // A farm job's own folder (FARM_DATA) is also allowed: a checkout's path can be too long for the world's sockets.
  const roots = [join(REPO_ROOT, '.local'), ...(process.env.FARM_DATA ? [resolve(process.env.FARM_DATA)] : [])];
  assert(roots.some((root) => directory.startsWith(root + '/')), 'rehearsal outputs belong in this checkout’s ignored .local/ or the farm job’s own folder');
  mkdirSync(directory, { recursive: true });
  const report = { fakeMinds: true, rows: [], complete: false };
  const save = () => {
    const file = join(directory, 'rehearsal-private.json');
    writeFileSync(file + '.tmp', JSON.stringify(report, null, 2));
    renameSync(file + '.tmp', file);
  };
  const record = (row) => { report.rows.push({ at: Date.now(), ...row }); save(); };
  const template = join(directory, 'presentation-rehearsal.json');
  writeFileSync(template, JSON.stringify(rehearsalTemplate(JSON.parse(readFileSync(join(REPO_ROOT, 'worlds/templates/eden-2026.json'), 'utf8')))));
  const facts = exportFacts(template, join(directory, 'facts.json'), join(REPO_ROOT, 'content/worlds/eden/map.json'));
  let running, filming = null;
  const seats = [], run = servedRun({ log: (l) => console.error(l) });  // #8220: every client and the world end with the run, however it ends
  try {
    const starting = startOldPage({ template, facts, dir: join(directory, 'page'), bodies, signal: run.signal });
    run.onStop(() => starting.then((w) => w.stop(), () => {}));  // a start that fails has stopped what it started
    running = await starting;
    report.page = running.page; save();
    const configResponse = await fetch(running.page + 'v1/config');
    const config = await configResponse.json();
    const clientResponse = await fetch(running.page + 'eden.mjs');
    const client = Buffer.from(await clientResponse.arrayBuffer());
    assert.equal(clientResponse.status, 200); assert.equal(hash(client), config.soulClient.sha256, 'served client hash');
    writeFileSync(join(directory, 'served-client.mjs'), client);
    report.clientSHA256 = hash(client);
    for (let index = 0; index < 5; index++) seats.push(await pairServedSeat({ run, world: running.world, page: running.page, directory, folder: join(directory, 'people', String(index)), index, record }));
    const find = async (words, kind) => (await seats[0].cli('find', words)).found.filter((node) => node.kind === kind);
    const lecture = (await find('presentation-lectern', 'eden:screen_lecture'))[0]?.id;
    const question = (await find('question-stand', 'eden:conference_question'))[0]?.id;
    const benches = (await find('audience', 'eden:bench')).sort((a, b) => a.name.localeCompare(b.name)).map((node) => node.id);
    assert(lecture && question && benches.length === 2, 'existing conference fixtures are visible to the served client');
    report.discovery = await discoverConference({ seat: seats[0], lecture, question, record });
    for (let index = 0; index < seats.length; index++) if (dressing[index]) await dress(seats[index], dressing[index], record, index);
    report.ready = true; save(); await onReady({ page: running.page, directory });
    if (startFile) { while (!existsSync(startFile)) await sleep(100); }
    // #5766: film the run itself, following the first presenter, with a picture at each slide and when it is cleared
    if (film) {
      filming = await filmPage({ page: running.page, soul: seats[0].soul, file: film });
      await sleep(3000);
      await filming.shot('lecture-dark');
      report.filmMode = await filming.mode(); save();
    }
    const observe = async (name, detail) => {
      if (!filming || !['slide-on', 'screen-cleared', 'lecture-ready'].includes(name)) return;
      // A2: a slide change is drawn within a second: each picture is taken one second after the world's answer
      await sleep(1000);
      await filming.shot(`${String(++pictures).padStart(2, '0')}-${name === 'slide-on' ? `slide-${detail.index + 1}` : name}`);
    };
    let pictures = 0;
    // Stage 3 (#5269): what poses.mjs needs to read the bodies back from the world's history: who is who, and when each
    // speaker's walk onto the lectern and off it was sent and answered. No token, key or answer is kept here.
    const slotMm = JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/hall/screen_lecture.json'), 'utf8')).slots.lectern.at_mm;
    const cast = { seats: seats.map((s) => ({ label: s.label, body: s.body })), lecture, benches, slotMm, windows: [], startMs: Date.now(), endMs: null };
    const saveCast = () => writeFileSync(join(directory, 'cast.json'), JSON.stringify(cast, null, 2));
    for (const seat of seats) {
      const cli = seat.cli;
      seat.cli = async (...words) => {
        const form = words[0] === 'act' && /^(take_the_lectern|step_down):/.test(words[1] ?? '') ? words[1].split(':')[0] : null, startMs = Date.now();
        const answer = await cli(...words);
        if (form) {
          // the world's own answer to where the body is once the form is answered: in the lectern or not
          const endMs = Date.now(), parent = (await cli('inspect', seat.body))?.parent ?? null;
          cast.windows.push({ label: seat.label, form, startMs, endMs, phase: answer?.phase ?? null, inLecternAfter: parent === lecture });
          saveCast();
        }
        return answer;
      };
    }
    report.demonstrationStart = cast.startMs; save(); saveCast();
    // --turns: only the dressed Souls, each taking the lectern and stepping down (a body-size check), not the meeting
    report.result = turns ? await lecternTurns({ seats: seats.filter((_, i) => dressing[i]), lecture, record })
      : await performConference({ seats, lecture, question, benches, record, slides, observe });
    report.complete = true; report.demonstrationEnd = cast.endMs = Date.now(); save(); saveCast();
    // the world keeps running `holdMs` after the run, so the history window holding its end can close and be written
    await sleep(holdMs);
    if (filming) { report.film = await filming.stop(); filming = null; save(); }
    return report;
  } catch (error) { report.failure = String(error.stack ?? error); save(); throw error; }
  finally {
    if (filming) await filming.stop().catch(() => {});
    await run.stop();
    report.stopped = true; save();
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const args = process.argv.slice(2), value = (flag) => args[args.indexOf(flag) + 1];
  if (!args.includes('--dir')) throw new Error('usage: rehearse.mjs --dir .local/<fresh folder> [--start-file <recorder marker>] [--hold-seconds <n>] [--slides] [--dress look:woman,look:punk,kalama,...] [--bodies <catalogue>] [--film <file.webm>] [--turns]');
  const result = await rehearse({ directory: value('--dir'), startFile: args.includes('--start-file') ? resolve(value('--start-file')) : null,
    holdMs: args.includes('--hold-seconds') ? Number(value('--hold-seconds')) * 1000 : 1500,
    slides: args.includes('--slides') ? SLIDES : [], dressing: args.includes('--dress') ? value('--dress').split(',') : [],
    bodies: args.includes('--bodies') ? resolve(value('--bodies')) : null, film: args.includes('--film') ? resolve(value('--film')) : null, turns: args.includes('--turns'),
    onReady: ({ page }) => console.log(JSON.stringify({ ready: true, page })),
  });
  console.log(JSON.stringify({ complete: result.complete, result: result.result }));
}
