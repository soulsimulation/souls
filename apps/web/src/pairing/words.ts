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
  if (a.state === 'refused') return `Already answered: refused (${a.refusal ?? 'no reason given'}), ${when(a.at)}. To try again, ask the agent for a new code.`;
  const who = `${a.label || 'The agent'}${device && a.device ? ` on ${a.device}` : ''}`;
  const as = a.scope === 'creator' ? "this world's creator" : a.name ? a.name : 'your Soul';
  return a.connected
    ? `Already approved: ${who} is connected as ${as} since ${when(a.at)}.`
    : `Already approved, ${when(a.at)}: ${who} connects as ${as} when it next asks.`;
}

/** The line for an approval or decline refused because the code was answered already (#5914), or null for another
 *  refusal. */
export function alreadyLine(refused: unknown): string | null {
  if (refused === 'already-approved') return 'Already approved. Nothing more to do here.';
  if (refused === 'already-declined') return 'Already declined. To connect, ask the agent for a new code.';
  if (refused === 'already-refused') return 'Already answered. To try again, ask the agent for a new code.';
  return null;
}

/** The card's words for a request of `scope` (the directory's `/v1/pair/show` answer). */
export function pairWords(scope: unknown): PairWords {
  if (scope === 'creator') {
    return {
      heading: 'An agent is asking to build your world as its creator',
      warn: `${CHECK} Anyone who sent you this link can be asking to change your world.`,
      term: 'Asks for',
      what: 'your world, as its creator: to place, move and remove things, and to set its weather and sky',
      approved: 'Approved. The agent can now build your world as its creator.',
    };
  }
  return {
    heading: 'A device is asking to act as your Soul',
    warn: `${CHECK} Anyone who sent you this link can be asking for your Soul.`,
    term: 'Soul',
    what: null,
    approved: 'Approved. The device now holds your Soul.',
  };
}
