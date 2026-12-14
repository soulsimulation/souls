// The join-once cases (join-once.mjs): one per activity whose entry Souls join with one command. Each is data only:
//
//   entry       the kind's entry under content/kinds (its roles, its enter and exit forms)
//   thing       its place in the world: name, p [x, y, z] metres, r (radians about up)
//   seats       Eden's own furniture placed near it (def as in content/worlds/eden/map.json)
//   people      the Souls, in the order they join: name, role (the lead role, asked by name; none: the plain `join`)
//               and away [x, z], the point each walks to on its own after it leaves; then (optional): the one command
//               it sends itself once it holds its place, as the client's words (a dancer's `act dance --wait`;
//               `{thing}` is the thing's id); body (optional): the preset it wears first (`wear`, needs --bodies; the
//               default body where the world refuses it)
//   inTurn      (optional) each join is a turn at its own place: the next Soul joins this many ms after the last, not
//               when its join's turn ends (a Soul with a role, the DJ, is waited for to its end)
//   leavesEarly (optional) the name of one (or a list) who leaves as soon as its own join ends, while later joins still run
//   holdMs      how long they stay joined after every join has ended; camera {eye, at} for --film; restToleranceM: how near its walk's point a
//               Soul at rest must read (look rounds metres)
//   aids        (optional) other things placed beside it, as thing is plus entry (a whiteboard beside a lecture); the
//               first one's id is `{aid}` in a person's commands
//   beforeLeave (optional, per person) one command it sends after the hold, before anyone leaves (a speaker clearing its
//               aid); clearedMs: how long the next waits after it (default 4 s)
//   bystander   (optional, per person) it never joins, and stands at its walk's point throughout; with `hears` (the
//               words a speaker says): every member's first read at rest names them and a bystander's does not (#5880)
//   look        (optional, per person) the humanoid look it sets first on the default body (`look set`), for a role
//               whose place no preset body reaches (#5848: every preset is large; a lectern's place is not)
//   turns       (optional) after the hold, in order: a person's own command (`words`) and who has the floor after it
//               (`floor`: a name, or 'open'), read from the `observer`'s own look; `silent` stops that Soul's client
//               (its agent stops answering) and `back` starts it again (#6091: a panel's floor passing); `inspect`
//               (optional, {state, linked}): the observer then inspects the thing; each field reads as given and each
//               link is held by the people named, in order (#8132)
//   leaveInTurn (optional) each walks away right after its own leave, before the next leaves (a panel's speakers each
//               step down to one point beside it)
//
// To add an activity: its entry, then one case here with the same fields.

/** #5381: a shared meal. One cook at the pot end of a laid table, three diners on two benches along it. */
export const meal = {
  name: 'meal',
  title: 'Shared meal',
  description: 'A laid table with a pot at one end and a bench along each side.',
  entry: 'content/kinds/food/shared_meal.json',
  thing: { name: 'meal-table', p: [0, 0, 3] },
  // a bench seats its two facing its own +z; turned a quarter about up, each faces the table across 0.8 m
  seats: [
    { def: 'core/bench@1', name: 'bench-west', p: [-1.25, 0, 3], r: Math.PI / 2 },
    { def: 'core/bench@1', name: 'bench-east', p: [1.25, 0, 3], r: -Math.PI / 2 },
  ],
  people: [
    { name: 'Cook', role: 'cook', away: [0, -3] },
    { name: 'Ash', away: [-5, 1] },
    { name: 'Bay', away: [5, 1] },
    { name: 'Elm', away: [-5, 5] },
  ],
  holdMs: 30_000,
  camera: { eye: [6, 4.5, 9], at: [0, 0.8, 3] },
  restToleranceM: 0.6,
};

/** #5382: a party. One host at the cake end of a party table, three guests on two benches along it. */
export const party = {
  name: 'party',
  title: 'Party',
  description: 'A party table with a cake at one end, presents and balloons, and a bench along each side.',
  entry: 'content/kinds/celebration/party.json',
  thing: { name: 'party-table', p: [0, 0, 3] },
  seats: [
    { def: 'core/bench@1', name: 'bench-west', p: [-1.25, 0, 3], r: Math.PI / 2 },
    { def: 'core/bench@1', name: 'bench-east', p: [1.25, 0, 3], r: -Math.PI / 2 },
  ],
  people: [
    { name: 'Host', role: 'host', away: [0, -3] },
    { name: 'Ash', away: [-5, 1] },
    { name: 'Bay', away: [5, 1] },
    { name: 'Elm', away: [-5, 5] },
  ],
  holdMs: 30_000,
  camera: { eye: [6, 4.5, 9], at: [0, 0.8, 3] },
  restToleranceM: 0.6,
};

/** souls#7911: the party's time ends. Six Souls (the host and five guests on four benches along the table) hold the
 *  party; the world's creator then posts its time, tied to the table, ending `endsAfterMs` on. At its end the world
 *  tells each member and lets it out by its role's own exit; nobody sends leave. */
export const partyEnds = {
  ...party, name: 'party-ends', title: 'Party, its time ends',
  seats: [
    { def: 'core/bench@1', name: 'bench-west-1', p: [-1.25, 0, 2.15], r: Math.PI / 2 },
    { def: 'core/bench@1', name: 'bench-west-2', p: [-1.25, 0, 3.85], r: Math.PI / 2 },
    { def: 'core/bench@1', name: 'bench-east-1', p: [1.25, 0, 2.15], r: -Math.PI / 2 },
    { def: 'core/bench@1', name: 'bench-east-2', p: [1.25, 0, 3.85], r: -Math.PI / 2 },
  ],
  people: [...party.people, { name: 'Fir', away: [5, 5] }, { name: 'Oak', away: [0, 9] }],
  holdMs: 10_000,
  endsAfterMs: 20_000,
};

/** #5383: a card game. One dealer at the deck end of a card table, three players on two benches along it. */
export const game = {
  name: 'game',
  title: 'Card game',
  description: 'A green card table with a deck at one end and a bench along each side.',
  entry: 'content/kinds/games/card_game.json',
  thing: { name: 'card-game', p: [0, 0, 3] },
  seats: [
    { def: 'core/bench@1', name: 'bench-west', p: [-1.25, 0, 3], r: Math.PI / 2 },
    { def: 'core/bench@1', name: 'bench-east', p: [1.25, 0, 3], r: -Math.PI / 2 },
  ],
  people: [
    { name: 'Dealer', role: 'dealer', away: [0, -3] },
    { name: 'Ash', away: [-5, 1] },
    { name: 'Bay', away: [5, 1] },
    { name: 'Elm', away: [-5, 5] },
  ],
  holdMs: 30_000,
  camera: { eye: [6, 4.5, 9], at: [0, 0.8, 3] },
  restToleranceM: 0.6,
};

/** #5430, #5873, #5883: a dance. One DJ at the deck behind the floor, six dancers on free places of the floor's one slot
 *  of 120 (a grid from the middle out, each facing the deck), standing. A dancer's one `join` is its whole turn: the world walks it to its spot and carries out the dancer's
 *  listed steps there (dance, jump, dance, cheer), then it stays on its spot. Each turn holds only its spot, so the next
 *  Soul joins a few seconds after the one before (`inTurn`), and they dance at once. No seats: the floor's own
 *  places are its roles'. Each Soul wears a different body (Gene, 2 Dec), where the world admits it (#5848). */
export const dance = {
  name: 'dance',
  title: 'Dance floor',
  description: 'A tiled dance floor with a DJ deck and two speakers at one edge.',
  entry: 'content/kinds/together/dance_floor.json',
  thing: { name: 'dance-floor', p: [0, 0, 5] },
  seats: [],
  // #5883: the floor is 10 m square round its middle (z 0 to 10 here), the deck 5.8 m behind the middle; each walks
  // off the floor after it leaves
  people: [
    { name: 'DJ', role: 'dj', away: [4, -3], body: 'kalama' },
    { name: 'Ash', away: [-8, 4], body: 'pip' },
    { name: 'Bay', away: [8, 4], body: 'verdelis' },
    { name: 'Elm', away: [-8, 9], body: 'mycos' },
    { name: 'Fen', away: [8, 9], body: 'shuijing' },
    { name: 'Gil', away: [-3, 13], body: 'nyx' },
    { name: 'Ivy', away: [3, 13], body: 'kweku' },
  ],
  inTurn: 6_000,
  holdMs: 6_000,
  camera: { eye: [7, 4.5, 15.5], at: [0, 0.8, 4] },
  restToleranceM: 0.6,
};

/** souls#6929: the dance ends. The DJ stops the music (the entry's `ends`); the world tells each member it is over,
 *  why and its leave, which each reads (`wait`) before it leaves. */
export const danceOver = {
  ...dance, name: 'dance-over', title: 'Dance floor, the music stops',
  endBeforeLeave: 'the_music_stopped',
  people: [
    { ...dance.people[0], beforeLeave: ['act', 'stop_the_music:{thing}'] },
    ...dance.people.slice(1, 4).map((p) => ({ ...p, beforeLeave: ['wait', '5'] })),
  ],
  clearedMs: 1500,
};

/** souls#6714: the DJ and two dancers, no presets; the DJ leaves first, the music still on, then the dancers. */
export const danceDjLeaves = { ...dance, name: 'dance-dj-leaves', title: 'Dance floor, the DJ leaves while the music plays', people: dance.people.slice(0, 3).map(({ body, ...p }) => p) };

/** #5873 review: the dance, where the first dancer leaves as soon as its turn ends while the later ones still dance. */
export const danceLeave = { ...dance, name: 'dance-leave', title: 'Dance floor, one leaves early', leavesEarly: 'Ash' };

/** #5883 review: twelve dancers join one after another, 3 s apart, so later ones walk while earlier ones dance and some
 *  take outer places; two leave while later ones still walk in. Each walks to the place it was given and steps off
 *  where it stood. Each in a different body. */
export const danceTwelve = {
  ...dance, name: 'dance-twelve', title: 'Dance floor, twelve dancers',
  people: [
    { name: 'DJ', role: 'dj', away: [0, -2], body: 'kalama' },
    ...[['Ash', [-8, 1], 'pip'], ['Bay', [8, 1], 'verdelis'], ['Elm', [-8, 4], 'mycos'], ['Fen', [8, 4], 'shuijing'],
      ['Gil', [-8, 7], 'nyx'], ['Ivy', [8, 7], 'kweku'], ['Jo', [-8, 10], 'ada'], ['Kai', [8, 10], 'chebel'],
      ['Lu', [-4, 13], 'ghost'], ['Mo', [4, 13], 'duck'], ['Ned', [-8, 13], 'dog'], ['Oz', [8, 13], 'dark-blue']]
      .map(([name, away, body]) => ({ name, away, body })),
  ],
  inTurn: 3_000,
  leavesEarly: ['Bay', 'Fen'],
  camera: { eye: [7.5, 6.5, 15.5], at: [0, 0.5, 4.5] },
};

/** #5380: a conference. One speaker at the lectern before the hall's screen, three listeners on two benches facing it.
 *  The speaker keeps the default body (every preset is too large for the lectern, #5848); each listener wears its own.
 *  Once at the lectern the speaker shows a slide, the lecture's own form, as its one next command. */
const SPEAKER = [0, 3 - 1.6]; // the lectern's stand point (behind_the_lectern, 1.6 m behind the thing), world x, z
const facingSpeaker = (x, z) => Math.atan2(SPEAKER[0] - x, SPEAKER[1] - z); // a bench's turn: its +z to the speaker
export const conference = {
  name: 'conference',
  title: 'Conference',
  description: 'A lectern before a screen, and two benches facing it.',
  entry: 'content/kinds/hall/screen_lecture.json',
  thing: { name: 'conference', p: [0, 0, 3] },
  seats: [
    { def: 'core/bench@1', name: 'bench-west', p: [-1.1, 0, 5.8], r: facingSpeaker(-1.1, 5.8) },
    { def: 'core/bench@1', name: 'bench-east', p: [1.1, 0, 5.8], r: facingSpeaker(1.1, 5.8) },
  ],
  speaker: SPEAKER,
  people: [
    { name: 'Speaker', role: 'speaker', away: [5, 0],
      then: ['act', 'show_slide:{thing}', 'slide=How honeybees find home | The sun is their compass | They dance the way to the flowers', '--wait'] },
    { name: 'Ash', away: [-6, 9], body: 'pip' },
    { name: 'Bay', away: [6, 9], body: 'ghost' },
    { name: 'Elm', away: [-6, 5], body: 'kweku' },
  ],
  holdMs: 30_000,
  camera: { eye: [7.5, 3.2, 7], at: [0, 1.0, 3.6] },
  restToleranceM: 0.6,
};

/** #5881: one lecture (`eden:hall_lecture`, no aid of its own) with any aid placed beside it: none, a whiteboard, a TV or
 *  a projector and its screen. The aid is its own thing behind the speaker's left; once at the lectern the speaker shows
 *  a line on it from where it stands (the aid's own `show`), and clears it before anyone leaves (its `clear`). */
const LECTURE = [0, 3 - 0.52]; // the lectern's stand point (behind_the_lectern, 0.52 m behind the thing), world x, z
const facingLecture = (x, z) => Math.atan2(LECTURE[0] - x, LECTURE[1] - z);
const LINE = 'How honeybees find home | The sun is their compass | They dance the way to the flowers';
const lecture = (name, title, description, aid, bodies, camera) => ({
  name, title, description,
  entry: 'content/kinds/hall/lecture.json',
  thing: { name: 'lecture', p: [0, 0, 3] },
  aids: aid ? [aid] : [],
  seats: [
    { def: 'core/bench@1', name: 'bench-west', p: [-1.1, 0, 5.8], r: facingLecture(-1.1, 5.8) },
    { def: 'core/bench@1', name: 'bench-east', p: [1.1, 0, 5.8], r: facingLecture(1.1, 5.8) },
  ],
  people: [
    { name: 'Speaker', role: 'speaker', away: [5, 0],
      ...(aid ? { then: ['act', 'show:{aid}', `words=${LINE}`, '--wait'], beforeLeave: ['act', 'clear:{aid}', '--wait'] } : {}) },
    { name: 'Ash', away: [-6, 9], body: bodies[0] },
    { name: 'Bay', away: [6, 9], body: bodies[1] },
    { name: 'Elm', away: [-6, 5], body: bodies[2] },
  ],
  holdMs: 12_000,
  camera,
  restToleranceM: 0.6,
});
export const lectureBare = lecture('lecture', 'Lecture', 'A lectern and two benches facing it.', null,
  ['pip', 'ghost', 'kweku'], { eye: [7.5, 3.2, 7], at: [0, 1.0, 3.6] });
export const lectureWhiteboard = lecture('lecture-whiteboard', 'Lecture with a whiteboard', 'A lectern, a whiteboard behind it and two benches facing it.',
  { entry: 'content/kinds/signage/wall_board.json', name: 'whiteboard', p: [-1.6, 0, 1.3] },
  ['verdelis', 'mycos', 'nyx'], { eye: [4.5, 3.0, 9.5], at: [-0.8, 1.2, 2.6] });
export const lectureTv = lecture('lecture-tv', 'Lecture with a TV', 'A lectern, a television beside it and two benches facing it.',
  { entry: 'content/kinds/music/television.json', name: 'tv', p: [-1.2, 0, 2.2] },
  ['shuijing', 'kalama', 'pip'], { eye: [2.6, 2.2, 7.2], at: [-0.7, 0.8, 2.8] });
export const lectureProjector = lecture('lecture-projector', 'Lecture with a projector', 'A lectern, a projector and its screen beside it, and two benches facing it.',
  { entry: 'content/kinds/signage/projector_screen.json', name: 'projector', p: [-3.0, 0, 2.0] }, // its 3.6 m from screen to stand kept clear of the west bench's way in
  ['nyx', 'kweku', 'verdelis'], { eye: [4.5, 3.0, 9.5], at: [-0.8, 1.2, 2.8] });

/** #5880: who hears is the activity, not distance. A speaker at the lectern, a listener on the front bench (3.3 m), one
 *  on a back bench about 11 m away (the issue's back row at 10 to 12 m, beyond a say's 5 m), and a bystander standing 2 m beside the lectern who never joins. Before
 *  anyone leaves the speaker says one line: both listeners hear it, the bystander does not. */
const HEARD = 'Can the back row hear me';
export const lectureHearing = {
  ...lecture('lecture-hearing', 'Lecture heard by its members', 'A lectern, a bench near it and one far back.', null, [], null),
  seats: [
    { def: 'core/bench@1', name: 'bench-front', p: [0, 0, 5.8], r: facingLecture(0, 5.8) },
    { def: 'core/bench@1', name: 'bench-back', p: [0, 0, 14.0], r: facingLecture(0, 14.0) },
  ],
  people: [
    { name: 'Speaker', role: 'speaker', away: [5, 0], beforeLeave: ['say', HEARD] },
    { name: 'Ash', away: [-5, 5], body: 'pip' },
    { name: 'Bay', away: [5, 15], body: 'kweku' },
    { name: 'Elm', away: [2, 2.5], body: 'ghost', bystander: true },
  ],
  hears: HEARD,
  camera: { eye: [9.5, 5.5, 17], at: [0, 0.8, 8] },
};

/** #6091 (#5882 task 3): a panel Souls run themselves. Two speakers take places at the panel's east lecterns, a
 *  moderator and three listeners sit on two benches facing them, one `join` each. The speakers pass the floor with
 *  their own `take_the_floor` (whoever held it loses it), and one stops answering while it holds the floor: its
 *  client is stopped, and the other speaker still takes it. The moderator opens the floor, the silent one comes back,
 *  and all leave free. The speakers keep the default body, each with its own look (#5848: no preset body
 *  reaches a lectern's place); the others each wear their own preset. */
const PANEL = [2.8, 3 - 0.52]; // between place_3 and place_4 (0.52 m behind the thing), world x, z
const facingPanel = (x, z) => Math.atan2(PANEL[0] - x, PANEL[1] - z);
const take = ['act', 'take_the_floor:{thing}', '--wait'];
export const panel = {
  name: 'panel',
  title: 'Panel',
  description: 'Four lecterns in a row, and two benches facing them.',
  entry: 'content/kinds/hall/panel.json',
  thing: { name: 'panel', p: [0, 0, 3] },
  seats: [
    { def: 'core/bench@1', name: 'bench-west', p: [1.7, 0, 6.6], r: facingPanel(1.7, 6.6) },
    { def: 'core/bench@1', name: 'bench-east', p: [3.9, 0, 6.6], r: facingPanel(3.9, 6.6) },
  ],
  // the panel's east half, short walks to keep the take under the clip cap: the speakers come from behind its east end,
  // each to the place nearest it (Ada place_4, then Bo place_3), and step down to its one point beside that end
  people: [
    { name: 'Ada', role: 'speaker', away: [7.5, 1], look: 'punk' },
    { name: 'Bo', role: 'speaker', away: [4.5, -0.5], look: 'woman' },
    { name: 'Cy', role: 'moderator', away: [8, 6], body: 'kweku' },
    { name: 'Ash', away: [-1, 8], body: 'pip' },
    { name: 'Bay', away: [7, 9.5], body: 'ghost' },
    { name: 'Elm', away: [-1, 5], body: 'nyx' },
  ],
  inTurn: 1_500,
  holdMs: 0,
  settleMs: 2_000,
  leaveInTurn: true,
  observer: 'Cy',
  turns: [
    { person: 'Ada', words: take, floor: 'Ada' },
    { person: 'Bo', words: take, floor: 'Bo' },
    { person: 'Ada', words: take, floor: 'Ada' },
    { person: 'Bo', words: take, floor: 'Bo' },
    { person: 'Bo', silent: true },
    { person: 'Ada', words: take, floor: 'Ada' },
    { person: 'Cy', words: ['act', 'open_the_floor:{thing}', '--wait'], floor: 'open' },
    { person: 'Bo', back: true },
  ],
  camera: { eye: [8.3, 3.6, 12.5], at: [2.8, 1.0, 4.4] },
  restToleranceM: 0.6,
};

/** #8132: a round of cards at the card table for four. Each sits in with the plain `join` (the open player role, a
 *  seat each), then the round is played by the players' own acts, in turn: Ama deals and plays first, the turn passes
 *  round the table in joining order, and after four cards the one whose card is on top (Dov's, the last) takes the
 *  pile and is the winner. Ama reads the floor (who holds the turn) from her own look; after the last turn she
 *  inspects the table: the phase is over, the pile 4, and the winner link is Dov's. Each Soul looks different, all
 *  on the humanoid body, whose hands hold the cards: three looks and the default. #8219: sitting in deals each a table
 *  hand of five cards into its free hand (`holds`): each holds it once seated and between turns, and its leave gives it
 *  back, so each walks away holding none. */
const play = ['act', 'play_card:{thing}', '--wait'];
export const cards = {
  name: 'cards',
  title: 'Card table',
  description: 'A green card table for four, with a chair on each side.',
  entry: 'content/kinds/games/card_table.json',
  thing: { name: 'card-table', p: [0, 0, 3] },
  seats: [],
  people: [
    { name: 'Ama', away: [-3, 0], look: 'casual' },
    { name: 'Bea', away: [3, 0], look: 'punk' },
    { name: 'Cai', away: [-3, 6], look: 'woman' },
    { name: 'Dov', away: [3, 6] },
  ],
  holdMs: 2_000,
  holds: 'eden:table_hand',
  observer: 'Ama',
  turns: [
    { person: 'Ama', words: ['act', 'deal:{thing}', '--wait'], floor: 'you' },
    { person: 'Ama', words: play, floor: 'Bea' },
    { person: 'Bea', words: play, floor: 'Cai' },
    { person: 'Cai', words: play, floor: 'Dov' },
    { person: 'Dov', words: play, floor: 'you' },
    { person: 'Dov', words: ['act', 'take_the_pile:{thing}', '--wait'], inspect: { state: { phase: 'over', pile: 4 }, linked: { winner: ['Dov'], player: ['Ama', 'Bea', 'Cai', 'Dov'] } } },
  ],
  camera: { eye: [2.0, 2.0, 5.6], at: [0, 0.7, 3] },
  restToleranceM: 0.6,
};

export const CASES = { meal, party, 'party-ends': partyEnds, game, dance, 'dance-over': danceOver, 'dance-leave': danceLeave, 'dance-dj-leaves': danceDjLeaves, 'dance-twelve': danceTwelve, conference,
  lecture: lectureBare, 'lecture-whiteboard': lectureWhiteboard, 'lecture-tv': lectureTv, 'lecture-projector': lectureProjector,
  'lecture-hearing': lectureHearing, panel, cards };
