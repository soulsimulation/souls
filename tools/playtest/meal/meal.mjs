#!/usr/bin/env node
// A three-Soul camp meal using existing entries and each Soul's own served client. Cook and ladle are waits with
// quantity changes, not stirring or pouring animations. The sink wash spends water; soup bowls have no dirt field.
//
//   node tools/playtest/meal/meal.mjs scene --dir .local/meal
//   node tools/playtest/meal/meal.mjs run --page <old-page world URL> --directory <directory URL>
//     --gateway <gateway WebSocket URL> --world-page <native world URL> --world dev --dir .local/meal-run --pkg <replica package>
//
// Start the generated template/facts with arena/new-engine/old-page.mjs. On a farm set V2_BIN to an existing release
// build; this helper never invokes cargo. Output contains private local transport details and is never published raw.
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { execFile, execFileSync } from 'node:child_process';
import { promisify } from 'node:util';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { defOf } from '../../entry/look.mjs';
import { pairSeat, lastJson } from '../arena/new-engine/seat.mjs';
import { servedRun } from '../lib/served-run.mjs';

export const ENTRIES = ['food/camp_soup_pot', 'food/soup_bowl', 'kitchen/sink', 'furniture/table', 'seating/chair'];
export const LABELS = ['cook', 'server', 'diner'];
export const CAMERA = { eye: [7, 5, 9], at: [0, 0.8, 1.5] };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const execute = promisify(execFile);
const TABLE_PHYSICAL = JSON.parse(readFileSync(join(REPO_ROOT, 'packages/world-compiler/src/core-kit/furniture.json'), 'utf8')).find((d) => d.name === 'core-table');

/** Existing entry shapes, state defaults and declared slots; the scene adds no action or changed kind meaning. */
export function sceneOf(entries) {
  const definitions = entries.map((entry, i) => {
    const def = defOf(entry);
    if (!def) throw new Error(`no existing shape for ${entry.kind}`);
    def.name = `meal-${entry.kind.split(':')[1].replaceAll('_', '-')}`;
    def.slots = Object.entries(entry.slots ?? {}).map(([id, s]) => ({ id, kind: s.admits === 'body' ? 'seat' : 'shelf',
      p: s.at_mm.map((x) => x / 1000), yaw: (s.yaw_mdeg ?? 0) * Math.PI / 180000,
      accepts: {}, capacity: s.most, ...(s.admits === 'body' ? { height: s.at_mm[1] / 1000 } : {}) }));
    // The gallery shape omits physical surface metadata: retain the canonical table's existing top slot/components.
    // This adds no collider and does not repair the observed body/tabletop intersection.
    if (entry.kind === 'eden:table') {
      def.components = structuredClone(TABLE_PHYSICAL.components);
      def.slots.push(...structuredClone(TABLE_PHYSICAL.slots).filter((s) => !def.slots.some((own) => own.id === s.id)));
    }
    return { entry, def, ref: `${def.name}@1`, i };
  });
  const [pot, bowl, sink, table, chair] = definitions;
  return {
    template: { schema: 'genesis/1', name: 'Shared camp meal', constants: { extent: 80, ground: 'land' }, batches: [{ note: 'Existing kitchen and dining shapes', ops: [
      ...definitions.map(({ def }) => ({ op: 'define', def })),
      { op: 'place', def: pot.ref, name: 'soup-pot', tmp: '$pot', p: [-3, 0] },
      { op: 'place', def: bowl.ref, name: 'meal-bowl', in: { parent: '$pot', slot: 'shelf' }, p: [0, 0, 0] },
      { op: 'place', def: sink.ref, name: 'wash-sink', p: [3, 0] },
      { op: 'place', def: table.ref, name: 'meal-table', p: [0, 3] },
      { op: 'place', def: chair.ref, name: 'diner-chair', p: [0, 4.45], r: Math.PI },
    ] }] },
    map: { format: 'souls-world-map/1', rows: definitions.map(({ entry, ref }) => ({ def: ref, entry: entry.kind, kind: entry.kind })) },
  };
}

/** Tracked boot template: existing canonical sink/table/chair, and unchanged authored pot/bowl pictures. */
export function mealTemplate(entries) {
  const { template, map } = sceneOf(entries);
  const refs = new Map(map.rows.map(row => [row.def, `core/${row.entry.split(':')[1]}@1`]));
  const food = new Map(entries.filter(e => ['eden:camp_soup_pot', 'eden:soup_bowl'].includes(e.kind))
    .map(e => [`meal-${e.kind.split(':')[1].replaceAll('_', '-')}`, `core-${e.kind.split(':')[1]}`]));
  template.description = 'One cook, one server and one diner; the same bowl has two portions, then one, then none.';
  template.batches[0].ops = template.batches[0].ops.flatMap(op => {
    if (op.op === 'define') return food.has(op.def.name) ? [{ ...op, def: { ...op.def, name: food.get(op.def.name) } }] : [];
    return [{ ...op, def: refs.get(op.def) }];
  });
  return template;
}

export function writeScene(dir) {
  mkdirSync(dir, { recursive: true });
  const entries = ENTRIES.map((p) => JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds', p + '.json'), 'utf8')));
  const scene = sceneOf(entries), template = join(dir, 'meal.json'), map = join(dir, 'meal-map.json'), facts = join(dir, 'meal.facts.json');
  writeFileSync(template, JSON.stringify(scene.template)); writeFileSync(map, JSON.stringify(scene.map));
  execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/import-eden/export/export.ts'), '--template', template, '--map', map, '--out', facts], { cwd: REPO_ROOT, stdio: ['ignore', 'pipe', 'pipe'] });
  return { template, map, facts };
}

/** Use only a thing learned from this Soul's current copy; no template id is treated as a native node id. */
export function foundId(answer, name) {
  const rows = (answer.found ?? []).filter((r) => r.name === name);
  if (rows.length !== 1) throw new Error(`find ${name}: expected one named thing, got ${rows.length}`);
  if (typeof rows[0].id !== 'string' || !rows[0].id) throw new Error(`find ${name}: missing public id`);
  return rows[0].id;
}
export function requireDone(answer, step) {
  if (answer.ok !== true || answer.phase !== 'done') throw Object.assign(new Error(`${step}: ${answer.code ?? answer.reason ?? answer.phase ?? 'no completed receipt'}`), { answer, step });
  return answer;
}
export function requireField(answer, field, expected, step) {
  const read = answer.state?.[field] ?? answer.fields?.[field];
  // Captured entry defaults may be integer 0/1 in inspect; changed fields may be actual booleans.
  const actual = typeof expected === 'boolean' && (read === 0 || read === 1) ? read === 1 : read;
  if (actual !== expected) throw Object.assign(new Error(`${step}: ${field} expected ${expected}, got ${JSON.stringify(actual)}`), { answer, step });
}

/** The public inspect reply teaches the act word and named arguments, without client implementation imports. */
export function mealOffer(answer, name, args = {}) {
  const offer = answer.offers?.find((o) => o.name === name);
  if (!offer || typeof offer.act !== 'string') throw new Error(`meal discovery: missing ${name} offer`);
  for (const key of Object.keys(args)) {
    if (offer.params?.[key]?.type !== 'thing') throw new Error(`meal discovery: ${name} needs a public thing parameter ${key}`);
  }
  return [offer.act, ...Object.entries(args).map(([key, value]) => `${key}=${value}`)];
}

/** A declared part is a named point, not a thing id or an invented closed-list selector. */
export function meetingOffer(answer, position) {
  const offer = answer.offers?.find(o => o.name === 'meet');
  if (!['serving_side', 'diner_side'].includes(position) || typeof offer?.act !== 'string'
    || offer.params?.position?.type !== 'part') throw new Error('meal discovery: meet needs a public part parameter position');
  if (!answer.card?.includes(`position=serving_side`) || !answer.card.includes('diner_side')) throw new Error('meal discovery: card must name both meeting positions');
  return [offer.act, `position=${position}`];
}

/** The ordinary query applies its radius to unrounded composed positions, before displaying metres. */
export function requireMeetingRange(answer, serverBody, dinerBody) {
  const row = answer.answers?.[0], matches = row?.found?.filter(r => r.id === serverBody);
  if (answer.ok !== true || row?.near?.id !== dinerBody || row.near.within !== 1.5
    || !Array.isArray(matches) || matches.length !== 1 || !Number.isFinite(matches[0].metres)
    || matches[0].metres < 0 || matches[0].metres > 1.5) throw Object.assign(new Error('meal meeting: known server not confirmed within give range'), { answer });
  return answer;
}

/** Each role reads its own public copy before acting; cards describe responsibilities, offers supply syntax. */
export async function discoverMeal({ seats, record }) {
  const names = ['soup-pot', 'meal-bowl', 'wash-sink', 'meal-table', 'diner-chair'];
  const discovery = {};
  for (const seat of seats) {
    const help = await record(seat, 'discover commands', 'help');
    for (const command of ['look', 'find', 'inspect', 'can', 'act', 'give', 'receipt', 'events', 'wait', 'query']) {
      if (!help.commands?.includes(command)) throw new Error(`meal discovery: missing ${command} command`);
    }
    const look = await record(seat, 'look before meal', 'look');
    if (look.ok !== true) throw new Error('meal discovery: look failed');
    const things = {};
    for (const name of names) {
      const id = foundId(await record(seat, `find ${name}`, 'find', name), name);
      const answer = await record(seat, `discover ${name}`, 'inspect', id);
      if (answer.ok !== true || answer.id !== id || typeof answer.card !== 'string') throw new Error(`meal discovery: missing public card for ${name}`);
      things[name] = answer;
    }
    mealOffer(things['soup-pot'], 'cook'); mealOffer(things['soup-pot'], 'ladle', { bowl: things['meal-bowl'].id });
    meetingOffer(things['soup-pot'], 'serving_side'); meetingOffer(things['soup-pot'], 'diner_side');
    mealOffer(things['meal-bowl'], 'take'); mealOffer(things['meal-bowl'], 'bite');
    if (things['meal-bowl'].offers.find((o) => o.name === 'bite').who !== 'holder') throw new Error('meal discovery: bite must name the holder');
    mealOffer(things['wash-sink'], 'turn_on'); mealOffer(things['wash-sink'], 'turn_off');
    mealOffer(things['wash-sink'], 'wash', { thing: things['meal-bowl'].id });
    mealOffer(things['diner-chair'], 'sit');
    discovery[seat.label] = { things, responsibility: {
      cook: 'Cook once; confirm six soup units and clear the serving point.',
      server: 'Ladle two units; take the bowl and meet at serving_side before offering it.',
      diner: 'Meet at diner_side; confirm the server nearby; accept, sit and bite twice; wash and return the bowl.',
    }[seat.label] };
  }
  return discovery;
}

/** A sent sequence is not success: only the last authoritative receipt can finish a non-act command. */
export function terminalReceipt(answer) {
  const last = answer.receipt?.answers?.at(-1);
  if (!last || !['receipt', 'refused', 'ended'].includes(last.answer)) return null;
  return { ...answer, ok: last.answer === 'receipt', phase: last.answer === 'receipt' ? 'done' : last.answer, code: last.reason, detail: last.detail };
}

/** One isolated home per role, paired normally, then the exact client served by the world drives every command. */
export async function servedSeats({ served, world, page, dir, pkg }) {
  const source = await fetch(new URL('eden.mjs', page)).then(async (r) => { if (!r.ok) throw new Error(`served client ${r.status}`); return r.text(); });
  const seats = [];
  for (const label of LABELS) {
    served.home(join(dir, label, '.souls'), () => {});  // #8220: a seat that fails while it pairs is ended too, by its pid
    const seat = await served.starting(pairSeat({ world, dir, label, name: label[0].toUpperCase() + label.slice(1), pkg }));
    const client = join(seat.folder, 'eden.mjs'); writeFileSync(client, source);
    const run = served.seat(seat.home, async (...words) => {
      const start = Date.now(), r = await execute(process.execPath, [client, ...words, '--soul', seat.soul], { cwd: seat.folder,
        env: { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: seat.home, SOULS_REPLICA_PKG: pkg, BRAIN_MODE: 'fake' }, timeout: 120000, maxBuffer: 8e6 });
      const answer = lastJson(r.stdout) ?? { ok: false, code: 'not-json' };
      appendFileSync(join(dir, 'meal-commands-private.jsonl'), JSON.stringify({ label, start, ms: Date.now() - start, words, answer }) + '\n');
      return answer;
    });
    seats.push({ ...seat, run });
  }
  return seats;
}

/** Fail on the first refusal or missing quantity/ownership proof; never use creator edits to repair the scene. */
export async function meal({ seats, report, log = () => {}, observe = async () => {}, endpoint = 'full' }) {
  if (!['full', 'empty-bowl-risen'].includes(endpoint)) throw new Error('unknown meal endpoint');
  const [cook, server, diner] = seats;
  const record = async (seat, label, ...words) => { const a = await seat.run(...words); report.steps.push({ role: seat.label, label, answer: a }); log(`${seat.label}: ${label} -> ${a.phase ?? (a.ok ? 'ok' : a.code)}`); return a; };
  const act = async (seat, label, ...words) => requireDone(await record(seat, label, 'act', ...words, '--wait'), label);
  for (const seat of seats) {
    const status = await record(seat, 'arrival status', 'status');
    if (status.ok !== true) throw Object.assign(new Error(`arrival status: ${status.code ?? 'failed read'}`), { answer: status, step: 'arrival status' });
    if (!status.in_world || !status.body) await act(seat, 'join', 'life:join');
  }
  const discovery = await discoverMeal({ seats, record });
  report.discovery = discovery;
  const ids = Object.fromEntries(Object.entries(discovery.cook.things).map(([name, thing]) => [name, thing.id]));
  for (const seat of seats) for (const [name, thing] of Object.entries(discovery[seat.label].things)) {
    if (thing.id !== ids[name]) throw new Error(`meal discovery: roles disagree on ${name}`);
  }
  const words = (seat, name, form, args) => mealOffer(discovery[seat.label].things[name], form, args);
  const use = (seat, label, name, form, args) => act(seat, label, ...words(seat, name, form, args));
  const inspect = async (seat, name) => {
    const answer = await record(seat, `inspect ${name}`, 'inspect', ids[name]);
    if (answer.ok !== true || answer.id !== ids[name]) throw new Error(`inspect ${name}: missing exact object readback`);
    return answer;
  };
  const before = await inspect(cook, 'soup-pot');
  for (const [field, expected] of Object.entries({ soup: 0, vegetables: 3, water: 1500, fuel: 1, cooked: false })) requireField(before, field, expected, 'raw pot');
  const tooSoon = await record(server, 'cannot ladle raw soup', 'can', ...words(server, 'soup-pot', 'ladle', { bowl: ids['meal-bowl'] }));
  if (tooSoon.can !== 'no' || tooSoon.reason !== 'field_differs' || tooSoon.current !== true) throw new Error('raw soup: expected a current state refusal');
  await use(cook, 'cook (ten-second wait)', 'soup-pot', 'cook');
  const cooked = await inspect(cook, 'soup-pot');
  for (const [field, expected] of Object.entries({ soup: 6, vegetables: 0, water: 0, fuel: 0, cooked: true })) requireField(cooked, field, expected, 'cooked pot');
  await use(cook, 'leave the serving point', 'meal-table', 'walk');
  const recovered = await record(server, 'ladle available after cooking', 'can', ...words(server, 'soup-pot', 'ladle', { bowl: ids['meal-bowl'] }));
  // The ordinary client cannot inspect hands locally. Unknown is not a refusal or proof of recovery.
  if (recovered.ok !== true || !(recovered.can === 'yes' || recovered.can === 'unknown' && recovered.why === 'not-seen:no_free_hand')) throw new Error('cooked soup: ladle has not recovered');
  const ladled = await use(server, 'ladle two units (four-second wait)', 'soup-pot', 'ladle', { bowl: ids['meal-bowl'] });
  const servedPot = await inspect(server, 'soup-pot'), filledBowl = await inspect(server, 'meal-bowl');
  requireField(servedPot, 'soup', 4, 'served pot'); requireField(filledBowl, 'soup', 2, 'filled bowl');
  report.recovery = { before: tooSoon, after: recovered, action: words(cook, 'soup-pot', 'cook'),
    authoritative: { ladled, pot: servedPot, bowl: filledBowl } };
  await use(server, 'approach bowl', 'meal-bowl', 'walk');
  await use(server, 'take filled bowl', 'meal-bowl', 'take');
  const serverBody = (await record(server, 'body before offering', 'status')).body;
  const servingBowl = await inspect(server, 'meal-bowl');
  if (!serverBody || servingBowl.parent !== serverBody) throw new Error('filled bowl is not parented to the server');
  requireField(servingBowl, 'soup', 2, 'same filled bowl');
  await observe({ phase: 'server-held', soup: 2, bowl: servingBowl, holder: serverBody, role: server.label });
  const dinerBody = (await record(diner, 'body', 'status')).body;
  if (!dinerBody) throw new Error('diner body is not known');
  await act(server, 'meet at server side', ...meetingOffer(discovery.server.things['soup-pot'], 'serving_side'));
  await act(diner, 'meet at diner side', ...meetingOffer(discovery.diner.things['soup-pot'], 'diner_side'));
  const meeting = requireMeetingRange(await record(diner, 'confirm known server within give range', 'query',
    JSON.stringify([{ find: 'Server', near: 'me', within: 1.5 }])), serverBody, dinerBody);
  report.meeting = { server: serverBody, diner: dinerBody, query: meeting };
  const prior = await record(diner, 'read prior invitations', 'events');
  if (prior.ok !== true) throw new Error('prior invitations read failed');
  const oldOffers = new Set((prior.events ?? []).filter(e => e.kind === 'give').map(e => e.offer));
  requireDone(await record(server, 'offer bowl', 'give', ids['meal-bowl'], '--to', dinerBody, '--wait'), 'offer bowl');
  let offer;
  for (let n = 0; n < 10 && !offer; n++) {
    const answer = await record(diner, 'read bowl offer', 'wait', '1');
    if (answer.ok !== true) throw new Error('read bowl invitation failed');
    const events = answer.events ?? [];
    offer = events.find(e => e.kind === 'give' && e.what === 'offered' && typeof e.offer === 'string' && e.offer
      && !oldOffers.has(e.offer) && e.thing === ids['meal-bowl'] && e.from_id === serverBody)?.offer;
    if (offer && events.some(e => e.kind === 'give' && e.offer === offer && ['declined', 'expired', 'ended', 'withdrawn'].includes(e.what))) throw new Error('bowl invitation no longer available');
  }
  if (!offer) throw new Error('give offer not observed by diner');
  requireDone(await record(diner, 'accept bowl', 'give', 'accept', offer, '--wait'), 'accept bowl');
  const heldBowl = await inspect(diner, 'meal-bowl');
  if (heldBowl.parent !== dinerBody) throw new Error('accepted bowl is not parented to the diner');
  requireField(heldBowl, 'soup', 2, 'accepted filled bowl');
  await observe({ phase: 'diner-held', soup: 2, bowl: heldBowl, holder: dinerBody, role: diner.label });
  await use(diner, 'carry bowl to chair', 'diner-chair', 'walk');
  const sitting = await record(diner, 'sit holding bowl', 'act', ...words(diner, 'diner-chair', 'sit'), '--wait');
  if (sitting.ok !== true || sitting.phase !== 'done') {
    const receipt = sitting.receipt, refusal = receipt?.answers?.at(-1), hint = receipt?.try;
    const offered = discovery.diner.things['diner-chair'].offers.find(o => o.name === 'pull_out');
    const recoverable = sitting.phase === 'refused' && sitting.reason === 'souls:no-way'
      && refusal?.answer === 'refused' && refusal.reason === 'souls:no-way' && receipt.target === ids['diner-chair']
      && hint?.name === 'pull_out' && hint.act === offered?.act && typeof offered?.act === 'string'
      && offered.act.endsWith(':' + ids['diner-chair']);
    if (!recoverable) requireDone(sitting, 'sit holding bowl');
    const pulledOut = await act(diner, 'pull out the refused chair', hint.act);
    const resat = await use(diner, 'retry sit holding bowl once', 'diner-chair', 'sit');
    report.chairRecovery = { refused: sitting, pulledOut, resat };
  }
  const seatedBowl = await inspect(diner, 'meal-bowl');
  requireField(seatedBowl, 'soup', 2, 'seated full bowl');
  if (seatedBowl.parent !== dinerBody) throw new Error('seated bowl left the diner');
  await observe({ phase: 'seated', soup: 2, bowl: seatedBowl, holder: dinerBody, role: diner.label });
  for (const expected of [1, 0]) {
    await use(diner, 'consume one soup unit', 'meal-bowl', 'bite');
    const consumed = await inspect(diner, 'meal-bowl');
    requireField(consumed, 'soup', expected, 'bowl consumed');
    if (consumed.parent !== dinerBody) throw new Error('consumed bowl left the diner');
    await observe({ phase: 'bitten', soup: expected, bowl: consumed, holder: dinerBody, role: diner.label });
  }
  await act(diner, 'rise holding empty bowl', 'rise');
  const risenBowl = await inspect(diner, 'meal-bowl');
  requireField(risenBowl, 'soup', 0, 'risen empty bowl');
  if (risenBowl.parent !== dinerBody) throw new Error('risen bowl left the diner');
  await observe({ phase: 'risen', soup: 0, bowl: risenBowl, holder: dinerBody, role: diner.label });
  if (endpoint === 'empty-bowl-risen') {
    report.complete = false; report.portionComplete = true; report.diagnosticOnly = true;
    report.bowlIdentity = { id: ids['meal-bowl'], server: serverBody, diner: dinerBody, heldBy: dinerBody };
    report.quantities = { cooked: 6, remaining: 4, eaten: 2 };
    report.limitations = ['Reduced payload diagnostic: washing and table return were not attempted.', 'Holding, consumption, grounding and clearance need actual-page qualification.', 'Fixed composition is not independent-agent collaboration.'];
    return report;
  }
  await use(diner, 'carry empty bowl to sink', 'wash-sink', 'walk');
  await use(diner, 'turn on tap', 'wash-sink', 'turn_on');
  const water = await inspect(diner, 'wash-sink');
  await use(diner, 'wash same held bowl', 'wash-sink', 'wash', { thing: ids['meal-bowl'] });
  requireField(await inspect(diner, 'wash-sink'), 'water', (water.state?.water ?? water.fields?.water) - 1000, 'wash water used');
  const washedBowl = await inspect(diner, 'meal-bowl');
  if (washedBowl.parent !== dinerBody) throw new Error('washed bowl left the diner');
  requireField(washedBowl, 'soup', 0, 'same washed empty bowl');
  await use(diner, 'turn off tap', 'wash-sink', 'turn_off');
  requireField(await inspect(diner, 'wash-sink'), 'running', false, 'tap left off');
  await use(diner, 'return empty bowl to table', 'meal-table', 'walk');
  const setDown = await record(diner, 'set down empty bowl', 'set-down', ids['meal-bowl'], 'on', ids['meal-table']);
  if (setDown.ok === false || !Number.isInteger(setDown.sequence)) throw new Error('set-down sent no sequence');
  let finished = null;
  for (let n = 0; n < 40 && !finished; n++) {
    finished = terminalReceipt(await record(diner, 'read set-down receipt', 'receipt', String(setDown.sequence)));
    if (!finished) await sleep(100);
  }
  requireDone(finished ?? {}, 'set down empty bowl');
  const finalBowl = await inspect(diner, 'meal-bowl');
  if (finalBowl.parent !== ids['meal-table']) throw new Error('empty bowl was not left on the meal table');
  requireField(finalBowl, 'soup', 0, 'empty bowl returned');
  requireField(await inspect(cook, 'soup-pot'), 'soup', 4, 'food conserved');
  report.bowlIdentity = { id: ids['meal-bowl'], server: serverBody, diner: dinerBody, returnedTo: finalBowl.parent };
  report.quantities = { cooked: 6, remaining: 4, eaten: 2, washWaterUsed: 1000 };
  report.complete = true; report.limitations = ['Cook and ladle contain waits, with no stir/pour moves.', 'The sink wash spends water but soup bowls have no persistent dirt/clean state.', 'Natural holding, consumption and furniture clearance require the accompanying actual-page review.', 'This scripted rehearsal does not establish independent agent collaboration.'];
  return report;
}

export async function main(args = process.argv.slice(2)) {
  const command = args.shift(), opt = (name) => { const i = args.indexOf('--' + name); return i < 0 ? undefined : args[i + 1]; }, dir = resolve(opt('dir') ?? '.local/meal');
  if (command === 'scene') { console.log(JSON.stringify(writeScene(dir))); return; }
  if (command !== 'run') throw new Error('scene --dir, or run --page --directory --gateway --world --dir --pkg');
  mkdirSync(dir, { recursive: true });
  const world = { world: opt('world') ?? 'dev', page: opt('world-page') ?? opt('page'), directory: opt('directory'), gateway: opt('gateway') }, pkg = resolve(opt('pkg'));
  const report = { complete: false, steps: [] }, served = servedRun({ log: (l) => console.error(l) });
  try { const seats = await servedSeats({ served, world, page: opt('page'), dir, pkg }); await meal({ seats, report, log: console.log }); }
  catch (e) { report.failure = { step: e.step, message: e.message, answer: e.answer }; process.exitCode = 1; }
  finally { await served.stop(); writeFileSync(join(dir, 'meal-report-private.json'), JSON.stringify(report, null, 2)); }
}
if (isMain(import.meta.url)) main().catch((e) => { console.error(e.message); process.exitCode = 1; });
