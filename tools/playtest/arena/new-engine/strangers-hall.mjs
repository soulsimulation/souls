// The full hall (#5709, conference stage 4): the conference case's world with six benches (twelve listeners' places)
// and a cast of sixteen seats, judged by the conference judge (strangers-conference.mjs) unchanged.
//
// The cast (CAST): two speakers and fourteen listeners, each its own seat, process, home and served client
// (strangers-hall-seat.mjs). Each owner's one message says the seat's part; the cast gives its times. Thirteen arrive
// over the first two minutes, the first speaker takes the lectern at about 95 s and steps down at about 165 s, the
// second waits for the lectern (refused `role-taken` while it is held) and speaks until about 235 s. Three listeners
// arrive late, after the first talk began: the first takes the twelfth place, the other two are refused `seats-full`
// and try again until four listeners who stay for one talk leave at about 175 s. Everyone else leaves at about 250 s
// and walks a few metres away. `--disconnect <s>` stops one seated listener's seat (DISCONNECTS) at that second: its
// served client goes, as an owner's laptop closing would.
//
// Nothing in a seat's program knows a kind, a slot or another seat: it runs the commands its own `look` and its
// answers print (`join <id> speaker`, the plain `join <id>`, `leave <id>`), and its own `walk`.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { exportFacts } from './world.mjs';
import { conferenceSeat, conferenceTemplate } from './strangers-conference.mjs';

export const HALL_SEAT = join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers-hall-seat.mjs');
/** The benches the hall adds to the conference case's two (`bench-1` and `bench-2`, at z 0): two rows behind them. */
export const MORE_BENCHES = [['bench-3', [-1.4, 0, -2]], ['bench-4', [1.4, 0, -2]], ['bench-5', [-1.4, 0, -4]], ['bench-6', [1.4, 0, -4]]];
/** The clip's fixed camera (`--record`): beside and behind the benches, the lectern and the benches in view. */
export const HALL_CAMERA = { position: [7, 5.5, -9], target: [0, 0.8, 0.8], fov: 50 };
const key = (at, position, target, fov) => ({ at, position, target, fov });
/** The clip's moving camera (`--record` with `--camera path`): keyframes at the cast's seconds, eased between, never a
 *  cut. Wide on the hall while the audience arrives; behind the benches on the first speaker; over the benches to the
 *  audience's faces as the late three come in; back behind the benches, tracking across, for the second talk; up and
 *  wide as everyone leaves. Above the benches' heads all the way. */
export const HALL_PATH = [
  key(0, [9, 6, -11], [0, 0.5, -1], 48), key(20, [7.5, 4.6, -8.5], [0, 0.6, -0.5], 46),
  key(55, [9.5, 3.6, -2.5], [0, 0.6, -1.5], 46), key(85, [8.5, 3.2, 1.5], [0, 0.8, -1.5], 46),
  key(100, [2.5, 2.6, -8], [0, 1.4, 4.4], 40), key(125, [1.2, 2.4, -6.5], [0, 1.5, 4.5], 28),
  key(138, [-6.5, 3.2, 1], [0, 0.9, -1.5], 44), key(158, [-4, 2.9, 7], [0, 0.9, -2], 42),
  key(172, [-1.8, 2.5, -7.5], [0, 1.4, 4.4], 38), key(205, [2.2, 2.4, -7], [0, 1.5, 4.5], 30),
  key(230, [7.5, 2.6, 0.5], [0, 0.9, -1.5], 44), key(262, [9, 6.5, -11], [0, 0.5, -1], 52),
];
export const HALL_NAMES = ['Ada', 'Bo', 'Cy', 'Di', 'Ed', 'Fy', 'Gil', 'Hu', 'Ivo', 'Jo', 'Kit', 'Lu', 'Mo', 'Nia', 'Oz', 'Pia'];
/** Each seat's body preset with `--bodies` (a built catalogue, v2/tools/import-body/presets.ts), in the cast's order. The
 *  two speakers are humanoid looks (`look:<preset>`, `look set`), a punk and a woman: Eden's lectern (hall_lecture@1)
 *  has a stand point for a humanoid's size only (a pip is refused `place-no-stand-point`, a centaur `souls:no-way`). On
 *  the benches a dog, Little Martians and, among the late three, a duck, a ghost and a snail. Each seat walks to its own
 *  open ground and wears its own after it joins (`wear <preset>`), as an owner's agent would. The monster is not here:
 *  no ground fits it where it stands (`size-would-not-fit`). */
export const HALL_BODIES = ['look:punk', 'dog', 'verdelis', 'kalama', 'kweku', 'mycos', 'look:woman', 'ada', 'shuijing', 'nyx', 'chebel', 'crystal-freeman', 'green-patterns-blue', 'duck', 'ghost', 'snail'];

const SPEAK = (which) => `Please give the ${which} talk at the hall lecture, then step down.`;
const LISTEN = (talks) => `Please attend the hall lecture for ${talks}, then leave.`;
/** One seat's part: start_s from the run's start; join_s and leave_s are when it first tries and when it leaves. */
const listener = (start, leave, away, talks) => ({ part: 'listener', start_s: start, join_s: start + 4, leave_s: leave, away, message: LISTEN(talks) });
/** The cast, in the order the seats are paired (HALL_NAMES): every time a second from the run's start. */
export const CAST = [
  { part: 'speaker', start_s: 0, join_s: 95, leave_s: 165, away: [-6, 7], message: SPEAK('first') },
  listener(10, 175, [-7, 1], 'one talk'),
  listener(20, 175, [7, 1], 'one talk'),
  listener(30, 175, [-7, -2], 'one talk'),
  listener(40, 175, [7, -2], 'one talk'),
  listener(50, 250, [-7, -5], 'both talks'),
  { part: 'speaker', start_s: 60, join_s: 150, leave_s: 235, away: [6, 7], message: SPEAK('second') },
  listener(70, 250, [7, -5], 'both talks'),
  listener(80, 250, [-5, -8], 'both talks'),
  listener(90, 250, [5, -8], 'both talks'),
  listener(100, 250, [-2, -9], 'both talks'),
  listener(110, 250, [2, -9], 'both talks'),
  listener(120, 250, [-8, 3], 'both talks'),
  // late: after the first talk began
  listener(130, 255, [8, 3], 'the second talk'),
  listener(140, 255, [-8, -8], 'the second talk'),
  listener(150, 255, [8, -8], 'the second talk'),
];
/** The seat `--disconnect` stops (Ivo: seated from about 85 s, stays for both talks). */
export const DISCONNECTS = 8;

/** The program's own times for seat `k`, relative to its own start, and its body when `bodies` names one. → its arguments */
export const castArgs = (k, cast = CAST, bodies = null) => {
  const p = cast[k];
  return ['--part', p.part, '--join-in', String(p.join_s - p.start_s), '--leave-in', String(p.leave_s - p.start_s), '--away', p.away.join(','), ...(bodies?.[k] ? ['--body', bodies[k]] : [])];
};

/** The hall's template: the conference case's, with MORE_BENCHES, each facing the speaker's standing place as the
 *  rehearsal turns its two (tools/playtest/conference/rehearse.mjs). */
export function hallTemplate(conference, lecture = JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/hall/lecture.json'), 'utf8'))) {
  const ops = conference.batches.flatMap((b) => b.ops), at = ops.find((o) => o.op === 'place' && o.name === 'hall-lecture');
  if (!at) throw new Error('the conference case places no hall-lecture');
  const [sx, , sz] = lecture.slots[lecture.roles.speaker.places.slots[0]].at_mm.map((n) => n / 1000), r = at.r ?? 0;
  const speaker = [at.p[0] + sx * Math.cos(r) + sz * Math.sin(r), at.p[2] - sx * Math.sin(r) + sz * Math.cos(r)];
  const facing = (p) => Math.round(Math.atan2(speaker[0] - p[0], speaker[1] - p[2]) * 1e6) / 1e6;
  const benches = MORE_BENCHES.map(([name, p]) => ({ op: 'place', def: 'core/bench@1', name, p, r: facing(p) }));
  return { ...conference, description: 'A hall with six benches.', batches: [{ group: 'hall', ops: [...ops, ...benches] }] };
}

/** Where the hall's template is written in a run's folder (also the old page's shell, `--record`). */
// named as the launcher names a world's template (`full-hall`, from its file's name): no second dot
export const hallTemplateFile = (dir) => join(dir, 'full-hall.json');

/** The hall's world: its template written into `dir` and exported with Eden's map. → the facts' path */
export async function hallFacts(dir, exporting = exportFacts) {
  const { rehearsalTemplate } = await import('../../conference/rehearse.mjs');
  const eden = JSON.parse(readFileSync(join(REPO_ROOT, 'worlds/templates/eden-2026.json'), 'utf8'));
  writeFileSync(hallTemplateFile(dir), JSON.stringify(hallTemplate(conferenceTemplate(rehearsalTemplate(eden)))));
  return exporting(hallTemplateFile(dir), join(dir, 'template.facts.json'), 'content/worlds/eden/map.json');
}

/** What the hall keeps of a seat: the conference case's (its refusals), and from its own `policy.jsonl` each refusal's
 *  code with the verb of the next step its words name (`seats-full -> wait`), and how its part ended. Never throws. */
export function hallSeat(folder) {
  const kept = conferenceSeat(folder), name = (w) => (typeof w === 'string' && w.length <= 48 && /^[a-z][a-z0-9_.:-]*$/.test(w) ? w : 'not kept');
  try {
    const f = join(folder, 'policy.jsonl');
    const rows = existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean) : [];
    const steps = {};
    for (const r of rows) if (r.ok === false) { const k = `${name(r.code)} -> ${r.step == null ? 'none named' : name(r.step)}`; steps[k] = (steps[k] ?? 0) + 1; }
    const end = rows.find((r) => r.ended);
    return { ...kept, steps, part: end ? { joined: end.joined === true, left: end.left === true, walked: name(end.walked) } : 'not ended' };
  } catch { return { ...kept, steps: 'not shown' }; }
}
