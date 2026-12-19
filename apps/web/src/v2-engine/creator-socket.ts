// 0.133 G1: the old god panel on a world the new engine runs. The panel's undo, redo and weather are the creator's own
// edits on the gateway's creator socket, signed in with a token the session exchange gives for the page's sign-in
// (gatewayd `creator.rs`, `POST /v2/creator-token`); its command box goes to the creator's agent through the gateway
// mailbox (as the owner's box does for a Soul, owner-mailbox.ts), so the agent's `listen` prints it. 0.133 item 6: the
// panel's Build places, moves and removes a thing with the same verb's batch (place, move and remove, as the creator
// client's `souls-god place|move|remove` send them; god-ui/BuildBar.tsx). Nothing outside v2/ imports from it (K14), so
// the session and the edit's bytes follow v2/web/src/panel/session.ts and edit.ts (T10's intent, `souls:edit`) rather
// than importing them.
// The token stays in memory only.
import { Backoff, MailBox, BoxSocket, NothingOwned, V2OwnerMailbox, v2MailboxPlace, v2World, viewToken, type MailboxPlace } from './owner-mailbox.ts';
import { session as pageSession } from '../auth-session.ts';
import { asksExchangeFirst, godHint } from '../god-ui/god-early.ts';
import type { AgentInbox } from '../AgentMessageBox.tsx';
import { readKept, turnedBy, turnedNote, type KeptEdit } from './kept-edits.ts';
import { buildNodes } from './creator-build.ts';

/** An id as T3 writes it: `[scope, counter]`. */
export type IdValue = [Uint8Array, number];
/** A version: lineage, zone, epoch, sequence (T3). */
export type Version = [Uint8Array, IdValue, number, number];
/** A point in a parent's frame, µm (T4). */
export type Spot = { x: number; y: number; z: number };
/** A turn `[w, x, y, z]`, each scaled by 2^30, as the stream's nodes carry it. */
export type Turn = [number, number, number, number];
/** One operation of a build batch (`replica::edit::wire`): a place names its new thing by a number of the batch until the
 *  receipt maps it; a move keeps the thing's facing and slot when given them. */
export type Op =
  | { op: 'place'; name: number; kind: string; parent: string; at: Spot; on?: boolean; fields?: Map<number, unknown> }
  | { op: 'move'; node: string; at: Spot; rot?: Turn; slot?: number | null }
  | { op: 'remove'; node: string };
/** What an edit asks: a batch of sets (weather and a lightning strike; an id or [] for where new Souls arrive, #5006), a build batch, or an undo or a redo of the newest edit (G4).
 *  `kept` asks and changes nothing: the edits the world keeps for undo, the newest (0) or those before that `first` (#8862). */
export type Asked = { undo: 'undo' | 'redo' } | { kept: number } | { sets: { node: string; field: number; value: string | number | number[] | IdValue | [] | Map<number, Uint8Array> }[] } | { ops: Op[] };
/** An answer, as the panel reads it: a receipt lists the log entries that carried the edit out, and maps a place's batch name
 *  to its new id (`<scope hex>.<counter>`). */
export type Frame =
  | { t: 'outcome'; name: string }
  | { t: 'receipt'; sequence: number; version: Version | null; entries: number[]; names: Map<number, string> }
  | { t: 'refused'; sequence: number; version: Version | null; reason: string }
  | { t: 'kept'; sequence: number; version: Version | null; edits: KeptEdit[]; older: number }
  | { t: 'other' };
type Cbor = { encode(v: unknown): Uint8Array; decode(b: Uint8Array, o: { useMaps: true }): unknown };

export const VERB = 'souls:edit';
/** Refusals an edit is sent again once for: planned against a version since changed, or numbered under a sequence the
 *  creator's agent has out at that moment (gatewayd `SEQUENCE_IN_USE`, #5006). */
const AGAIN = new Set(['edit.stale', 'intent.seq-in-use']);
/** The gateway's protocol version (v2/web/src/source/socket.ts `PROTOCOL`). */
const PROTOCOL = 2;
const EXPIRY = 9223372036854775807n;
/** G4's undo parameter (`replica::edit::wire`): `{5: 1}` undoes the newest edit, `{5: 2}` redoes. */
const UNDO = 5;
/** #8862: `{8: first}` asks for the kept edits; a world before it refuses the bytes unread, under no sequence. */
const KEPT = 8, UNREAD = 'intent.edit-not-a-batch';
/** The most pages of kept edits one read of the list asks for (64 each). */
const KEPT_PAGES = 16;
/** How long one question for the kept edits waits: the list and an undo's note go on without the answer. */
const TOLD_WITHIN_MS = 3_000;
/** One page of the kept edits, or null: a world that does not tell them, or none told in time. */
async function keptPage(s: CreatorSession, before: number): Promise<Extract<Frame, { t: 'kept' }> | null> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<null>((ok) => { timer = setTimeout(() => ok(null), TOLD_WITHIN_MS); });
  const a = await Promise.race([s.edit({ kept: before }).catch(() => null), late]).finally(() => clearTimeout(timer));
  return a?.t === 'kept' ? a : null;
}
export const ZERO: Version = [new Uint8Array(16), [new Uint8Array(16), 0], 0, 0];

const bytes = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (x) => parseInt(x, 16));
/** An id from the page's text, `<scope hex>.<counter>` (the stream's) or `<scope hex>-<counter>` (a grant's). */
export function idOf(text: string): IdValue {
  const m = /^([0-9a-f]{32})[.-](\d+)$/.exec(text);
  if (!m) throw new Error(`not an id: ${text}`);
  return [bytes(m[1]!), Number(m[2])];
}
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
const num = (v: unknown) => Number(v as number | bigint);
const sequenceOf = (v: Version | null) => (v ? num(v[3]) : 0);

const IDENTITY: Turn = [1 << 30, 0, 0, 0];
/** A whole number, never -0 (cborg writes -0 as a float, which T0's integers are not). */
const whole = (v: number) => Math.round(v) || 0;
/** A spot `{1: position, 2: orientation, 3: support, 4: slot}`: held by its slot when it has one, else on nothing (as a
 *  place `--at` and a move `--at` are). */
function spotValue(s: Spot, rot: Turn = IDENTITY, slot: number | null = null, on: IdValue | null = null): Map<number, unknown> {
  const support = on ? new Map<number, unknown>([[1, 1], [2, on], [3, 0]]) : new Map([[1, slot === null ? 0 : 2]]); // K41: on a surface, as a shape
  const m = new Map<number, unknown>([[1, [s.x, s.y, s.z].map(whole)], [2, rot.map(whole)], [3, support]]);
  if (slot !== null) m.set(4, slot);
  return m;
}

/** One build operation's value (`replica::edit::wire`): place `{1: 1, 2: name, 3: kind, 4: kind's hash, 5: parent, 6:
 *  spot, 8: fields}`, move `{1: 2, 2: node, 3: spot}`, remove `{1: 4, 2: node}`. */
export function opValue(o: Op): Map<number, unknown> {
  if (o.op === 'remove') return new Map<number, unknown>([[1, 4], [2, idOf(o.node)]]);
  if (o.op === 'move') return new Map<number, unknown>([[1, 2], [2, idOf(o.node)], [3, spotValue(o.at, o.rot, o.slot ?? null)]]);
  const [plain, h] = o.kind.split('@');
  const m = new Map<number, unknown>([[1, 1], [2, o.name], [3, plain]]);
  if (h) m.set(4, bytes(h));
  m.set(5, idOf(o.parent));
  m.set(6, spotValue(o.at, IDENTITY, null, o.on ? idOf(o.parent) : null));
  if (o.fields?.size) m.set(8, o.fields);
  return m;
}

/** The edit intent's value (v2/web/src/panel/edit.ts `editIntent`): by the creator, its sequence, planned against `basis`. */
export function intentOf(creator: IdValue, sequence: number, basis: Version, asked: Asked): Map<number, unknown> {
  const params = 'undo' in asked
    ? new Map<number, unknown>([[UNDO, asked.undo === 'undo' ? 1 : 2]])
    : 'kept' in asked ? new Map<number, unknown>([[KEPT, asked.kept]])
    : 'ops' in asked ? new Map<number, unknown>([[1, asked.ops.map(opValue)]])
    : new Map<number, unknown>([[1, asked.sets.map((s) => new Map<number, unknown>([[1, 3], [2, idOf(s.node)], [3, s.field], [4, s.value]]))]]);
  return new Map<number, unknown>([[1, new Map<number, unknown>([[1, 2], [2, creator]])], [2, VERB], [4, params], [5, sequence], [6, basis], [7, EXPIRY]]);
}

/** One binary frame from the gateway: the sign-in's outcome `{4: name}`, or an answer `{1: version, 2: answer}`. */
export function readFrame(v: unknown): Frame {
  if (!(v instanceof Map)) return { t: 'other' };
  if (typeof v.get(4) === 'string') return { t: 'outcome', name: v.get(4) };
  const a = v.get(2);
  if (!(a instanceof Map)) return { t: 'other' };
  const version = Array.isArray(v.get(1)) ? (v.get(1) as Version) : null, sequence = num(a.get(2)), kind = num(a.get(3));
  if (kind === 1) {
    const names = new Map<number, string>();
    if (a.get(6) instanceof Map) for (const [n, id] of a.get(6) as Map<unknown, IdValue>) if (Array.isArray(id)) names.set(num(n), `${hex(id[0])}.${num(id[1])}`);
    return { t: 'receipt', sequence, version, entries: Array.isArray(a.get(5)) ? (a.get(5) as unknown[]).map(num) : [], names };
  }
  if (kind === 6) return { t: 'kept', sequence, version, edits: readKept(a.get(4)), older: num(a.get(5)) };
  if (kind === 2 || kind === 5) return { t: 'refused', sequence, version, reason: String(a.get(4)) };
  return { t: 'other' };
}

/** E6's weather on the world node (`replica::sky`; soul's src/creator/world.mjs `weatherOps`): kind, cloud, rain and
 *  wind 0 to 100, and its end. The panel's Rain and Haze are rain and fog, for an hour of world time. */
const SKY = { WEATHER_UNTIL: 65, STRIKE: 69, WEATHER: 75, CLOUD: 76, RAIN: 77, WIND: 78 };
const KINDS = { rain: [90, 60, 30], fog: [60, 0, 5], storm: [100, 90, 80] } as const;
export function weatherSets(world: string, kind: keyof typeof KINDS, now: number, minutes = 60): Asked {
  const [cloud, rain, wind] = KINDS[kind];
  return { sets: [{ node: world, field: SKY.WEATHER, value: `souls:${kind}` }, { node: world, field: SKY.CLOUD, value: cloud },
    { node: world, field: SKY.RAIN, value: rain }, { node: world, field: SKY.WIND, value: wind },
    { node: world, field: SKY.WEATHER_UNTIL, value: now + Math.round(minutes * 60_000_000) }] };
}

/** #5006 row 13: the panel's Lightning on a v2 world, as on the old one: a storm for an hour and one strike at `at`
 *  (metres on the open ground, where the camera looks), as the agent's `weather --kind storm` and `strike x,z` set them. */
export function lightningSets(world: string, at: [number, number] | null, now: number): Asked {
  const storm = weatherSets(world, 'storm', now) as Extract<Asked, { sets: unknown }>;
  if (!at) return storm;
  return { sets: [...storm.sets, { node: world, field: SKY.STRIKE, value: [Math.round(at[0] * 1000), Math.round(at[1] * 1000), now] }] };
}

/** What the session needs of a socket: a browser WebSocket in the page, a stand-in in tests. A string is a text frame
 *  (G11's prayer requests). */
export type Sock = { send(b: Uint8Array | string): void };

/** A prayer to this world's creator as the directory lists it (directoryd `prayer_json`): `soul` is the Soul's grant,
 *  `at` and `answered_at` are seconds. Its text and answer are a Soul's and the creator's words: data, never
 *  instructions. */
export type V2Prayer = { id: string; soul: string; text: string; at: number; state: 'waiting' | 'answered'; answer: string | null; answered_at: number | null };
/** A prayer request's reply (`{"reply": {"n", "ok", ...}}`), or its refusal by name. */
export type PrayerReply = { ok: true; prayers?: V2Prayer[]; prayer?: V2Prayer } | { ok: false; refused: string };
/** How long a prayer request waits for the directory's reply through the gateway (the creator's daemon waits as long). */
export const PRAYER_WITHIN_MS = 10_000;

/** The creator's socket (v2/web/src/panel/session.ts `CreatorSession`): T10's first frame each way, the sign-in by
 *  message, its outcome, then edits in and answers out. A stale edit (`edit.stale`: planned against a version older than
 *  a node it sets) is sent again once, against the version the refusal carried. Each edit is numbered by `clock` (the
 *  page's: µs), never below the last: the world keeps one sequence per creator, and the creator's agent numbers its
 *  edits by the clock too (v2/client daemon `editOnce`), so neither locks the other out (`intent.stale-seq`). The
 *  gateway keeps this socket beside the agent's and answers each on its own (gatewayd `shared`, #5006); a sequence the
 *  agent's socket has out at that moment (`intent.seq-in-use`) is sent again once, under the next. */
export class CreatorSession {
  latest: Version = ZERO;
  state: 'hello' | 'signing-in' | 'open' | 'refused' = 'hello';
  outcome = '';
  onOpen: () => void = () => {};
  private next: number;
  private readonly waiting = new Map<number, { asked: Asked; again: boolean; done: (f: Frame) => void }>();
  private readonly asks = new Map<number, (r: PrayerReply) => void>();
  private askN = 0;
  private readonly sock: Sock;
  private readonly cbor: Cbor;
  private readonly creator: IdValue;
  private readonly token: string;
  private readonly clock: () => number;
  constructor(sock: Sock, cbor: Cbor, creator: IdValue, token: string, first: number, clock: () => number = () => 0) {
    this.sock = sock; this.cbor = cbor; this.creator = creator; this.token = token; this.clock = clock;
    this.next = first;
    sock.send(cbor.encode(new Map<number, unknown>([[1, PROTOCOL], [2, new Uint8Array(0)]])));
  }

  frame(b: Uint8Array): void {
    if (this.state === 'hello') {
      this.state = 'signing-in';
      this.sock.send(this.cbor.encode(new Map([[1, this.token]])));
      return;
    }
    let v: unknown;
    try { v = this.cbor.decode(b, { useMaps: true }); } catch { return; }
    const f = readFrame(v);
    if (f.t === 'outcome') {
      this.outcome = f.name;
      this.state = f.name.startsWith('stream.') ? 'open' : 'refused';
      if (this.state === 'open') this.onOpen();
      return;
    }
    if (f.t !== 'receipt' && f.t !== 'refused' && f.t !== 'kept') return;
    // #8862: a world that does not know the question answers its bytes under no sequence: every question out is it
    if (f.t === 'refused' && f.reason === UNREAD && Number.isNaN(f.sequence)) {
      for (const [n, w] of [...this.waiting]) if ('kept' in w.asked) { this.waiting.delete(n); w.done(f); }
      return;
    }
    if (sequenceOf(f.version) > sequenceOf(this.latest)) this.latest = f.version!;
    const w = this.waiting.get(f.sequence);
    if (!w) return;
    this.waiting.delete(f.sequence);
    if (f.t === 'refused' && AGAIN.has(f.reason) && w.again) return void this.send(w.asked, false, w.done);
    w.done(f);
  }

  /** Sends one edit; its answer, when the world gives it. */
  edit(asked: Asked): Promise<Frame> {
    if (this.state !== 'open') return Promise.reject(new Error('the creator is not signed in'));
    return new Promise((done) => this.send(asked, true, done));
  }

  /** The socket closed: every edit still waiting is answered `creator.closed`, so no press waits for ever (the edit may
   *  still have been made: its answer is the world's, kept for a resume this page does not make). */
  closed(): void {
    for (const [sequence, w] of this.waiting) w.done({ t: 'refused', sequence, version: null, reason: CLOSED });
    this.waiting.clear();
    for (const done of [...this.asks.values()]) done({ ok: false, refused: CLOSED });
  }

  /** G11 (#3335; #5006 row 15): a prayer request as a text frame (`{"prayers": {"n", "all"}}`, `{"answer": {"n", "id",
   *  "text"}}`), which the gateway passes to the directory with this socket's grant; the directory's reply comes back
   *  on this socket alone, matched by `n`. A reply not come within `within` ms is refused `prayer.unanswered`. */
  ask(kind: 'prayers' | 'answer', body: Record<string, unknown>, within = PRAYER_WITHIN_MS): Promise<PrayerReply> {
    if (this.state !== 'open') return Promise.reject(new Error('the creator is not signed in'));
    const n = ++this.askN;
    return new Promise((ok) => {
      const t = setTimeout(() => done({ ok: false, refused: 'prayer.unanswered' }), within);
      const done = (r: PrayerReply) => { clearTimeout(t); this.asks.delete(n); ok(r); };
      this.asks.set(n, done);
      this.sock.send(JSON.stringify({ [kind]: { ...body, n } }));
    });
  }

  /** A text frame from the gateway: the reply to one of this socket's prayer requests; anything else is not this
   *  session's (the creator's mailbox has its own socket). */
  text(raw: string): void {
    let f: unknown;
    try { f = JSON.parse(raw); } catch { return; }
    const r = (f as { reply?: { n?: unknown; ok?: unknown; refused?: unknown } } | null)?.reply;
    if (!r || typeof r.n !== 'number') return;
    const done = this.asks.get(r.n);
    if (!done) return;
    done(typeof r.refused === 'string' ? { ok: false, refused: r.refused } : { ...r, ok: true } as PrayerReply);
  }

  private send(asked: Asked, again: boolean, done: (f: Frame) => void): void {
    const sequence = Math.max(this.next, Math.floor(this.clock()));
    this.next = sequence + 1;
    this.waiting.set(sequence, { asked, again, done });
    this.sock.send(this.cbor.encode(intentOf(this.creator, sequence, this.latest, asked)));
  }
}

/** The page's session as the exchange takes it: the directory's test sign-in by name (`?as=`, a local `dev:<name>`) as
 *  `test:<name>`, else the provider's token. */
async function sessionOf(place: MailboxPlace): Promise<string> {
  if ('testName' in place.session) return `test:${place.session.testName}`;
  const t = await pageSession().getToken().catch(() => null);
  if (!t) throw new Error('Sign in first.');
  return t.startsWith('dev:') ? `test:${t.slice(4)}` : t;
}

/** #8060: whether the creator's agent was connected as the gateway answered the exchange. */
type AgentNow = { connected: boolean };
/** #8060: how long that word stands in for the box's own, which comes once its socket has signed in. */
export const AGENT_NOW_MS = 30_000;

/** The session exchange (`POST /v2/creator-token` beside the gateway's socket): the creator's token and grant, or the
 *  refusal by name (`not-the-creator`, `session-refused`). */
export async function creatorToken(place: MailboxPlace, post: typeof fetch = fetch, session = sessionOf): Promise<{ token: string; grant: string; agent?: AgentNow }> {
  // beside the socket: `/w/<world>/v2/ws` → `/w/<world>/v2/creator-token` (the front door's route), `/v2/ws` → `/v2/creator-token`
  const url = new URL('creator-token', place.gateway.replace(/^ws/, 'http'));
  const res = await post(url.href, { method: 'POST', headers: { authorization: `Bearer ${await session(place)}` }, cache: 'no-store', credentials: 'omit', referrerPolicy: 'no-referrer' });
  const body = await res.json().catch(() => ({})) as { token?: string; grant?: string; refused?: string; agent?: { grant?: unknown; connected?: unknown; listening?: unknown } };
  if (!res.ok || !body.token || !body.grant) throw new Error(body.refused ?? `the gateway said ${res.status}`);
  const a = body.agent, agent = a?.grant === body.grant && typeof a.connected === 'boolean' ? { connected: a.connected } : null;
  return { token: body.token, grant: body.grant, ...(agent ? { agent } : {}) };
}

// The inline config as owner-mailbox.ts read it when the page loaded: this module loads later (the panel imports it on
// demand), after the page's main has deleted the inline config, so a read here found none and named no gateway.
const placeNow = (stream: string) => (stream === v2World() ? v2MailboxPlace() : null);

/** The world as the page's stream reader has it (use-v2-souls.ts `__soulsV2`): its own node and its time now. */
const worldNow = () => (window as unknown as { __soulsV2?: { world?: string | null; newestTo?: number | null } }).__soulsV2 ?? null;

/** Whether the exchange is worth asking: the directory's view token lists a creator grant for this account. A person
 *  with none (a visitor, an owner of Souls only) is not asked for, so a world with no creator (Eden: the gateway's
 *  `no-creator`, a 404) logs nothing on a normal visit (first day, 25 Nov). A view the directory cannot give now leaves it
 *  to the exchange, as before. */
export async function mayCreate(place: MailboxPlace, view: (p: MailboxPlace) => Promise<{ owned: readonly { grant: string }[] }> = viewToken): Promise<boolean> {
  try { return creatorGrant((await view(place)).owned) !== null; } catch (e) { return !(e instanceof NothingOwned); }
}

/** Whether the exchange's refusal stands for this page's sign-in: the account is not the world's creator, the world
 *  has none, or the page names no gateway. Anything else (`creator-authority-unavailable` while a new world's gateway
 *  waits for its creator, a directory out of reach, a 5xx) can pass, so it is asked again (27 Nov: a world New world
 *  made never showed its creator God Mode). */
export const settledRefusal = (refused: string): boolean => ['not-the-creator', 'no-creator', 'no-gateway', 'session-refused'].includes(refused);

/** The panel's creator on a v2 world: the exchange, the socket and the creator's mailbox. One a page and sign-in. */
export class V2Creator {
  private session: Promise<CreatorSession> | null = null;
  private box: V2OwnerMailbox | null = null;
  private readonly stream: string;
  constructor(stream: string) { this.stream = stream; }

  /** Whether the signed-in person is this world's creator (the exchange answers) and its creator grant, the one its
   *  agent pairs with (`souls-god.mjs pair <world> --creator <grant>`), or the refusal's name. */
  who(): Promise<{ creator: true; grant: string } | { creator: false; refused: string }> {
    this.whoAsked ??= (async () => {
      const place = placeNow(this.stream);
      if (!place) return { creator: false as const, refused: 'no-gateway' };
      // #7516: a browser this world's owner used before asks the exchange at once (one round trip less before God Mode
      // knows its owner); anyone else is first checked against the directory's view, as before
      const hinted = asksExchangeFirst(godHint(), pageSession());
      // #8060: and its box's socket starts now, beside the exchange, so God Mode knows whether the agent is connected
      // as soon as the directory's view token comes, not a socket's connection after the exchange has answered
      if (hinted) void this.mailbox().ready.catch(() => {});
      if (!hinted && !(await mayCreate(place))) return { creator: false as const, refused: 'not-the-creator' };
      try {
        const got = await creatorToken(place);
        this.exchanged = { at: Date.now(), got };
        this.agentNow = got.agent ? { at: Date.now(), ...got.agent } : null;
        return { creator: true as const, grant: got.grant };
      } catch (e) { return { creator: false as const, refused: (e as Error).message }; }
    })();
    const asked = this.whoAsked;
    // A refusal that can pass (the gateway not yet holding the world's creator, a 503) is asked again on the status's
    // next poll; a settled one (not this world's creator, a world with none) is kept for the page's sign-in.
    void asked.then((w) => { if (!w.creator && !settledRefusal(w.refused) && this.whoAsked === asked) this.whoAsked = null; });
    return asked;
  }
  private whoAsked: Promise<{ creator: true; grant: string } | { creator: false; refused: string }> | null = null;
  /** #7516: the exchange `who` just made, taken once by the socket opened soon after it (the mailbox, on God's open) */
  private exchanged: { at: number; got: { token: string; grant: string } } | null = null;

  /** #8060: the exchange's word on the agent, for the panel until the box has its own (`AGENT_NOW_MS` at most). */
  private agentNow: { at: number; connected: boolean } | null = null;
  private saidNow(): { at: number; connected: boolean } | null { return this.agentNow && Date.now() - this.agentNow.at < AGENT_NOW_MS ? this.agentNow : null; }

  private open(): Promise<CreatorSession> {
    this.session ??= (async () => {
      const place = placeNow(this.stream);
      if (!place) throw new Error('This world\'s gateway is not reachable from this page.');
      const fresh = this.exchanged && Date.now() - this.exchanged.at < 30_000 ? this.exchanged.got : null;
      this.exchanged = null;
      const [{ token, grant }, cborg] = await Promise.all([fresh ?? creatorToken(place), import('cborg')]);
      const ws = new WebSocket(place.gateway);
      ws.binaryType = 'arraybuffer';
      return await new Promise<CreatorSession>((ok, fail) => {
        ws.onopen = () => {
          const s = new CreatorSession({ send: (b) => ws.send(b as Uint8Array<ArrayBuffer> | string) }, cborg as unknown as Cbor, idOf(grant.replace(/^creator-/, '')), token, Date.now() * 1000, () => Date.now() * 1000);
          s.onOpen = () => ok(s);
          ws.onmessage = (e) => { if (typeof e.data === 'string') s.text(e.data); else s.frame(new Uint8Array(e.data as ArrayBuffer)); };
          ws.onclose = () => { this.session = null; s.closed(); if (s.state !== 'open') fail(new Error(s.outcome || 'the creator socket closed')); };
        };
        ws.onerror = () => fail(new Error('the creator socket could not open'));
      });
    })();
    this.session.catch(() => { this.session = null; });
    return this.session;
  }

  /** One edit; the words the panel's note shows: what was done, or the refusal by name (and what it means, for one of
   *  build safety's). */
  async edit(asked: Asked, done: string): Promise<string> {
    return (await this.answer(asked, done)).said;
  }

  /** One edit and its receipt's names (a place's new id), or the refusal as `edit` throws it. */
  async answer(asked: Asked, done: string): Promise<{ said: string; names: Map<number, string> }> {
    const f = await (await this.open()).edit(asked);
    if (f.t === 'receipt') return { said: done, names: f.names };
    throw new Error(f.t === 'refused' ? refusalText(f.reason) : 'The world did not answer.');
  }

  /** #5006 row 7: the world's kind entries (`GET /v2/entries` beside the gateway's socket, signed in with a creator's
   *  token as a paired client's pairing fetches them, #3760), which Build's catalogue reads; null when the gateway gives
   *  none. Asked once a page. */
  entries(post: typeof fetch = fetch): Promise<unknown[] | null> {
    this.entriesAsked ??= (async () => {
      const place = placeNow(this.stream);
      if (!place) return null;
      const { token } = await creatorToken(place, post);
      const r = await post(new URL('entries', place.gateway.replace(/^ws/, 'http')).href, { headers: { authorization: `Bearer ${token}` }, credentials: 'omit', referrerPolicy: 'no-referrer' });
      const list: unknown = r.ok ? await r.json().catch(() => null) : null;
      return Array.isArray(list) ? list : null;
    })().catch(() => null);
    return this.entriesAsked;
  }
  private entriesAsked: Promise<unknown[] | null> | null = null;

  /** The newest edit undone, or the newest undo redone, and what that took back or brought back, by name (#8862); the
   *  general words when the world does not tell it. */
  async undo(which: 'undo' | 'redo'): Promise<string> {
    const s = await this.open(), f = await s.edit({ undo: which }), done = which === 'undo' ? 'Undid the newest edit.' : 'Redid the newest undone edit.';
    if (f.t !== 'receipt') throw new Error(f.t === 'refused' ? refusalText(f.reason) : 'The world did not answer.');
    const a = f.entries.length ? await keptPage(s, 0) : null, e = a ? turnedBy(a.edits, which, f.entries) : null;
    return e ? turnedNote(e, which, buildNodes()) : done;
  }

  /** #8862: this creator's edits the world still keeps for undo, newest first, back to world time `from` (µs), or null
   *  from a world that does not tell them. Read from the world's memory on this socket: nothing public, nothing kept. */
  async kept(from: number): Promise<KeptEdit[] | null> {
    const s = await this.open(), out: KeptEdit[] = [];
    for (let page = 0, before = 0; page < KEPT_PAGES; page++) {
      const a = await keptPage(s, before);
      if (!a) { if (page) break; return null; }
      out.push(...a.edits);
      const last = a.edits.at(-1);
      if (!a.older || !last || (last.turned ?? last.at) < from) break;
      before = last.first;
    }
    return out;
  }

  weather(kind: 'rain' | 'fog'): Promise<string> {
    const w = worldNow();
    if (!w?.world || typeof w.newestTo !== 'number') return Promise.reject(new Error('The world\'s sky is not loaded yet.'));
    return this.edit(weatherSets(w.world, kind, w.newestTo), kind === 'rain' ? 'Rain.' : 'Haze.');
  }

  /** A storm and a strike at `at` (metres), one edit (#5006 row 13). */
  lightning(at: [number, number] | null): Promise<string> {
    const w = worldNow();
    if (!w?.world || typeof w.newestTo !== 'number') return Promise.reject(new Error('The world\'s sky is not loaded yet.'));
    return this.edit(lightningSets(w.world, at, w.newestTo), 'Lightning.');
  }

  /** The prayers to this world's creator (G11): waiting ones first, oldest first; with `all`, the answered ones after.
   *  The directory lists only the worlds this creator's grant is the creator of. */
  async prayers(all = false): Promise<V2Prayer[]> {
    const r = await (await this.open()).ask('prayers', { all });
    if (!r.ok) throw new Error(prayerRefusal(r.refused));
    return r.prayers ?? [];
  }

  /** The creator's answer to prayer `id` (again, if answered before): it reaches the Soul's agent (its `wait`). */
  async answerPrayer(id: string, text: string): Promise<V2Prayer | null> {
    const r = await (await this.open()).ask('answer', { id, text });
    if (!r.ok) throw new Error(prayerRefusal(r.refused));
    return r.prayer ?? null;
  }

  /** The old command box's inbox (god-store.ts `GodInbox`) from the creator's mailbox: `text` sent first when given.
   *  Connected while the gateway says a socket is signed in for the creator's grant (#5006 rows 2 and 5: it said
   *  connected always, so the panel never showed the line to give the agent); listening then, away otherwise. #7517:
   *  `unknown` until the gateway has said either (its first word comes as the box's socket starts watching), so a page
   *  just loaded says it is checking, never that a connected agent is not connected. */
  async inbox(text?: string): Promise<{ v2: true; connected: boolean; unknown?: true; early?: number; presence: 'listening' | 'away'; lastSeenAt: null; latest: NonNullable<ReturnType<typeof ticketOf>> | null; log: NonNullable<ReturnType<typeof ticketOf>>[]; queued: number }> {
    const box = this.mailbox();
    // #8060: before the box is attached (it waits for the view token), the exchange has said whether the agent is
    // connected: the panel is told that, with the time it stands until (`early`), and reads the box once it speaks
    const early = (now: { at: number; connected: boolean }) => ({ v2: true as const, connected: now.connected, early: now.at + AGENT_NOW_MS, presence: now.connected ? 'listening' as const : 'away' as const, lastSeenAt: null, latest: null, log: [], queued: 0 });
    if (text === undefined) {
      // the box first: once it is attached its own word is read, never the exchange's
      const attached = box.ready.then(() => null);
      // a box that failed and waits to be made again asks the exchange nothing
      const word = this.failed === box ? [] : [this.who().then(() => this.saidNow() ?? new Promise<never>(() => {}))];
      const first = await Promise.race([attached, ...word])
        .catch((e) => { const now = this.saidNow(); if (now) return now; throw e; });
      if (first) return early(first);
    }
    const a = text === undefined ? await box.read() : await box.send(text), t = ticketOf(a), untold = a.link === undefined && !a.unavailable, now = untold ? this.saidNow() : null;
    if (now) return { ...early(now), latest: t, log: t ? [t] : [], queued: a.queued ?? 0 };
    return { v2: true, connected: a.connected, ...(untold ? { unknown: true as const } : {}), presence: a.connected ? 'listening' : 'away', lastSeenAt: null, latest: t, log: t ? [t] : [], queued: a.queued ?? 0 };
  }

  /** The creator's mailbox: the command box's words to the creator's agent (its `listen` prints them). */
  mailbox(): V2OwnerMailbox {
    if (this.box) return this.box;
    let settled = false;
    const box = this.box = new V2OwnerMailbox(async (self) => {
      const place = placeNow(this.stream);
      if (!place) throw new Error('This world\'s mailbox is not reachable from this page.');
      const renew = () => viewToken(place), asked = renew();
      // #8060: the box's socket connects and says hello while the directory answers for the view token (1.5 s on
      // soul.game), so the gateway's word on the agent comes one round trip after the token, not after five
      const sock = BoxSocket.early(place.gateway, asked, renew);
      const g = await asked;
      const w = await this.who(), own = creatorGrant(g.owned, w.creator ? w.grant : null);   // #8069: this world's grant
      if (!own) { settled = !w.creator && settledRefusal(w.refused); sock.stop(); throw new Error('You are not this world\'s creator.'); }
      self.attach(new MailBox(), sock, own);
    });
    box.watch(() => { for (const f of this.watchers) f(); });
    // #8060: a box that could not be made (the directory out of reach, a new world's creator not known yet) is made
    // again at the first read after a wait (1 s, doubling to a minute), as the panel says ("Trying again"); it was kept,
    // so the panel never knew. Not after a settled refusal: this person is not the creator.
    void box.ready.then(() => this.remake.reset(), () => {
      this.failed = box;
      if (!settled) setTimeout(() => { if (this.box === box) this.box = this.failed = null; }, this.remake.next());
    });
    return box;
  }
  /** #8060: the box that failed and is not made again yet, and the wait before it is. */
  private failed: V2OwnerMailbox | null = null;
  private readonly remake = new Backoff();
  /** `f` is told each time the creator's box changes (`V2OwnerMailbox.watch`), whichever box is the creator's by then. */
  watch(f: () => void): () => void { this.watchers.add(f); this.mailbox(); return () => { this.watchers.delete(f); }; }
  private readonly watchers = new Set<() => void>();
}

/** Build safety's refusals (AGENTS.md BUILDSAFE) and the plain words the panel shows beside the name (souls-god.mjs). */
export const BUILDSAFE: Record<string, string> = {
  'edit.would-bury': 'a Soul stands there now: wait until it has moved, or choose another place',
  'edit.would-cut-off': 'that would shut a Soul in: leave it a way out, or wait until it has moved',
  'edit.in-use': 'a Soul is using that thing: wait until it is done',
};
/** What a press answered when the creator's socket closed before the world answered it (`CreatorSession.closed`). */
export const CLOSED = 'creator.closed';
export const refusalText = (reason: string) => reason === CLOSED
  ? 'The world\'s answer did not reach this page (its connection closed): look at the world before you press again.'
  : `Refused: ${reason}${BUILDSAFE[reason] ? ` (${BUILDSAFE[reason]})` : ''}`;

/** A prayer request's refusal in the panel's words (directoryd `prayers.rs`; the gateway's when it has no directory). */
export const prayerRefusal = (name: string) => ({
  'prayer.not-found': 'That prayer is not one of this world\'s.',
  'prayer.not-the-creator': 'Only this world\'s creator answers its prayers.',
  'prayer.unanswered': 'The world did not answer in time. Try again.',
  'answer.empty': 'Write an answer first.',
  'answer.too-long': 'An answer is at most 4,000 characters.',
} as Record<string, string>)[name] ?? (name === CLOSED ? refusalText(CLOSED) : `Refused: ${name}`);

/** The creator's grant among a view token's grants (directoryd `view.rs`: `creator-<scope hex>-<counter>`): the box the
 *  creator's agent reads (gatewayd `mailbox.rs`: a Soul's, or a world's creator's). With `world`, this page's world's
 *  grant as its gateway's exchange named it (`who`), that grant alone, if the view holds it: an account can hold several
 *  creator grants, and the first may be another world's (#8069). Without it, any creator grant (`mayCreate`'s check). */
export const creatorGrant = (owned: readonly { grant: string }[], world?: string | null): string | null => world === undefined
  ? owned.find((o) => /^creator-[0-9a-f]{32}-\d+$/.test(o.grant))?.grant ?? null
  : owned.some((o) => o.grant === world) ? world : null;

/** The old command log's ticket for the box's newest message (god-store.ts `Ticket`). */
export function ticketOf(inbox: AgentInbox): { id: string; text: string; state: 'sent' | 'delivered' | 'acknowledged'; sentAt: number; reply?: string; outcome?: 'done' | 'failed' | 'withdrawn' } | null {
  const m = inbox.latest;
  if (!m) return null;
  return { id: m.id || 'sending', text: m.text, state: m.state, sentAt: m.sentAt ?? Date.now(), ...(m.reply ? { reply: m.reply } : {}), ...(m.outcome ? { outcome: m.outcome } : {}) };
}
