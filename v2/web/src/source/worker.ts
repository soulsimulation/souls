// The stream's worker (V5, #2714): fetches V1's pointer and parts, plays each part on R1's replica (WASM) in number
// order, and reads back the nodes the part changed, so the page's thread only draws. Started by `StreamSource`.
// The words path (V1b, #3361): it hands on each part's `souls:said` events (replica's event query) and a body's name
// and description (fields 30, 31), each with its words from the part's text file `<n>.text` (`[[reference, words],
// ...]`, the public audience's, written by V1's writer beside the part), kept by reference across parts. A named
// place's name (import-eden's field 4, a SHA-256 of its words) is a `[hash, words]` row of the same files (#3574).
import init, { StreamPlayer, readPointer } from 'replica';
import { decode, encode } from 'cborg';
import { publicSoul, type MoveRec, type RunEndRec, type NodeRec, type PartRec, type Pointer, type SaidRec, type SnapshotRec } from './source.ts';
import { happenedInPart } from '../sound/record.ts';
import { readChanged } from './changed.ts';
import { LateWords, readWords } from './late-words.ts';
import { skyFields } from '../sky/record.ts';
import { BEHIND_US, CUT_US } from '../clock/clock.ts';
import { fieldsOf } from '../kinds/state.ts';
import { firstPointer } from './first-pointer.ts';

/** Parts fetched at once from the one played (#3822): a joiner far behind is not one round trip a part. */
const AHEAD = 16;

type Msg = { t: 'snapshot'; s: SnapshotRec } | { t: 'pointer'; p: Pointer } | { t: 'part'; p: PartRec } | { t: 'error'; message: string };
// This worker's own scope, taken once: a test harness that loads several workers in one process gives each its own.
const scope = self as unknown as Worker;
const post = (m: Msg, transfer: Transferable[] = []) => scope.postMessage(m, transfer);

const num = (v: unknown): number => (typeof v === 'bigint' ? Number(v) : (v as number));
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
type IdValue = [Uint8Array, number];
const key = (id: IdValue) => `${hex(id[0])}.${num(id[1])}`;
/** The id a `key` was made of. */
const idOf = (k: string): IdValue => { const [tag, n] = k.split('.') as [string, string]; return [Uint8Array.from(tag.match(/../g) ?? [], (x) => parseInt(x, 16)), Number(n)]; };
const rows = (v: unknown) => (v as unknown[][] | undefined)?.map((r) => r.map(num));

async function get(url: URL): Promise<Uint8Array | null> {
  const res = await fetch(url, { cache: 'no-store' });
  return res.ok ? new Uint8Array(await res.arrayBuffer()) : null;
}

/** #7986: how many times words are read before the page goes on without them (late-words.ts then asks for them), and the
 *  wait before the second (then twice it before the third); how long such a read may take, then and later. */
const WORDS_TRIES = 3;
const WORDS_RETRY_MS = 250;
/** #7986: a world that has written no part for this long is still: it writes one each half second while anything moves. */
const STILL_MS = 1000;
const WORDS_MS = 5000;
const LATE_MS = 90_000;

function readPtr(bytes: Uint8Array): StreamPointer {
  const p = JSON.parse(readPointer(bytes));
  return { newest: p.newest, newestTo: p.newestTo ?? null, period: p.period, anchorWorld: p.anchorWorld, anchorWallMs: p.anchorWallMs, quietUntil: p.quietUntil ?? null, header: p.header, ...(p.baseline ? { baseline: p.baseline, generation: p.generation } : {}), ...(p.legacyHash ? { legacyVersion: p.legacyVersion, legacyNext: p.legacyNext, legacyHash: p.legacyHash } : {}), ...(p.handoffFrom ? { handoffFrom: p.handoffFrom } : {}), ...(p.asleep ? { asleep: true, stillUntil: p.stillUntil ?? null } : {}) };
}

/** The reference in a `{21: id}` value, as the page keys it, or null. */
const refOf = (v: unknown): string | null => {
  const id = v instanceof Map ? (v.get(21) as IdValue | undefined) : undefined;
  return id ? key(id) : null;
};
/** The key of a name's hash (field 4), kept apart from `{21: id}` references. */
const nameKey = (b: Uint8Array) => `n:${hex(b)}`;
const SAID = 'souls:said';
const SAID_PRIVATELY = 'souls:said-privately'; // #3775: who spoke in a private conversation, and when; no words
const PLACE_NAME = 4;
const MOVED = 'souls:form-move', RUN_ENDED = 'souls:form-ended';
const NAME = 30;
const DESCRIPTION = 31;
const COURSE = 80; // a moving node's course (#3603)

function nodeRec(v: Map<number, unknown>): NodeRec {
  const pose = v.get(7) as Map<number, unknown> | undefined;
  const moved = v.get(8) as Map<number, unknown> | undefined;
  const f = (v.get(6) as Map<number, unknown>) ?? new Map();
  const rec: NodeRec = {
    id: key(v.get(1) as IdValue),
    kind: v.get(2) as string,
    parent: v.has(3) ? key(v.get(3) as IdValue) : null,
    slot: v.has(4) ? num(v.get(4)) : null,
    pos: ((pose?.get(2) as unknown[]) ?? [0, 0, 0]).map(num) as NodeRec['pos'],
    rot: ((pose?.get(3) as unknown[]) ?? [1 << 30, 0, 0, 0]).map(num) as NodeRec['rot'],
    at: moved ? num(moved.get(1)) : null,
    soul: publicSoul(v.get(9)),
  };
  // The importer's fields share numbers with a kind's own state fields (a fridge's `open` is field 1): each is read
  // only in the shape the importer writes it.
  const o = f.get(1);
  if (o instanceof Uint8Array) rec.origin = new TextDecoder().decode(o);
  else if (typeof o === 'string' && f.get(2) instanceof Uint8Array) (rec.defines = o), (rec.entry = f.get(2) as Uint8Array); // #3697: a creator's kind
  if (Array.isArray(f.get(11))) rec.outline = rows(f.get(11));
  if (Array.isArray(f.get(12))) rec.solids = rows(f.get(12));
  if (Array.isArray(f.get(13))) rec.slots = rows(f.get(13));
  if (f.has(14)) rec.surfaces = (f.get(14) as unknown[][]).map((r) => [num(r[0]), rows(r[1])!]);
  if (f.has(18)) rec.waterLevel = num(f.get(18));
  if (f.has(23)) rec.scale = num(f.get(23));
  if (f.has(24)) rec.tileSize = num(f.get(24));
  if (f.has(25)) rec.tiles = (f.get(25) as unknown[][]).map((t) => [num(t[0]), num(t[1]), t[2] as Uint8Array, t[3] as Uint8Array]);
  if (f.has(NAME)) rec.name = refOf(f.get(NAME));
  if (f.has(DESCRIPTION)) rec.description = refOf(f.get(DESCRIPTION));
  if (f.has(COURSE)) rec.course = encode(f.get(COURSE)); // #3603: re-encoded canonically, as the record holds it
  if (f.has(32)) rec.body = hex(f.get(32) as Uint8Array);
  if (f.get(33) instanceof Uint8Array) (rec as NodeRec & { look?: string }).look = new TextDecoder().decode(f.get(33) as Uint8Array); // V3: a Soul's own look's params (G2)
  const placeName = f.get(PLACE_NAME);
  if (placeName instanceof Uint8Array && placeName.length === 32) rec.placeName = nameKey(placeName);
  const fields = fieldsOf(f); // #3871: its kind's state, by field number
  if (fields) rec.fields = fields;
  const sky = skyFields(f); // V19: the world node's day, night and weather
  if (sky) rec.sky = sky;
  return rec;
}

/** B2's move record (`replica::moves::MoveRecord::to_value`, its texts as bytes): `{1: body, 2: move, 5: target, 7: start,
 * 8: [phase end, ...], 9: {1: at, 2: how} once ended}`; `run` is the entry's field 1, a form's run (a number) or an
 * activity (an id). */
function moveRec(m: Map<number, unknown>, run?: unknown): MoveRec {
  const ends = (m.get(8) as unknown[]).map(num), raw = m.get(2), start = num(m.get(7));
  const name = raw instanceof Uint8Array ? new TextDecoder().decode(raw) : raw;
  if (typeof name !== 'string' || !ends.length || !Number.isFinite(start)) throw new Error('not a move record');
  const rec: MoveRec = { body: key(m.get(1) as IdValue), name, start, ends, target: m.has(5) ? key(m.get(5) as IdValue) : null };
  if (typeof run === 'number' || typeof run === 'bigint') rec.run = String(run);
  else if (Array.isArray(run)) rec.run = key(run as IdValue);
  const e = m.get(9);
  if (e instanceof Map) rec.ended = { at: num(e.get(1)), how: e.get(2) instanceof Uint8Array ? new TextDecoder().decode(e.get(2) as Uint8Array) : String(e.get(2)) };
  return rec;
}

type StreamPointer = Pointer & { header: string; baseline?: string; generation?: string; legacyVersion?: number; legacyNext?: number; legacyHash?: string; handoffFrom?: string };

async function run(stream: URL) {
  await init();
  // #8398: a fresh world's stream has no pointer until its first flush; wait for it, showing no error.
  let ptr = readPtr(await firstPointer(() => get(new URL('pointer', stream)))) as StreamPointer;
  let player: StreamPlayer;
  let active: string | undefined;
  let version = 0;
  let busy = false;
  let quiet: number | null = null;
  const words = new Map<string, string>();
  /** #7986: the known nodes that name words the page does not hold (lost, late or hidden), and whether any words have
   *  come since those were last looked at: a node whose words came is said again with the next part (`filled`), or at once in a still world. */
  const lacking = new Map<string, string[]>();
  let came = false;
  /** When a part was last played, by this page's clock. */
  let playedAt = -Infinity;
  const known = new Map<string, NodeRec>();
  let drawn = new Set<string>();
  const text = new TextDecoder();
  const path = (p: StreamPointer, file: string) => p.generation ? `g/${p.generation}/${file}` : file;
  const addWords = (b: Uint8Array | null) => {
    if (!b) return;
    for (const [id, w] of decode(b, { useMaps: true }) as [IdValue | Uint8Array, Uint8Array][]) came = true, words.set(id instanceof Uint8Array ? nameKey(id) : key(id), text.decode(w));
  };
  // A part's file (`suffix` '') or its words ('.text'), with the next AHEAD the pointer names already asked for.
  const fetching = new Map<string, Promise<Uint8Array | null>>();
  const partFile = (p: StreamPointer, n: number, suffix: string): Promise<Uint8Array | null> => {
    for (let k = n; k < n + AHEAD && k <= (p.newest ?? n); k++) {
      const file = path(p, `${k}${suffix}`);
      if (!fetching.has(file)) fetching.set(file, get(new URL(file, stream)).catch(() => null));
    }
    const file = path(p, `${n}${suffix}`);
    const bytes = fetching.get(file) ?? get(new URL(file, stream));
    fetching.delete(file);
    return bytes;
  };
  // #7986: a part's words file holds only the words new to a reader, so a lost one is not repaired by a later part. It is
  // lost unless its bytes came whole (the writer puts one beside every part before the pointer names the part). It is
  // read again at once, `tries` in all and only while such reads do not keep failing, and then left to `late`: the page plays on.
  const late = new LateWords((b) => addWords(b), LATE_MS);
  const wordsFile = async (file: string, first: Promise<Uint8Array | null>, tries: number): Promise<Uint8Array | null> => {
    const url = new URL(file, stream);
    let b = await first.catch(() => null);
    for (let k = 1; !b && k < tries && !late.failing; k++) {
      await new Promise((resolve) => setTimeout(resolve, WORDS_RETRY_MS * k));
      b = await readWords(url, WORDS_MS);
    }
    if (!b) late.add(url);
    return b;
  };
  const partWords = (p: StreamPointer, n: number, tries: number) => wordsFile(path(p, `${n}.text`), partFile(p, n, '.text'), tries);
  const query = (q: Map<number, unknown>) => decode(player.query(encode(q)), { useMaps: true });
  const resolveWords = (nodes: NodeRec[]) => {
    for (const r of nodes) {
      const lacks = [r.name, r.description, r.placeName].filter((x): x is string => !!x && !words.has(x));
      if (lacks.length) lacking.set(r.id, lacks); else lacking.delete(r.id);
      if (r.name) r.name = words.get(r.name) ?? null;
      if (r.description) r.description = words.get(r.description) ?? null;
      if (r.placeName) r.placeName = words.get(r.placeName) ?? null;
    }
  };
  // Preserve opaque local records in the WASM/public copy and here. Drawing may only observe a complete actual
  // public frame chain; a missing private frame is never an identity/world transform.
  const drawable = (id: string): boolean => {
    const seen = new Set<string>();
    for (let depth = 0; depth <= 32; depth++) {
      if (seen.has(id)) return false;
      seen.add(id);
      const n = known.get(id);
      if (!n) return false;
      if (n.parent === null) return true;
      id = n.parent;
    }
    return false;
  };
  const observe = (nodes: NodeRec[], removed: string[], samples: PartRec['samples'], rest?: Omit<PartRec, 'nodes' | 'removed' | 'samples'>) => {
    for (const id of removed) { known.delete(id); lacking.delete(id); }
    for (const node of nodes) known.set(node.id, node);
    const next = new Set([...known.keys()].filter(drawable));
    const changed = new Set(nodes.map(n => n.id));
    const visible = [...next].filter(id => changed.has(id) || !drawn.has(id)).map(id => {
      const n = known.get(id)!;
      return { ...n, ...(n.tiles ? { tiles: n.tiles.map(t => [t[0], t[1], t[2].slice(), t[3].slice()] as NonNullable<NodeRec['tiles']>[number]) } : {}) };
    });
    const gone = [...drawn].filter(id => !next.has(id));
    drawn = next;
    const transfer: Transferable[] = [];
    // A retained unresolved record may become drawable later; transfer fresh buffers, retaining its exact bytes.
    for (const n of visible) for (const t of n.tiles ?? []) transfer.push(t[2].buffer as ArrayBuffer, t[3].buffer as ArrayBuffer);
    if (rest) post({ t: 'part', p: { ...rest, nodes: visible, removed: gone, samples: samples.filter(s => next.has(s[0])) } }, transfer);
    else post({ t: 'snapshot', s: { nodes: visible, removed: gone } }, transfer);
  };
  const install = async (p: StreamPointer) => {
    const header = await get(new URL(`../../../headers/${p.header}`, stream));
    if (!header) throw new Error('no header');
    if (!p.generation) { player = new StreamPlayer(header); active = undefined; return; }
    if (!/^[0-9a-f]{64}$/.test(p.generation) || p.baseline !== p.generation) throw new Error('stream-generation-record');
    const baseline = await get(new URL(path(p, 'baseline'), stream));
    if (!baseline || hex(new Uint8Array(await crypto.subtle.digest('SHA-256', baseline as BufferSource))) !== p.baseline) throw new Error('stream-baseline-hash');
    const nextPlayer = StreamPlayer.fromBaseline(header, baseline);
    let nodes: NodeRec[], nextVersion: number;
    try {
      const baselineRecord = decode(baseline, { useMaps: true }) as Map<number, unknown>;
      nextVersion = num((baselineRecord.get(3) as Map<number, unknown>).get(1));
      if (p.legacyHash && nextPlayer.publicHash() !== p.legacyHash) throw new Error('stream-handoff-baseline');
      late.clear(); // this baseline's words hold all its state names; not had, the picture is shown without them
      addWords(await wordsFile(path(p, 'baseline.text'), get(new URL(path(p, 'baseline.text'), stream)), WORDS_TRIES));
      nodes = (decode(nextPlayer.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(nodeRec);
    } catch (error) { nextPlayer.free(); throw error; }
    const previous = player;
    player = nextPlayer; version = nextVersion; active = p.generation;
    previous?.free();
    resolveWords(nodes);
    showAll(nodes);
  };
  // The whole public copy as one snapshot: what a baseline or a catch-up shows.
  const showAll = (nodes: NodeRec[]) => {
    const present = new Set(nodes.map(n => n.id));
    observe(nodes, [...known.keys()].filter(id => !present.has(id)), []);
  };
  // #3822: a joiner far behind plays the parts the clock would cut past anyway (more than BEHIND_US + CUT_US before
  // the newest) deferred: no digest each, nothing read back or posted. The state they make is then checked against
  // the newest claimed digest once and shown as one snapshot; the parts after it play as before.
  const catchUp = async (p: StreamPointer, last: number): Promise<boolean> => {
    let any = false;
    while (Number(player.next()) <= last) {
      const n = Number(player.next());
      const said = partFile(p, n, '.text').catch(() => null);
      const bytes = await partFile(p, n, '');
      if (!bytes) break;
      version = JSON.parse(player.playDeferred(bytes)).version;
      addWords(await wordsFile(path(p, `${n}.text`), said, 1));
      any = true;
      playedAt = performance.now();
    }
    if (!any) return false;
    player.verify();
    const nodes = (decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(nodeRec);
    resolveWords(nodes);
    showAll(nodes);
    return true;
  };
  // #7986: the nodes whose words came since they were last said, but those the part itself says, as they are now.
  const filled = (said: Set<string>): NodeRec[] => {
    if (!came) return [];
    came = false;
    const ids = [...lacking].filter(([id, refs]) => !said.has(id) && refs.some((x) => words.has(x))).map(([id]) => idOf(id));
    if (!ids.length) return [];
    const now = readChanged(ids, key,
      (id) => query(new Map<number, unknown>([[1, 1], [2, id]])) as Map<number, unknown>,
      () => new Map((decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(v => [key(v.get(1) as IdValue), v])),
      nodeRec);
    for (const id of now.removed) lacking.delete(id);
    return now.nodes;
  };
  const playOne = async (p: StreamPointer): Promise<boolean> => {
    const n = Number(player.next());
    const bytes = await partFile(p, n, '');
    if (!bytes) return false;
    // #3822: the state's digest is worked out once a batch, at the newest part, not at each one before it.
    const played = JSON.parse(n < (p.newest ?? n) ? player.playDeferred(bytes) : player.play(bytes));
    const changed = query(new Map<number, unknown>([[1, 5], [2, version]])) as [IdValue, number][];
    version = played.version;
    playedAt = performance.now();
    const { nodes, removed } = readChanged(
      changed.map(([id]) => id), key,
      (id) => query(new Map<number, unknown>([[1, 1], [2, id]])) as Map<number, unknown>,
      () => new Map((decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(v => [key(v.get(1) as IdValue), v])),
      nodeRec,
    );
    const samples = JSON.parse(player.samples());
    let happened: PartRec['happened'] = [];
    try { happened = happenedInPart(bytes); } catch { /* sound observes only a successfully played part */ }
    const events = decode(player.events(), { useMaps: true }) as Map<number, unknown>[];
    const said: SaidRec[] = [], moves: MoveRec[] = [], runEnds: RunEndRec[] = [];
    for (const e of events) {
      if (e.get(1) === SAID_PRIVATELY) {
        const f = e.get(2) as Map<number, unknown>, conv = f.get(1) as IdValue | undefined;
        if (conv) said.push({ speaker: key(e.get(3) as IdValue), at: num(e.get(4)), length: 0, reach: 0, ref: `private:${key(conv)}`, words: null,
          private: { conversation: key(conv), members: ((f.get(3) ?? []) as IdValue[]).map(key) } });
        continue;
      }
      if (e.get(1) === MOVED || e.get(1) === RUN_ENDED) {
        const f = e.get(2) as Map<number, unknown>;
        try {
          if (e.get(1) === RUN_ENDED) runEnds.push({ body: key(f.get(2) as IdValue), at: num(e.get(4)), how: text.decode(f.get(3) as Uint8Array) });
          else moves.push(moveRec(f.get(3) as Map<number, unknown>, f.get(1)));
        } catch { /* a record the page cannot read is not drawn */ }
        continue;
      }
      if (e.get(1) !== SAID) continue;
      const f = e.get(2) as Map<number, unknown>, ref = refOf(f.get(1));
      if (ref) said.push({ speaker: key(e.get(3) as IdValue), at: num(e.get(4)), length: num(f.get(4)), reach: num(f.get(2)), ref, words: null });
    }
    const refs = [...said.filter(x => !x.private).map(x => x.ref), ...nodes.flatMap(r => [r.name, r.description, r.placeName])].filter((r): r is string => !!r);
    // #7986: while a known node lacks words, each part's are read, not waited for: a part may bring those of a node it
    // does not change (words restored after a hide).
    if (refs.some(r => !words.has(r))) addWords(await partWords(p, n, WORDS_TRIES));
    else if (lacking.size) void partWords(p, n, 1).then(addWords).catch((e) => post({ t: 'error', message: String((e as Error)?.stack ?? e) }));
    else fetching.delete(path(p, `${n}.text`)); // a read ahead not needed
    nodes.push(...filled(new Set([...removed, ...nodes.map(r => r.id)])));
    for (const x of said) if (!x.private) x.words = words.get(x.ref) ?? null;
    resolveWords(nodes);
    observe(nodes, removed, samples, { number: played.number, from: played.from, to: played.to, hash: played.hash, said, happened, moves, runEnds });
    return true;
  };
  const tell = () => {
    const q = ptr.quietUntil;
    if (q !== null && (ptr.newest === null || Number(player.next()) > ptr.newest)) quiet = Math.max(quiet ?? q, q);
    post({ t: 'pointer', p: { ...ptr, quietUntil: quiet } });
  };
  await install(ptr);
  const poll = async () => {
    if (busy) return;
    busy = true;
    try {
      const b = await get(new URL('pointer', stream));
      const latest = b ? readPtr(b) as StreamPointer : ptr;
      if (latest.generation !== active) {
        // #3825: the handoff names the generation it closes (none for the legacy stream). A viewer on it drains it and
        // crosses over; one further behind starts again from the newest baseline, as a new viewer does.
        const handoff = latest.legacyNext !== undefined && latest.legacyVersion !== undefined && !!latest.legacyHash && latest.handoffFrom === active;
        if (handoff) {
          // Drain exactly the old published bytes, even when its public terminal lies within a source Part. All of
          // them were written before the pointer named the next generation, so a missing one has been pruned.
          let drained = true;
          while (drained && Number(player.next()) < latest.legacyNext!) drained = await playOne(ptr);
          if (drained && (version !== latest.legacyVersion || player.publicHash() !== latest.legacyHash)) throw new Error('stream-handoff-state');
          if (!drained && active === undefined) return;
          // A live viewer on a generation holds the state the new baseline holds (the digest just checked): it goes on
          // in the new generation without fetching that baseline, and nothing on the page moves.
          if (drained && active !== undefined) {
            player.cross(latest.generation!, latest.legacyHash!); active = latest.generation;
            // #7986: words still missing are in the new baseline's, which holds all its state names
            if (late.size) { late.clear(); late.add(new URL(path(latest, 'baseline.text'), stream)); }
          }
          else await install(latest);
        } else if (!latest.generation) throw new Error('stream-generation-gap');
        else await install(latest);
      }
      ptr = latest;
      tell();
      const far = Math.ceil((BEHIND_US + CUT_US) / ptr.period);
      while (ptr.newest !== null && Number(player.next()) <= ptr.newest) {
        if (ptr.newest - Number(player.next()) > far) {
          if (!(await catchUp(ptr, ptr.newest - far))) break;
          continue;
        }
        if (!(await playOne(ptr))) break;
        if (Number(player.next()) > (ptr.newest ?? -1)) tell();
      }
      // #7986: a world that writes no part (none for STILL_MS) has none to say late words with: the page shows the whole
      // picture again with them, as a baseline does. While parts come a part says them, so nothing in motion is cut.
      if (came && performance.now() - playedAt >= STILL_MS && Number(player.next()) > (ptr.newest ?? -1)) {
        const nodes = filled(new Set()).length ? (decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(nodeRec) : [];
        if (nodes.length) { resolveWords(nodes); showAll(nodes); }
      }
    } catch (e) { post({ t: 'error', message: String((e as Error)?.stack ?? e) }); }
    finally { busy = false; }
  };
  await poll();
  setInterval(poll, 250);
}

scope.onmessage = (e: MessageEvent<{ stream: string }>) => {
  run(new URL(e.data.stream)).catch((err) => post({ t: 'error', message: String(err?.stack ?? err) }));
};
