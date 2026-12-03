import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync, writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {gunzipSync} from 'node:zlib';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {CarriedParts, bundledEntries} from './take-parts.ts';
import {carryPageAt, carryOwnerBetween, setCarryPage, setNativeBodyEntities, type CarryPageFrame} from './carry-page.ts';
import {worldPoint} from './recorded-carry.ts';
import {V2Bridge} from './bridge.ts';
import {TICK_US} from './takes.ts';
import type {PartRec, SnapshotRec} from './source/source.ts';
import {TakePeople} from '../../../../mars/viewer/app/engine-view/take-replay.ts';
import {RecordedGaitContinuity} from '../../../../mars/viewer/app/engine-view/recorded-gait-continuity.ts';
import {setHumanGround} from '../../../../mars/viewer/app/engine-view/humans.ts';
import {templateFromGltf} from '../../../../mars/viewer/app/engine-view/people.ts';
import {CHARACTER_WIRE, CHARACTER_CLIPS} from '../../../../mars/viewer/app/engine-view/character-wire.ts';
import type {Take} from '../../../../mars/viewer/engine/take/types.ts';

type Point = readonly number[];
type Drawn = {root: Point; left?: Point; right?: Point};
type Fault = {frame: number; atUs: number; part: string; phase: string; body: string; fault: string; metres?: number};
const distance = (a: Point, b: Point) => Math.hypot(...a.map((x, i) => x - b[i]));
/** 5 cm is the task's contact limit. 10 cm in a 60 Hz frame permits a 6 m/s hand transit, four times ordinary
 * walking speed. Scale with elapsed time; 1 mm covers quantized body tracks and the palm diagnostic's rounding.
 * Thus extra samples either side of a phase boundary test a discontinuity instead of granting it a full frame. */
const CONTACT = .05, TRANSIT_SPEED = 6, QUANTIZATION = .001;

/** The oracle reads WORLD contact points from observations, never the page's target hands. `drawn` is measured
 * after production TakePeople/ HumanViews posing; supplying a correct target cannot hide a short rendered arm. */
export class CarryFrameCheck {
  frames = 0;
  contacts = 0;
  readonly loads = new Set<string>();
  readonly phases = new Set<string>();
  readonly faults: Fault[] = [];
  private previous = new Map<string, {at: number; drawn: Drawn; part: string; phase: string}>();
  private assignments = new Map<string, {load:string;phase:string}>();
  private names: (id: string) => string;
  constructor(names: (id: string) => string = id => id) { this.names = names; }
  check(page: CarryPageFrame, drawn: ReadonlyMap<string, Drawn>, byBody: ReadonlyMap<string, string>) {
    const frame = this.frames++;
    const add = (part: string, phase: string, body: string, fault: string, metres?: number) =>
      this.faults.push({frame, atUs: page.at, part: this.names(part), phase, body: this.names(body), fault,
        ...(metres === undefined ? {} : {metres})});
    for (const error of page.errors) { const split = error.indexOf(':');
      add(split < 0 ? 'recording' : error.slice(split + 1), 'unknown', 'unknown', split < 0 ? error : error.slice(0, split)); }
    // Standing loads are parented to the plan, not the crew. Independent contact states still identify their
    // assignment, so removing its observation or contact field cannot turn a held frame into an empty pass.
    for (const state of page.contactStates) {
      if(state.grips){if(state.grips.holds.length&&state.grips.phase!=='souls:released')this.assignments.set(state.crew,state.grips);else this.assignments.delete(state.crew);}
      const assigned=this.assignments.get(state.crew);
      // A crew assembling before its first accepted hold has no claimed contacts yet.
      if (assigned && (state.field === 'absent' || state.field === 'invalid'))
        add(assigned.load, assigned.phase, 'unknown', 'missing-world-contact-field');
      if (state.grips?.holds.length && state.grips.phase !== 'souls:released' && !page.observations.some(o => o.grips.crew === state.crew))
        add(state.grips.load, state.grips.phase, 'unknown', 'assignment-without-observation');
    }
    // A carried part without any grip record cannot disappear from the check merely by disappearing from
    // observations. The independent recorded parent frame still says which crew physically carries it.
    for (const [load, evidence] of Object.entries(page.evidence)) {
      const parent = evidence?.frames[0]?.record.parent;
      const crew = page.contactStates.find(c => c.crew === parent && c.members?.length);
      if (crew && !page.observations.some(o => o.grips.load === load && o.grips.phase !== 'souls:released' && o.grips.holds.length > 0))
        add(load, 'unknown', 'unknown', 'carried-load-without-world-contacts');
    }
    for (const observation of page.observations) {
      const {grips: g, pose, members} = observation;
      if (g.phase === 'souls:released') continue;
      this.loads.add(g.load); this.phases.add(g.phase);
      if (g.holds.length && !members?.length) add(g.load, g.phase, 'unknown', 'missing-crew');
      for (const hold of g.holds) if (!members?.some(m => m.body === hold.body))
        add(g.load, g.phase, hold.body, 'contact-without-membership');
      if (!pose) { add(g.load, g.phase, 'unknown', 'missing-load-pose'); continue; }
      for (const hold of g.holds) {
        const entity = byBody.get(hold.body), target = entity && page.bodies[entity], actual = entity && drawn.get(entity);
        if (!target || !actual) { add(g.load, g.phase, hold.body, 'missing-drawn-holder'); continue; }
        // Start-only raise holds do not describe the sliding contact later in the raise. Keep this missing fact
        // visible, independently of the numerical comparison; it cannot become a measured contact pass.
        // Published updates remain authoritative until replaced, including the final unchanged phase tail.
        if ((g.phase === 'souls:raise' || g.phase === 'souls:lower') && page.at > g.sinceUs &&
          observation.contactUntil === undefined && (observation.contactAt ?? g.sinceUs) <= g.sinceUs)
          add(g.load, g.phase, hold.body, 'raise-contact-track-not-published');
        for (const [side, index] of [['left', 0], ['right', 1]] as const) {
          this.contacts++;
          const palm = actual[side], point = worldPoint(pose, hold.handsUm[target.order[index]]);
          if (!palm) add(g.load, g.phase, hold.body, 'missing-' + side + '-palm');
          else { const gap = distance(palm, point); if (gap > CONTACT) add(g.load, g.phase, hold.body, side + '-contact', gap); }
        }
      }
    }
    for (const [entity, actual] of drawn) {
      const owner = page.bodies[entity], before = this.previous.get(entity);
      const part = owner?.load ?? before?.part ?? 'unheld', phase = owner?.phase ?? 'unheld';
      if (before && page.at > before.at) {
        const limit = TRANSIT_SPEED * (page.at - before.at) / 1e6 + QUANTIZATION;
        for (const key of ['root', 'left', 'right'] as const) {
          const a = before.drawn[key], b = actual[key];
          if (a && b) { const jump = distance(a, b); if (jump > limit) add(part, phase, owner?.body ?? entity, key + '-jump', jump); }
        }
      }
      this.previous.set(entity, {at: page.at, drawn: {root: [...actual.root],
        ...(actual.left ? {left: [...actual.left]} : {}), ...(actual.right ? {right: [...actual.right]} : {})}, part, phase});
    }
  }
}

function oneFrame(): CarryPageFrame {
  const grips = {crew: 'crew', load: 'board', phase: 'souls:carry', sinceUs: 0,
    holds: [{body: 'body', grip: 'point:end', gripUm: [0, 0, 0] as [number, number, number],
      handsUm: [[0, 0, 0], [0, 0, 200000]] as [[number, number, number], [number, number, number]]}]};
  return {at: 0, loads: {}, bodies: {person: {body: 'body', crew: 'crew', load: 'board', grip: 'point:end',
    phase: grips.phase, sinceUs: 0, hands: {left: [0, 0, 0], right: [0, 0, .2]}, order: [0, 1], weight: 1}},
    observations: [{grips, pose: {p: [0, 0, 0], q: [1, 0, 0, 0]}, members: [{body: 'body', soul: 'soul', role: 'side', link: 'link', intent: 'intent'}], at: 0}],
    preparations: [], contactStates: [], phaseHistory: {}, evidence: {}, errors: []};
}

test('contact oracle measures palms against published points, with frame, part and phase on each fault', () => {
  const page = oneFrame(), check = new CarryFrameCheck(), map = new Map([['body', 'person']]);
  check.check(page, new Map([['person', {root: [0, 0, 0], left: [.051, 0, 0], right: [0, 0, .2]}]]), map);
  assert.deepEqual(check.faults, [{frame: 0, atUs: 0, part: 'board', phase: 'souls:carry', body: 'body', fault: 'left-contact', metres: .051}]);
  const missing = new CarryFrameCheck(); missing.check(page, new Map(), map);
  assert.equal(missing.faults[0].fault, 'missing-drawn-holder');
});

test('jump bound scales with the frame interval, including both sides of a phase boundary', () => {
  const page = oneFrame(), check = new CarryFrameCheck(), map = new Map([['body', 'person']]);
  const drawn = new Map([['person', {root: [0, 0, 0], left: [0, 0, 0], right: [0, 0, .2]}]]);
  check.check(page, drawn, map); page.at = 16667; drawn.get('person')!.root = [.09, 0, 0]; check.check(page, drawn, map);
  assert.equal(check.faults.length, 0);
  page.at++; drawn.get('person')!.root = [.1, 0, 0]; check.check(page, drawn, map);
  assert.equal(check.faults[0].fault, 'root-jump'); assert.equal(check.faults[0].frame, 2);
});

test('held assignment on a plan cannot pass after its observation or world contact field disappears', () => {
  const page = oneFrame(), g = {...page.observations[0].grips, phase: 'souls:held'};
  page.contactStates = [{crew: g.crew, at: 0, field: 'valid', grips: g, members: page.observations[0].members}];
  page.observations = []; // No crew-parented load: standing on the plan must still be checked.
  const check = new CarryFrameCheck(); check.check(page, new Map(), new Map());
  assert.equal(check.faults[0].fault, 'assignment-without-observation');
  page.contactStates[0].field = 'absent'; page.contactStates[0].grips = null;
  check.faults.length=0;check.check(page, new Map(), new Map());
  assert.equal(check.faults[0].fault, 'missing-world-contact-field');
});

test('a crew-parented load with an empty active hold cannot pass as a contacted load',()=>{
  const page=oneFrame(),g={...page.observations[0].grips,holds:[]};
  page.observations[0].grips=g;page.bodies={};
  page.contactStates=[{crew:g.crew,at:0,field:'valid',grips:g,members:page.observations[0].members}];
  const record={id:g.load,parent:g.crew,slot:null,pos:[0,0,0] as [number,number,number],rot:[2**30,0,0,0] as [number,number,number,number],kind:'test:board',at:0};
  page.evidence[g.load]={source:'native-records',at:0,frames:[{id:g.load,record,recordAt:0,bracket:[],slotPoint:null}]};
  const check=new CarryFrameCheck();check.check(page,new Map(),new Map());
  assert(check.faults.some(f=>f.fault==='carried-load-without-world-contacts'));
  record.parent='ground';
  const supported=new CarryFrameCheck();supported.check(page,new Map(),new Map());
  assert.deepEqual(supported.faults,[],'a supported load can keep crew members after all contacts release');
});

type Recording = {format: 'carry-page-recording/1'; provenance: string; expectedLoads: number;
  entries: Record<string, unknown>; messages: ({t: 'snapshot'; s: SnapshotRec} | {t: 'part'; p: PartRec})[]};
const revive = (_: string, v: unknown) => {
  if (v && typeof v === 'object' && '$bytes' in v) return Uint8Array.from((v as {$bytes: number[]}).$bytes);
  if (v && typeof v === 'object' && '$bigint' in v) return BigInt((v as {$bigint: string}).$bigint);
  return v;
};

async function productionTemplates() {
  const dir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../../../mars/viewer/public/modular/environment/', import.meta.url));
  const loader = new GLTFLoader();
  const load = async (file: string, hash: string) => {
    const bytes = readFileSync(dir + '/' + file);
    assert.equal(createHash('sha256').update(bytes).digest('hex'), hash, 'production rig asset hash');
    return loader.parseAsync(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength), '');
  };
  return Promise.all((['casual', 'punk', 'woman'] as const).map(async name => {
    const wire = CHARACTER_WIRE[name], mesh = await load(wire.mesh, wire.meshSHA256);
    mesh.animations = (await load(wire.clips, CHARACTER_CLIPS[wire.clips].sha256)).animations;
    return templateFromGltf(name, mesh);
  }));
}

/** Explicit integration invocation (missing/malformed input FAILS):
 * CARRY_PAGE_CHECK_FULL=1 CARRY_PAGE_RECORDING=<recording.json.gz> CARRY_PAGE_REPORT=<faults.json>
 *   node --test apps/web/src/v2-engine/carry-page-check.test.ts
 * CARRY_PAGE_CHECK_HELD=1 checks three page regressions plus four known world faults as a pinned negative control.
 * That control is not acceptance proof; a fresh recording must pass FULL with zero faults.
 * Ordinary CI exercises the oracle above. The external full recording is separate proof, never an implicit pass. */
if (process.env.CARRY_PAGE_CHECK_FULL === '1' || process.env.CARRY_PAGE_CHECK_HELD === '1') test('full public recording through CarryPageFrame and production page palms', async ctx => {
  assert(process.env.CARRY_PAGE_RECORDING, 'CARRY_PAGE_RECORDING is required for the full recording check');
  const bytes = readFileSync(process.env.CARRY_PAGE_RECORDING), hash = createHash('sha256').update(bytes).digest('hex');
  const recording = JSON.parse((bytes[0] === 31 && bytes[1] === 139 ? gunzipSync(bytes) : bytes).toString(), revive) as Recording;
  assert.equal(recording.format, 'carry-page-recording/1'); assert(recording.provenance); assert(recording.expectedLoads > 0);
  assert(recording.messages.length > 1); assert.equal(recording.messages[0].t, 'snapshot');
  const source = new CarriedParts({apply() {}}, bundledEntries(recording.entries)), bridge = new V2Bridge({rulesVersion: 'carry-page-recording/1'});
  const aliases = new Map<string, string>(), boundaries = new Set<number>(), check = new CarryFrameCheck(id => aliases.get(id) ?? id);
  // Names may arrive after creation in the public text part. Resolve all aliases before reporting any frame.
  for (const message of recording.messages) for (const node of (message.t === 'part' ? message.p : message.s).nodes) {
    if (node.placeName || !aliases.has(node.id)) aliases.set(node.id, node.placeName ?? (node.soul ? 'person-' : 'node-') + aliases.size);
  }
  const templates = await productionTemplates();
  let people: TakePeople | undefined, nextChunk = -Infinity;
  const sampledTimes = new Set<number>();
  const gait = new RecordedGaitContinuity();
  setCarryPage(source); setHumanGround(() => 0);
  const sample = (safeTo: number) => {
    const chunks = bridge.view.takes.chunks.map(c => ({...c, take: c.take as unknown as Take}));
    for (const chunk of chunks) {
      if (chunk.fromTick < nextChunk || chunk.toTick * TICK_US > safeTo) continue;
      const take = chunk.take as unknown as Take;
      if (!people) { people = new TakePeople(take); people.setTemplates(templates); }
      else people.setTake(take, gait.offsets(chunks, chunk));
      people.setWaterHistory(chunks.map(c => c.take as unknown as Take));
      const from = chunk.fromTick * TICK_US, to = chunk.toTick * TICK_US, times = new Set<number>();
      for (let frame = Math.ceil(from * 60 / 1e6); frame * 1e6 / 60 < to; frame++) times.add(Math.round(frame * 1e6 / 60));
      for (const boundary of boundaries) for (const at of [boundary - 1, boundary, boundary + 1]) if (at >= from && at < to) times.add(at);
      for (const at of [...times].sort((a, b) => a - b)) {
        const page = carryPageAt(at, bridge.nativeBodies, source)!;
        people.setNativeCarry(page.bodies, (id, from, to) => carryOwnerBetween(id, from, to, bridge.nativeBodies, source));
        people.show((at - from) / 1e6, at / 1e6);
        const drawn = new Map<string, Drawn>();
        for (const [id, bones] of Object.entries(people.contactDiagnostics())) {
          const root = people.bodyObject(id)?.position.toArray(); if (!root) continue;
          drawn.set(id, {root, left: bones.arms.find(a => a.side === 'left')?.palm, right: bones.arms.find(a => a.side === 'right')?.palm});
        }
        for (const [body, entity] of bridge.nativeBodies) aliases.set(entity, aliases.get(body) ?? 'person');
        sampledTimes.add(at);
        check.check(page, drawn, bridge.nativeBodies);
      }
      nextChunk = chunk.toTick;
    }
  };
  try {
    for (const message of recording.messages) {
      if (message.t === 'part') for (const change of message.p.carryChanges ?? []) if (change.grips) { boundaries.add(change.at); boundaries.add(change.grips.sinceUs-300000); boundaries.add(change.grips.sinceUs+300000); }
      source.receive(message); setNativeBodyEntities(bridge.nativeBodies); bridge.receive(message); setNativeBodyEntities(bridge.nativeBodies);
      if (message.t === 'part') sample(message.p.to - 2e6);
    }
    sample(Infinity);
    const report = {hash, provenance: recording.provenance, frames: check.frames, contacts: check.contacts,
      loads: check.loads.size, phases: [...check.phases], limits: {contactMetres: CONTACT, transitMetresPerSecond: TRANSIT_SPEED, quantizationMetres: QUANTIZATION}, faults: check.faults};
    if (process.env.CARRY_PAGE_REPORT) writeFileSync(process.env.CARRY_PAGE_REPORT, JSON.stringify(report));
    ctx.diagnostic(JSON.stringify({...report, faults: check.faults.slice(0, 12), faultCount: check.faults.length}));
    // Focused regressions from the retained successful raise/HELD capture. Keep the full replay chronology:
    // replaying only the failing chunk loses the frozen-history seam and changes the free animation state.
    // The immutable public capture stays in ignored proof storage, just like the full-build recording.
    if (process.env.CARRY_PAGE_CHECK_HELD === '1') {
      assert.equal(hash, 'a6fc433a026a0e4f9c006adcb546fb9ff2ea82eceecd023ce386c3fc78279491', 'focused HELD recording pin');
      const windows = [
        {name: 'preparation entry preserves the preceding free palms at weight zero', from: 1796255951500000, to: 1796255951500001, kinds: ['left-jump', 'right-jump']},
        {name: 'preparation reaches its recorded contact within the ordinary palm transit bound', from: 1796255951500002, to: 1796255951799999, kinds: ['left-jump', 'right-jump']},
        {name: 'sparse stationary body history remains continuous at a frozen chunk boundary', from: 1796255958999999, to: 1796255959000001, kinds: ['root-jump']},
      ];
      for (const window of windows) await ctx.test(window.name, () => {
        assert([...sampledTimes].some(at => at >= window.from && at <= window.to), 'the boundary was evaluated');
        assert.deepEqual(check.faults.filter(f => f.atUs >= window.from && f.atUs <= window.to && window.kinds.includes(f.fault)), [], window.name);
      });
      await ctx.test('negative control preserves exactly the four recorded world contact jumps into HELD', () => {
        const atUs = 1796255959700000;
        assert(sampledTimes.has(atUs), 'the world phase boundary was evaluated');
        const expected = [
          {body: 'person-51', fault: 'left-jump', metres: .025},
          {body: 'person-51', fault: 'right-jump', metres: .020},
          {body: 'person-52', fault: 'left-jump', metres: .0425},
          {body: 'person-52', fault: 'right-jump', metres: .0375},
        ];
        // Compare the entire fault list, not just the boundary: no other defect may escape this mode.
        assert.deepEqual(check.faults.map(({metres, ...fault}) => fault), expected.map(({metres, ...fault}) =>
          ({frame: 2399, atUs, part: 'node-50', phase: 'souls:held', ...fault})));
        check.faults.forEach((fault, i) => assert(Math.abs(fault.metres! - expected[i].metres) < 1e-9,
          'the renderer must preserve the recorded jump magnitude'));
      });
    }
    assert.equal(check.loads.size, recording.expectedLoads, 'the whole recorded build, every carried/held load');
    assert(check.frames > 0 && check.contacts > 0, 'no empty recording pass');
    if (process.env.CARRY_PAGE_CHECK_FULL === '1') assert.equal(check.faults.length, 0, 'contact/no-pop faults; complete frame/part/phase list is in CARRY_PAGE_REPORT');
  } finally { people?.dispose(); setCarryPage(null); setNativeBodyEntities(new Map()); setHumanGround(null); }
});
