// #5006 row 14: God Mode's edit log on a world the new engine runs. The creator's edits, newest first, a page at a time
// ("Earlier"), read from the world's public event index in its history export (v2-engine/edit-log.ts). That index keeps
// silent on a closed container, so the edits the world still keeps for undo are asked of the world too, on the creator's
// own socket (#8862, v2-engine/kept-edits.ts), and put in their place. Who: "You" for this creator's grant, else "Another creator". What: the edit's words, naming things as
// the page's stream shows them. When: world time ago. The first page is read again every REFRESH_MS while God Mode is
// open and no earlier page has been asked for (the world writes its open day's index at most every 5 s). GodPanel loads
// this module when the creator opens God Mode on such a world, so a visitor loads none of it.
import { useCallback, useEffect, useRef, useState } from 'react';
import { decode as cbor } from 'cborg';
import { editPage, editWords, fetchGet, type Edit, type EditRow } from '../v2-engine/edit-log.ts';
import { buildNodes } from '../v2-engine/creator-build.ts';
import { IN_CLOSED, inClosed, toldWords, withKept, type KeptEdit } from '../v2-engine/kept-edits.ts';
import { v2HistoryBase } from '../v2-engine/history.ts';
import { ago } from './GodModal.tsx';

export const REFRESH_MS = 10_000;
/** World time now, µs: the stream's newest (use-v2-souls.ts `__soulsV2`), else the clock (world time is wall time). */
const worldNowUs = () => {
  const t = (window as unknown as { __soulsV2?: { newestTo?: number | null } }).__soulsV2?.newestTo;
  return typeof t === 'number' ? t : Date.now() * 1000;
};

/** The edits the world still keeps for undo back to a world time, or null when it does not tell them (`V2Creator.kept`). */
type Kept = (from: number) => Promise<KeptEdit[] | null>;

/** The log, when the page reads this world's history export (history.ts `v2HistoryBase`); else nothing. */
export function EditLog({ grant, kept }: { grant: string | null; kept: Kept }) {
  const base = v2HistoryBase();
  return base ? <EditList base={base} grant={grant} kept={kept} /> : null;
}

function EditList({ base, grant, kept }: { base: string; grant: string | null; kept: Kept }) {
  const [edits, setEdits] = useState<Edit[] | null>(null);
  const [own, setOwn] = useState<KeptEdit[] | null>(null);
  const ask = useRef(kept); ask.current = kept;
  const [before, setBefore] = useState<number | null>(null);
  const [error, setError] = useState(''), [busy, setBusy] = useState(false), [earlier, setEarlier] = useState(false);
  const cache = useRef(new Map<number, EditRow[]>());
  // The public page and the world's own answer for the same stretch of time. A world that cannot be asked now leaves the
  // public list as it is.
  const read = useCallback(async (from?: number) => {
    const p = await editPage({ get: fetchGet(base), decode, now: worldNowUs(), before: from, cache: cache.current });
    return { ...p, own: await ask.current(p.before ?? 0).catch(() => null) };
  }, [base]);
  useEffect(() => {
    if (earlier) return;
    let live = true;
    const first = () => void read().then((p) => { if (live) { setEdits(p.edits); setOwn(p.own); setBefore(p.before); setError(''); } })
      .catch(() => { if (live) setError('The edit log could not be read. Retrying…'); });
    first();
    const t = setInterval(first, REFRESH_MS);
    return () => { live = false; clearInterval(t); };
  }, [read, earlier]);
  const more = async () => {
    if (before === null || busy) return;
    setBusy(true); setEarlier(true);
    try { const p = await read(before); setEdits((e) => [...(e ?? []), ...p.edits]); setOwn((o) => p.own ?? o); setBefore(p.before); setError(''); }
    catch { setError('The earlier edits could not be read. Try again.'); }
    finally { setBusy(false); }
  };
  const me = grant?.replace(/^creator-/, '') ?? null, nodes = buildNodes(), nowMs = worldNowUs() / 1000;
  const shown = edits && own && me ? withKept(edits, own, me, before) : edits as ReturnType<typeof withKept> | null;
  return <section className="gm-more gm-edits" data-edit-log={shown?.length ?? ''} aria-label="Edits, newest first">
    <h3 className="gm-h">Edits</h3>
    {shown && !shown.length && <p className="gm-empty" data-edit-log-empty="1">No edits in the last week. Each place, move, change, undo and redo shows here.</p>}
    {!!shown?.length && <ol className="gm-edit-list">
      {shown.map((e) => <li key={`${e.at} ${e.creator}`} data-edit-at={e.at}>
        <span className="gm-edit-what">{e.told ? toldWords(e.told, nodes) : editWords(e, nodes)}
          {e.told && inClosed(e.told.kept) && <span className="gm-edit-closed" data-edit-closed="1">{IN_CLOSED}</span>}</span>
        <span className="gm-edit-meta"><span>{e.creator === me ? 'You' : 'Another creator'}</span>
          <span className="gm-when" title={new Date(e.at / 1000).toLocaleString()}>{ago(e.at / 1000, nowMs)}</span></span>
      </li>)}
    </ol>}
    {own && <p className="gm-empty" data-edit-log-own="1">Edits inside a closed container are listed only to you, and only while they can be undone: until the world restarts, or you make a new edit after undoing them.</p>}
    {error && <p className="gm-error" role="status">{error}</p>}
    {before !== null && <button type="button" className="gm-textbtn gm-edits-earlier" data-edit-log-earlier="1" disabled={busy} onClick={() => void more()}>{busy ? 'Reading…' : 'Earlier'}</button>}
  </section>;
}

/** One object of the index as T0's CBOR, maps as Maps (cborg, as history.ts reads the history). */
const decode = (bytes: Uint8Array): unknown => cbor(bytes, { useMaps: true });
