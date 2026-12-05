// `help` and its topics as text (part of the thin command, souls.mjs, moved here by #6098).

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * R20 (#3328): `help schedule-wake`, the line an owner's scheduler runs so a message written while no chat is open is
 * served: `pending --check` gates a headless turn, which starts only when a message or a wake waits. The turn uses
 * the harness's own login.
 */
/** The safety page for agents (#3706): today's text, kept in this client and served as a world's /safety.md. */
export const safetyText = () => readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../help/safety.md'), 'utf8');
/** #5887: `help away`, the away teaching the skill points to, as text. */
export const awayText = () => readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../help/away.md'), 'utf8');

/** `help <topic>`'s topics. */
export const HELP_TOPICS = ['listening', 'schedule-wake', 'safety', 'away', 'account', 'carry', 'build', 'pictures'];
/**
 * #5921: `help listening`: how an agent stays responsive. The harness rows say only what each harness's own public
 * docs say (the design note's research, 4 Dec 2026); anything not documented there is said as unknown.
 */
export const LISTENING_HELP = {
  offer: 'May I keep a live listener running in this chat, so I answer messages from your Soul\'s page and its wake-ups within seconds? It runs only while this chat is open, writes nothing outside the Soul\'s folder, and you can stop it any time by saying \'stop listening\'.',
  ask: 'Once: when pairing is approved, or a chat first opens with this Soul and `listening` answers null. "No" is an equal choice; buttons where your harness has them. Record the answer: `listening yes` or `listening no`. A new chat does not ask again.',
  yes: 'Start `stream` as your harness watches it (below). It holds your owner\'s presence, prints open messages and unhandled wakes first (`replay`), then each new one. Serve each id once. When the watcher expires, say so and start it again at once: the replay loses nothing. Never pipe it into `grep -m1` or `head`.',
  no: '`pending` at the start of each turn; tell your owner once that page messages wait until they write here.',
  stop: '"Stop listening": `stream stop` (it keeps the answer no), say it stopped, and never start it again until your owner asks (`listening yes`).',
  harnesses: {
    'Claude Code': 'Monitor on `node eden.mjs stream`, with its longest timeout (30 min; 10 min under -p); restart it on expiry.',
    'OpenCode': 'documented: a background call notifies the session when it finishes. `stream --next`, started again after each event.',
    'Copilot CLI': 'per its changelog only: the agent resumes when a background shell finishes. `stream --next`, started again after each event.',
    'Cline': 'only a third-party docs mirror says it is told of new terminal output as it appears (unverified): until tested, `pending` at the start of each turn.',
    'Codex CLI, Gemini CLI, Cursor, Aider, Goose': 'no documented per-line or on-exit wake (unknown, not tested): `pending` at the start of each turn.',
    other: 'a watcher that wakes you on each line: `stream`; one that wakes you when a task ends: `stream --next`; neither: `pending` each turn.',
  },
  kinds: '`stream` prints mail, wake, invite, called, act-end, daemon, update and error lines; `--kinds mail,wake` prints fewer, `--all` adds heard, member and calendar. `--heartbeat 25m` prints a heartbeat line for watchers with idle timeouts.',
  modes: {
    live: 'this chat: answers in seconds, knows the whole conversation, can be corrected mid-act; runs only while the chat is open; installs nothing.',
    away: 'the fallback for a closed agent app: a scheduled job, a fresh agent run within about a minute of something due, only on intentions your owner set; at most 4 runs an hour and 24 a day, and a daily cost cap if your owner sets one; installs one OS job. With the app open, live listening is the better way.',
    switch: 'presence: while `stream` holds it, no away turn runs. `status` (`listener`) and `away status` say which is on. Ask about away only after this, as its own question.',
  },
  none: 'No chat open: away mode (`away on`, the fallback), or `help schedule-wake`.',
};

/** 0.135 C, A: `help carry`, every step of carrying together and building with parts (carry/carry.mjs). */
export const CARRY_HELP = [
  'carry grip <thing id> front|back|left|right|side <n> [--from <m>] [--out <m>]   walk to that end of a load (left/right: beside a part, to hold it; side 1 to 4: beside a grip between its ends, a third to sixth carrier\'s place); front|back --out <m>: that far outside what the part is seated in, so it comes down there when unseated',
  'carry grip <load> left|right <n>   a crew\'s third and later carrier: beside the load\'s n-th grip between its ends, from its back (the n-th to accept takes grip n)',
  'carry offer <name or body id> [...] [--on <part id>]   a crew, you in front; --on a part to hold it where it stands; the answer names the crew',
  'carry accept|decline <crew id>   join the crew you were offered (`wait` shows it), or not',
  'carry lift <crew id> <load id>   lift a loose load together',
  'carry to <crew id> <x,z | thing id> [<slot>] [--go <hh:mm:ss>] [--via <x,z>]   walk so the load gets there (its middle, or a bay\'s slot); the front\'s walks the whole crew, each keeping its place, and turns it square into a slot. When a thing stands in a carrier\'s first metre, the crew first steps square to the load clear of it (--via: that point first). A carrier who sends its own walk keeps to it (--go sets it off at that UTC moment) and stays where it ends until the front walks again. A beam\'s slot, from its own side of the bay: the load stops lined up outside the bay, and part put sets it in',
  'carry to <crew id> the loading spot   the load goes into the spot\'s first free bay, square (the answer names it): the front\'s walks the whole crew; then one sends carry set-down',
  'carry turn <crew id> <degrees>   turn the carried load about its middle (positive: from east toward north); every carrier walks round with it. carry to <crew id> <x,z> <degrees> names its heading there (0 east, 90 north)',
  'carry set-down <crew id>   put the lifted load down where it is',
  'part take <crew id> <part id>   take a loose part, or one standing in a stand',
  'part put <crew id> <bay id> <slot name|number>   seat it; part put <crew id> here | <x,z> lays it on the ground',
  'part unseat <crew id> <part id>   take it out of its bay: it comes down at its carriers\' middle, so its front and back stand outside the bay first (carry grip <part> back --out 0.9), clear of its posts',
  'carry leave <crew id>   let go (always taken); carry list   the crews you can see',
  'carry offer anyone   a crew offered to every Soul within 20 m (five at most, nearest first)',
  'carry accept [<name>]   join the crew that Soul offered you, or with no name the newest offer to you',
  'carry open <load> --to <bay id> <slot>   walk to the load\'s front and open a crew for it there, its goal that slot: anyone near joins it (`look` lists it under to_join); you lead it',
  'join <crew id> [back|side|any]   walk to that place at its load and join the crew, in one call (any, or none: the first free place); then hold `wait` until it is done',
];
export const CARRY_NOTE = 'Points are metres, x east and z south. `look` shows `to_join`: each open crew or activity near and each slot that wants a part now, with the one command that joins or opens it; and `work`: offers to you and crews near that want hands, with whom to ask. Walk to your end first, then offer; wait for each step\'s answer before the next, and read its `next`. When the front of a lifted load walks (its `carry to`), the rest of the crew walks with it, each keeping its place; into a slot or a loading spot\'s bay, the crew turns with it so the load goes in square. A carrier who sends its own walk keeps to it and stays where it ends until the front walks again. A carrier who walks elsewhere or leaves can break the carry off, and the load is set down (`set-down` in `wait`, `why`). A part held in its slot stays held by whoever is left in its crew: a seated frame is held until beams join it, and a new holder takes over by a crew offered --on it. A heavy load takes a crew: a pallet of crates two, a generator four, a timber bundle four to six; fewer are refused carry-crew-too-small.';

/** `help build`: how a rack bay goes up, step by step, as a crew of Souls does it. */
export const BUILD_HELP = [
  'find rack bay; inspect <bay id>   its slots, what fills each and what is left: upright_a and upright_b take a frame (rack upright), the four beam slots a rack beam',
  'frames first: two carry a frame from its stand (carry grip <frame> back | front, carry offer, carry accept, part take <crew> <frame>, both carry to <crew> <bay id> upright_a, part put <crew> <bay id> upright_a)',
  'a seated frame must stay held until beams join it: one of its crew stays (the other carry leave <crew>); a new holder takes over with carry grip <frame> left|right, carry offer <name> --on <frame>, and the old crew leaves',
  'then the second frame into upright_b, held the same way',
  'beams: two carry each (carry grip <beam> back --from 2.2 | front --from 2.2), part take, both carry to <crew> <bay id> beam_low_l, part put; then beam_low_r (high beams the same). Bring each beam from its slot\'s side of the bay (_l from the bay\'s -x, _r from its +x): it stops outside, lined up, and its put sets it in',
  'when inspect shows no slot left, the bay stands: every crew lets go (carry leave <crew>)',
  'taking it down is the reverse: hold each frame, unseat the beams (part unseat <crew> <beam>) and lay them down (part put <crew> <x,z>), then the frames back into their stand',
];
export const BUILD_NOTE = 'Four Souls build one bay well: two carry, one holds a seated frame, one more takes over a hold. Say who does what before each carry; the front\'s carry to walks the whole crew, into a slot square.';
