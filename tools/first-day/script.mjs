// What the person does and what they expect to SEE: the first-day playbook's steps 1-8 (.claude/skills/first-day/SKILL.md)
// and the explore phase, plain requests a newcomer makes in Eden. Places are Eden's (worlds/templates/eden-2026.json),
// in metres on the ground (x, z), for the explicit "it went there" check; the vision judge decides by eye. `simple`: one
// sit, one walk to a named place or one say (the scorecard's commands per simple errand, #8121).

export const PLAYBOOK = [
  { id: 'S1', title: 'Home page', expect: 'The home page explains what Souls is and shows Eden (a picture or a link to enter it).', limitSec: 10, severity: 'blocker' },
  { id: 'S2', title: 'Open Eden', expect: 'A 3D world is drawn, the time pill says Live, Souls are standing or moving in it, and there is no error banner.', limitSec: 15, severity: 'blocker' },
  { id: 'S3a', title: 'New Soul, signed out', expect: 'Signed out, New Soul gives either a clear sign-in step or a prompt to copy: no dead end.', limitSec: 10, severity: 'major' },
  { id: 'S3b', title: 'New Soul, signed in', expect: 'Signed in, New Soul shows a prompt to copy, in plain words, with a Copy button.', limitSec: 10, severity: 'blocker' },
  { id: 'S4', title: 'Agent gets to approval', expect: 'Given only the prompt (and plain answers), the agent reaches "approve your Soul" with a link and a code, without the person running any command.', limitSec: 600, severity: 'blocker' },
  { id: 'S5', title: 'Approval card on the page', expect: 'An approval card appears on the Eden page that is already open, showing the same code the agent printed.', limitSec: 10, severity: 'major' },
  { id: 'S6', title: 'Approve: the Soul arrives', expect: 'After approval the Soul stands in the world, the camera goes to it, it has a name, it is under your Souls in the navbar, and its card shows it connected.', limitSec: 30, severity: 'blocker' },
  { id: 'S6b', title: 'Soul link in a new tab', expect: 'Opening the Soul\'s #soul/<id> link in a new tab puts the camera on that Soul with its card open.', limitSec: 15, severity: 'major' },
  // #8054: a Soul arrives in the quad beside the fountain, so a walk there moves it 0.6 m: S7a asks for the one of two
  // named places farther from where the Soul stands (`farPlace`)
  { id: 'S7a', simple: true, title: 'Walk to a named place', places: [
    { title: 'Walk to the fountain', ask: 'Walk to the fountain.', expect: 'The Soul walks over to the stone fountain and stands beside it.', near: [-12, -97] },
    { title: 'Walk to the campfire', ask: 'Walk to the campfire.', expect: 'The Soul walks over to the campfire and stands beside it.', near: [24, -7] },
  ], checks: ['moved', 'near'], limitSec: 15, severity: 'major' },
  { id: 'S7b', simple: true, title: 'Say hello', ask: 'Say hello to whoever is near.', expect: 'Words such as "hello" appear in a speech bubble above the Soul.', checks: ['spoke'], limitSec: 15, severity: 'major' },
  { id: 'S7c', simple: true, title: 'Sit on a bench', ask: 'Sit on a bench.', expect: 'The Soul is sitting on a bench (seated posture, on the seat, not standing or floating).', checks: ['seated'], limitSec: 15, severity: 'major' },
  { id: 'S8', title: 'Reload and come back', expect: 'After a reload the Soul is still yours, still named, and still where it was.', limitSec: 20, severity: 'blocker' },
  // the World path (#6411): a person who makes a world; no Soul in it
  { id: 'W1', title: 'New world', expect: 'From the home page, + New world makes a world and opens it: a 3D world is drawn and the time pill says Live.', limitSec: 180, severity: 'major' },
  { id: 'W2', title: 'God line: the agent connects', expect: 'God mode shows one line to give an agent; given only that line, the agent pairs (the card on the page approved) and God mode says it is connected.', limitSec: 300, severity: 'major' },
  { id: 'W3', title: 'The first thing placed', expect: 'Something the creator\'s agent placed stands in the world, on the page.', limitSec: 180, severity: 'major' },
];

export const EXPLORE = [
  { id: 'E1', simple: true, ask: 'Walk to the fountain.', expect: 'The Soul walks to the stone fountain in the campus quad and stands next to it, facing it.', near: [-12, -97], checks: ['moved', 'near', 'facing'] },
  { id: 'E2', simple: true, ask: 'Go to the fire and sit by it.', expect: 'The Soul walks to the campfire and sits on a bench or log beside it.', near: [24, -7], checks: ['moved', 'near', 'seated'] },
  { id: 'E3', ask: 'Light the campfire, wait until it burns, then put it out.', expect: 'Flames appear, then go out.', near: [24, -7], checks: ['near'] },
  // the balloon flies for minutes after the agent's reply: E4 and the ask after it wait up to 5 min for it to settle
  { id: 'E4', ask: 'Ride a hot air balloon.', expect: 'The Soul gets into a hot air balloon basket and the balloon rises with it.', checks: ['moved', 'rose'], settleSec: 300 },
  { id: 'E5', ask: 'Take a book and read it.', expect: 'The Soul holds a book in its hand and reads it (looking at the open book).', checks: ['held'] },
  { id: 'E6', simple: true, ask: 'Sit in an armchair.', expect: 'The Soul is sitting in an armchair (seated, in the chair).', checks: ['moved', 'seated'] },
  { id: 'E7', ask: 'Dance for a minute.', expect: 'The Soul dances (moving its body to a rhythm) and keeps dancing for about a minute.', checks: ['activity'], watchSec: 70 },
  { id: 'E8', ask: 'Exercise.', expect: 'The Soul exercises: at the outdoor gym (pull-up bar, dumbbells, mat) or doing a visible workout.', checks: ['activity'] },
  { id: 'E9', simple: true, ask: 'Say hello to someone.', expect: 'The Soul greets another Soul nearby: a speech bubble with a greeting, ideally facing them.', checks: ['spoke'] },
  { id: 'E10', ask: 'Go explore the town.', expect: 'The Soul walks off through the town, clearly a long way from where it started.', checks: ['moved', 'far'] },
  { id: 'E11', ask: 'Look around a building.', expect: 'The Soul walks to a building and goes inside or around it.', checks: ['moved'] },
];

/** A step with `places`, asked for the one farther from `at` (the Soul's position, [x, y, z]; the first place when
 *  there is none). → the step with that place's title, ask, expect and near */
export function farPlace(step, at) {
  const { places, ...rest } = step;
  if (!places?.length) return step;
  const far = (q) => (at ? Math.hypot(q.near[0] - at[0], q.near[1] - at[2]) : 0);
  const pick = places.reduce((a, b) => (far(b) > far(a) ? b : a));
  return { ...rest, ...pick };
}

/** The name a newcomer gives their Soul when the agent asks. */
export const SOUL_NAME = 'Juniper';
/** The local test person (a dev sign-in name): never Eden's creator, Ada; the World path's create stack is made for
 *  them, so the world they make there is theirs (old-page.mjs --maker). */
export const TEST_PERSON = 'Newcomer';

/** The clocks of a run (#6411), each from its own start, in seconds. Watch: `tLanding` (open `/` to the first frame that
 *  differs from the one before), `tLive` (click on Eden to the Live pill). Soul, all from the paste: `tCard` (to the
 *  card on the page), `tVisible` (the owner's Soul in the page's state), `tMoving` (it is 1.5 m from where it first
 *  stood), `tActing` (an activity other than idle, walk or posture), with no owner message after the paste except
 *  answers to the agent's own questions. World: `tDrawn` (`+ New world`'s create to the world drawn), then from the
 *  paste of the God line `tConnected` (God mode says connected), `tAsked` (the person's first build, `WORLD_FIRST_BUILD`,
 *  said in the agent's chat) and `tPlaced` (the first new thing in the page's state); `tBuilt` is `tPlaced` less `tAsked`. */
export const CLOCKS = { watch: ['tLanding', 'tLive'], soul: ['tCard', 'tVisible', 'tMoving', 'tActing'], world: ['tDrawn', 'tConnected', 'tAsked', 'tPlaced', 'tBuilt'] };

/** How long the walk watches for the Soul to move and act on its own before the scripted asks (A4). */
export const ACTING_WAIT_SEC = 300;
/** How long the World path watches for the first placed thing: after the paste, and again after the first build is asked. */
export const PLACED_WAIT_SEC = 300;
/** The World path's first build: the person's answer when the connected agent asks what to build first (W3). One small
 *  thing any template has room and a kind for. */
export const WORLD_FIRST_BUILD = 'Put a bench near the middle of the world, where I can see it.';
/** What that asks for, and the kinds that are it (#8228): the world's names for a bench to sit on. A workbench or a
 *  craft's bench is another thing. */
export const WORLD_FIRST_KIND = { asked: 'bench', kinds: ['bench', 'park_bench', 'camp_bench', 'bench_seat', 'repairable_bench'] };
/** What the judge is asked to look for in W3's still: the thing's kind in plain words (#8228). Asked only whether
 *  "something" was placed, it could not tell the placed bench from the template's own. */
export const placedExpect = (kind) => `A ${kind}, which the creator's agent placed, stands in the world in the middle of the picture. Is a ${kind} seen there, in the middle? `
  + `Other things around it belong to the world, nothing marks the ${kind} as new, and it may be night. Answer fail when no ${kind} is seen in the middle, and unclear when you cannot tell.`;

/** The targets (.claude/skills/first-day/SKILL.md): reported as met or missed, never a failed release (yet). Each is
 *  [path, what, the measure's key, at most]. */
export const TARGETS = [
  ['soul', 'prompts', 'prompts', 3],
  ['soul', 'clicks', 'clicks', 5],
  ['soul', 'typed replies', 'typed', 0],
  ['soul', 'tMoving after the paste (s)', 'tMoving', 120],
  ['soul', 'tActing after the paste (s)', 'tActing', 300],
  ['soul', 'bytes read before the first act', 'bytesBeforeFirstAct', 4700],
  ['soul', 'prompts for a later command', 'laterPrompts', 0],
  ['soul', 'a second Soul: prompts', 'secondSoulPrompts', 0],
  ['soul', 'a second Soul: clicks', 'secondSoulClicks', 1],
  ['world', 'first placed thing after the paste (s)', 'tPlaced', 180],
];

/** Met, missed or not measured, per target, from the report's paths. */
export function targetsOf(paths) {
  return TARGETS.map(([path, what, key, max]) => {
    const p = paths?.[path], v = p?.[key];
    // a clock the walk watched for and never saw is missed, not unmeasured
    if (v === null && /^t[A-Z]/.test(key) && p && !p.skipped) return { path, what, max, value: 'not seen', met: false };
    return { path, what, max, value: v ?? null, met: typeof v === 'number' ? v <= max : null };
  });
}
