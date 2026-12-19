// #8862: the creator's own edits the world still keeps for undo, asked of the world on the creator's signed-in socket
// (`souls:edit` with `{8: first}`, v2/docs/intents.md rule 15) and answered to that socket alone. The public event index
// keeps silent on what is in a closed container, so God Mode's list, read from it (edit-log.ts), would have a gap: these
// fill it, in order with the rest, and say what an undo took back and a redo brought back. Nothing here is public.
import type { Edit } from './edit-log.ts';
import { shortKind, type BuildNode } from './creator-build.ts';

export type Did = 'placed' | 'moved' | 'changed' | 'removed';
/** A thing an edit touched (`replica::edit::kept`): its plain kind, and what it is in, or was in when removed. */
export type KeptThing = { did: Did; node: string; kind: string; parent: string | null; parentKind: string | null; closed: boolean };
export type KeptState = 'made' | 'undone' | 'redone';
/** An edit the world keeps: `first` the sequence of its last write's first entry, `at` when it was made and `turned`
 *  when it was last undone or redone (world µs), and how many `more` things it touched than it names. */
export type KeptEdit = { first: number; at: number; state: KeptState; turned: number | null; things: KeptThing[]; more: number };

const DID: readonly Did[] = ['placed', 'moved', 'changed', 'removed'];
const STATE: readonly KeptState[] = ['made', 'undone', 'redone'];
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
const idOf = (v: unknown) => (Array.isArray(v) && v[0] instanceof Uint8Array ? `${hex(v[0])}.${Number(v[1])}` : null);

/** The edits of an answer's field 4; one the page cannot read (a later world's) is left out. */
export function readKept(v: unknown): KeptEdit[] {
  if (!Array.isArray(v)) return [];
  return v.flatMap((e): KeptEdit[] => {
    if (!(e instanceof Map) || !Array.isArray(e.get(5))) return [];
    const state = STATE[Number(e.get(3))];
    if (!state) return [];
    const things = (e.get(5) as unknown[]).flatMap((t): KeptThing[] => {
      const did = t instanceof Map ? DID[Number(t.get(1)) - 1] : undefined, node = t instanceof Map ? idOf(t.get(2)) : null;
      if (!(t instanceof Map) || !did || !node) return [];
      const parent = idOf(t.get(4));
      return [{ did, node, kind: String(t.get(3)), parent, parentKind: parent ? String(t.get(5)) : null, closed: t.has(6) }];
    });
    return [{ first: Number(e.get(1)), at: Number(e.get(2)), state, turned: e.has(4) ? Number(e.get(4)) : null, things, more: Number(e.get(6) ?? 0) }];
  });
}

/** A thing as the page's stream names it, else by its kind: one in a closed container, or gone, is not in the stream. */
function named(nodes: ReadonlyMap<string, BuildNode> | null, id: string, kind: string): string {
  const n = nodes?.get(id);
  return n?.placeName ? n.placeName : `the ${shortKind(n?.kind ?? kind)}`;
}

/** The names, each once with how many share it: "the bench, the wall (3)", at most three and the rest counted. */
function listed(names: string[], more: number): string {
  const by = new Map<string, number>();
  for (const n of names) by.set(n, (by.get(n) ?? 0) + 1);
  const all = [...by].map(([n, c]) => ({ n: c > 1 ? `${n} (${c})` : n, c })), rest = all.slice(3).reduce((s, x) => s + x.c, more);
  return `${all.slice(0, 3).map((x) => x.n).join(', ')}${rest ? ` and ${rest} more` : ''}`;
}

/** What an edit did, its things by name: "placed the coffee mug in the chest; moved the bench". */
export function keptWords(e: KeptEdit, nodes: ReadonlyMap<string, BuildNode> | null): string {
  const parts = DID.flatMap((did) => {
    const things = e.things.filter((t) => t.did === did);
    if (!things.length) return [];
    const more = did === e.things.at(-1)!.did ? e.more : 0;
    const names = listed(things.map((t) => named(nodes, t.node, t.kind)), more);
    const ins = [...new Set(things.map((t) => t.parent))];
    const where = did === 'changed' || ins.length !== 1 || !ins[0] ? null : things[0]!;
    const into = !where ? '' : /:ground$/.test(where.parentKind!) ? (did === 'removed' ? ' from the ground' : ' on the ground')
      : `${did === 'removed' ? ' from' : did === 'moved' ? ' to' : ' in'} ${named(nodes, where.parent!, where.parentKind!)}`;
    return [`${did} ${names}${into}`];
  });
  return parts.join('; ') || 'edited';
}

/** The mark of an edit that touched a thing in a closed container: the public history does not show it. */
export const IN_CLOSED = 'inside a closed container';
export const inClosed = (e: KeptEdit) => e.things.some((t) => t.closed);

/** What an empty list says; `told`: whether the world told its kept edits. One that does not (an older world, or one that
 *  cannot be asked now) leaves the closed containers out. */
export const emptyWords = (told: boolean) => told ? 'No edits in the last week. Each place, move, change, undo and redo shows here.'
  : 'No edits to show from the last week. Each place, move, change, undo and redo shows here, but not those inside a closed container: Undo may take back one of them.';
/** What the list says of closed containers, so that a gap has its reason. */
export const closedWords = (told: boolean) => told
  ? 'Edits inside a closed container are listed only to you, and only while they can be undone: until the world restarts, or you make a new edit after undoing them.'
  : 'Edits inside a closed container are not listed here now: Undo may take back one the list does not show.';

/** One line of the list, as the world told it: the edit made, undone or redone at that time. */
export type Told = { kept: KeptEdit; as: KeptState };
/** "Placed the coffee mug in the chest", "Undid: placed the coffee mug in the chest". */
export function toldWords({ kept, as }: Told, nodes: ReadonlyMap<string, BuildNode> | null): string {
  const words = keptWords(kept, nodes);
  return as === 'made' ? words[0]!.toUpperCase() + words.slice(1) : `${as === 'undone' ? 'Undid' : 'Redid'}: ${words}`;
}

/** The public list with the creator's kept edits: an edit in both is told by name, and one the public index keeps silent
 *  on is put in by its time. Only the part of time the list has read (`from`, its oldest edit's when there is an earlier
 *  page, else null) is filled, so an earlier page never comes before its turn. Newest first. */
export function withKept(edits: readonly Edit[], kept: readonly KeptEdit[], me: string, from: number | null): (Edit & { told?: Told })[] {
  const told = new Map<number, Told>();
  for (const k of kept) {
    told.set(k.at, { kept: k, as: 'made' });
    if (k.turned !== null && k.state !== 'made') told.set(k.turned, { kept: k, as: k.state });
  }
  const out: (Edit & { told?: Told })[] = edits.map((e) => {
    const t = e.creator === me ? told.get(e.at) : undefined;
    if (!t) return e;
    told.delete(e.at);
    return { ...e, told: t };
  });
  for (const [at, t] of told) if (from === null || at >= from) out.push({ at, creator: me, rows: [], told: t });
  return out.sort((a, b) => b.at - a.at || a.creator.localeCompare(b.creator));
}

/** What the undo or redo whose receipt came at version `at` took back or brought back, or null when the world no longer
 *  says: the newest edit so turned before that version. One turned since, by the creator's agent, is not it. */
export const turnedBy = (kept: readonly KeptEdit[], which: 'undo' | 'redo', at: number): KeptEdit | null =>
  kept.filter((e) => e.state === (which === 'undo' ? 'undone' : 'redone') && e.first < at).sort((a, b) => b.first - a.first)[0] ?? null;

/** The press's note: "Undid: placed the coffee mug in the chest (inside a closed container)." */
export function turnedNote(e: KeptEdit, which: 'undo' | 'redo', nodes: ReadonlyMap<string, BuildNode> | null): string {
  return `${toldWords({ kept: e, as: which === 'undo' ? 'undone' : 'redone' }, nodes)}${inClosed(e) ? ` (${IN_CLOSED})` : ''}.`;
}
