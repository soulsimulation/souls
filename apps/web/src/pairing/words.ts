// #5006 row 4: the pairing card's words for what the agent asks. A creator's agent (`souls-god pair --creator`, the
// directory's `scope: "creator"`) asks to build the world as its creator, not to act as a Soul, and the card says so.
export type PairWords = {
  /** The card's heading. */
  heading: string;
  /** The warning under it. */
  warn: string;
  /** The term of the row that says what is asked ("Soul" for a Soul's request). */
  term: string;
  /** That row's value, or null for a Soul's (the card names the Soul). */
  what: string | null;
  /** What the card says once approved. */
  approved: string;
};

const CHECK = 'Approve only if you started this yourself, on a machine you control, and the code below matches the code on your own screen.';

/** The hosted connector identifies its Soul pairing requests with this label. */
export const isChatApp = (scope: unknown, label: unknown) => scope !== 'creator' && label === 'chat app';

/** A connector's internal redirect address is not a device name for the approval page. */
export const deviceName = (device: string) => device.startsWith('chat: ') ? 'a chat app' : device;

export function askedAgo(seconds: number): string {
  const [n, unit] = seconds < 90 ? [Math.floor(seconds), 'second'] : seconds < 5400 ? [Math.round(seconds / 60), 'minute']
    : seconds < 129600 ? [Math.round(seconds / 3600), 'hour'] : [Math.round(seconds / 86400), 'day'];
  return `${n} ${unit}${n === 1 ? '' : 's'} ago`;
}

/** An answered request's tombstone, as the directory's `/v1/pair/show` answers for a day after its answer (#5914). */
export type Answered = {
  state: 'approved' | 'declined' | 'refused';
  refusal?: string | null;
  device?: string;
  label?: string;
  scope?: string;
  name?: string | null;
  connected?: boolean;
  /** When it was answered, in seconds since the epoch. */
  at: number;
};

const when = (at: number) => new Date(at * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });

/** What the card says for a code already answered (#5914), in place of "Nothing to approve: unknown-code".
 *  `device: false` leaves out the computer's name (the world page never shows it). */
export function answeredLine(a: Answered, { device = true }: { device?: boolean } = {}): string {
  if (a.state === 'declined') return `Already declined, ${when(a.at)}. Nothing joined the world; to connect, ask the agent for a new code.`;
  // #6304 A3: a newer request from the same agent's folder replaced it
  if (a.state === 'refused' && a.refusal === 'superseded') return `Replaced, ${when(a.at)}: the agent asked again with a new code. Approve the newer request instead (it shows on the world page, or open its new link).`;
  if (a.state === 'refused' && a.refusal === 'soul-connected') return `Not approved, ${when(a.at)}: ${CONNECTED_FIX}`;
  if (a.state === 'refused') return `Already answered: refused (${a.refusal ?? 'no reason given'}), ${when(a.at)}. To try again, ask the agent for a new code.`;
  const who = `${a.label || 'The agent'}${device && a.device && !isChatApp(a.scope, a.label) ? ` on ${deviceName(a.device)}` : ''}`;
  const as = a.scope === 'creator' ? "this world's creator" : a.name ? a.name : 'your Soul';
  return a.connected
    ? `Already approved: ${who} is connected as ${as} since ${when(a.at)}.`
    : `Already approved, ${when(a.at)}: ${who} connects as ${as} when it next asks.`;
}

/** What an older directory's `soul-connected` means (#6304 G2: a current one moves the seat on approval instead). */
const CONNECTED_FIX = 'it was connected on another computer. Ask the agent to pair again; approving the new request moves it.';

/** #6304 G3: an approval's refusal in one plain sentence, with what fixes it. */
export function refusedLine(refused: unknown): string {
  const already = alreadyLine(refused);
  if (already) return already;
  if (refused === 'soul-connected') return `Not approved: ${CONNECTED_FIX}`;
  if (refused === 'not-the-creator') return 'Not approved: only this world\'s creator, signed in, can approve its agent.';
  if (refused === 'unknown-code') return 'Not approved: this code is no longer waiting. Ask the agent for a new code.';
  return `Not approved: ${String(refused ?? 'refused')}. Ask the agent for a new code.`;
}

/** The line for an approval or decline refused because the code was answered already (#5914), or null for another
 *  refusal. */
export function alreadyLine(refused: unknown): string | null {
  if (refused === 'already-approved') return 'Already approved. Nothing more to do here.';
  if (refused === 'already-declined') return 'Already declined. To connect, ask the agent for a new code.';
  if (refused === 'already-refused') return 'Already answered. To try again, ask the agent for a new code.';
  return null;
}

/** #6304 G1 (Gene, 6 Dec): what a creator's request says, on the /pair page and the world page's card alike, and
 *  nothing more: this heading, then Code, Device and Asked, then Approve this device and Decline. */
export const godHeading = (world?: string | null) => `An agent is asking for godmode in ${world?.trim() || 'your world'}`;
export const GOD_APPROVED = 'Approved. The agent now has godmode in your world.';

/** The card's words for a request of `scope` (the directory's `/v1/pair/show` answer); `world`, the world's name. */
export function pairWords(scope: unknown, world?: string | null, label?: unknown): PairWords {
  if (scope === 'creator') {
    // #6304 G1: no warning, no "Asks for" row
    return { heading: godHeading(world), warn: '', term: '', what: null, approved: GOD_APPROVED };
  }
  if (isChatApp(scope, label)) return {
    heading: 'A chat app is asking to act as your Soul',
    warn: 'Approve only if you started this yourself in your chat app and the code below matches the code on its authorization page. Anyone who sent you this link can be asking for your Soul.',
    term: 'Soul',
    what: null,
    approved: 'Approved. The chat app can now act as your Soul.',
  };
  return {
    heading: 'A device is asking to act as your Soul',
    warn: `${CHECK} Anyone who sent you this link can be asking for your Soul.`,
    term: 'Soul',
    what: null,
    approved: 'Approved. The device now holds your Soul.',
  };
}
