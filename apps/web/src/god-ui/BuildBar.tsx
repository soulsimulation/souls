// 0.133 item 6: Build in the creator's panel on a world the new engine runs. Place: search every kind the world pins
// (#5006 row 7, creator-catalogue.ts), pick one and click the ground. Select: click a thing; drag it, or move it with
// the arrow keys; turn it with the turn buttons or [ and ] (#5006 row 9); Delete (or Remove) removes it. Click an area
// on the open ground (a place) where no thing is, and "New Souls arrive here" names it the world's arrival (#5006).
// Every change is one creator edit on the creator socket (creator-socket.ts, creator-build.ts); nothing moves on the
// page until the world's stream says so, and a refusal (build safety's among them) is shown by its name.
// K41 (#6097): Name. Drag a box on the ground and type a name, aliases and a description: a named place, the edit
// `name-place --area` sends. Click a thing or a place and type: its words, the sets `about` sends; Remove place removes
// a named place, Clear name clears a thing's words. Every Soul's `find` reads the same node.
import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import * as THREE from 'three';
import type { Asked, Op, V2Creator } from '../v2-engine/creator-socket.ts';
import { aboutSets, arrivalSet, boxIn, boxOf, buildHeader, buildKinds, buildNodes, isNamedPlace, isPlace, isThing, moveOp, namePlaceOp, namingOf, placeKind, placeMiddle, placeOp, placeUnder, placedAt, removeOp, setBuildClicks, shortKind, thingNear, thingOf, turnOp, unnameSets, type Naming } from '../v2-engine/creator-build.ts';
import { catalogueOf, pinnedKinds, searchKinds } from '../v2-engine/creator-catalogue.ts';

type Entity = { layer?: { group?: THREE.Object3D; terrainMeshes?(): THREE.Object3D[] }; camera?: THREE.Camera; scene?: THREE.Scene;
  renderer?: { domElement: HTMLCanvasElement }; controls?: { enabled: boolean } };
const world = () => (window as unknown as { __soulsEntity?: Entity }).__soulsEntity ?? null;
/** An arrow key's step, metres. */
const STEP = 1;
/** How near (m) to the selected thing a press starts a drag: a large thing is pressed on its side, not its middle. */
const GRAB = 3;
/** A turn's step: 15 degrees. */
const TURN = Math.PI / 12;
/** How many of a search's kinds are shown at once. */
const SHOWN = 60;
const typing = (t: EventTarget | null) => t instanceof HTMLElement && (/^(INPUT|SELECT|TEXTAREA)$/.test(t.tagName) || t.isContentEditable);

export function BuildBar({ creator, start, onClose }: { creator: Promise<V2Creator>; start: 'place' | 'select'; onClose: () => void }) {
  const [mode, setMode] = useState<'place' | 'select' | 'name'>(start);
  /** A box drawn in Name, not yet named: its corners ([x, z] m) and the building it is in, if any. */
  const [draft, setDraft] = useState<{ area: [number, number][]; at: { in?: string; level?: number } } | null>(null);
  /** What the creator types in Name: a name, aliases (by commas) and a description. */
  const [words, setWords] = useState({ name: '', aliases: '', what: '' });
  /** The selected node's words as the stream shows them now (Name's form follows them). */
  const [shownWords, setShownWords] = useState('');
  const [kinds, setKinds] = useState<string[]>([]);
  const [kind, setKind] = useState('');
  const [q, setQ] = useState('');
  const [pinned, setPinned] = useState<string[] | null>(null);
  const [entries, setEntries] = useState<unknown[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [note, setNote] = useState<{ text: string; bad?: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const live = useRef({ mode, kind, selected, busy, onClose });
  live.current = { mode, kind, selected, busy, onClose };

  // the world's kinds, as the stream shows them
  useEffect(() => {
    const read = () => { const n = buildNodes(); if (!n) return; const next = buildKinds(n); setKinds((k) => (k.join() === next.join() ? k : next)); };
    read(); const t = setInterval(read, 1000); return () => clearInterval(t);
  }, []);
  // every kind the world pins (its stream's header), with the words its entries give them (creator-catalogue.ts)
  useEffect(() => {
    let gone = false, asked = false;
    void creator.then((c) => c.entries()).then((e) => { if (!gone) setEntries(e); }, () => {});
    const ask = () => { const h = buildHeader(); if (asked || !h) return; asked = true; void pinnedKinds(h).then((p) => { if (!gone) setPinned(p); }); };
    ask(); const t = setInterval(ask, 1000);
    return () => { gone = true; clearInterval(t); };
  }, [creator]);
  const catalogue = useMemo(() => catalogueOf(pinned ?? [], entries, kinds), [pinned, entries, kinds]);
  const hits = useMemo(() => searchKinds(catalogue, q), [catalogue, q]);
  // a selected thing that leaves the world (removed, undone) is no longer selected
  // (one just placed is selected before the stream shows it)
  useEffect(() => {
    if (!selected) return;
    let shown = false;
    // K41: Name's form fills again when the stream first shows it, or shows its words changed since
    const at = buildNodes()?.get(selected);
    let was = at ? JSON.stringify(namingOf(at)) : null;
    const t = setInterval(() => {
      const n = buildNodes()?.get(selected);
      if (!n) { if (shown) setSelected(null); return; }
      shown = true;
      const k = JSON.stringify(namingOf(n));
      if (k !== was) { was = k; setShownWords(`${selected} ${k}`); }
    }, 500);
    return () => clearInterval(t);
  }, [selected]);

  // Name: what a thing or place clicked is called now fills the form; a box drawn starts empty
  useEffect(() => {
    if (mode !== 'name') return;
    const n = selected ? buildNodes()?.get(selected) : undefined, w = n ? namingOf(n) : null;
    if (selected && !n) return; // just named: the stream has not shown it yet, and the form holds its words
    setWords(w ? { name: w.name, aliases: w.aliases.join(', '), what: w.what } : { name: '', aliases: '', what: '' });
  }, [mode, selected, draft, shownWords]);
  useEffect(() => { if (mode !== 'name') setDraft(null); }, [mode]);

  const turnRef = useRef<(id: string, yaw: number) => void>(() => {});
  /** Hides Name's box once it is named, abandoned or left. */
  const boxRef = useRef<(on: boolean) => void>(() => {});
  useEffect(() => { if (!draft) boxRef.current(false); }, [draft]);
  const send = useRef(async (ops: Op[] | Asked, done: string) => {
    setBusy(true); setNote(null);
    try { const r = await (await creator).answer(Array.isArray(ops) ? { ops } : ops, done); setNote({ text: r.said }); return r.names; }
    catch (e) { setNote({ text: (e as Error).message, bad: true }); return null; }
    finally { setBusy(false); }
  }).current;

  useEffect(() => {
    const w = world(), canvas = w?.renderer?.domElement, host = canvas?.parentElement, camera = w?.camera;
    if (!w || !canvas || !host || !camera) { setNote({ text: 'The world view is not ready.', bad: true }); return; }
    setBuildClicks(true);
    const ray = new THREE.Raycaster(), ndc = new THREE.Vector2(), down = new THREE.Vector3(0, -1, 0), flat = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
    const terrain = () => w.layer?.terrainMeshes?.() ?? [];
    const aim = (x: number, y: number) => { const r = canvas.getBoundingClientRect(); ndc.set(((x - r.left) / r.width) * 2 - 1, -((y - r.top) / r.height) * 2 + 1); ray.setFromCamera(ndc, camera); };
    /** The ground under the pointer, the world's frame. */
    const groundAt = (x: number, y: number): THREE.Vector3 | null => {
      aim(x, y);
      const hit = ray.intersectObjects(terrain(), false)[0];
      return hit ? hit.point.clone() : ray.ray.intersectPlane(flat, new THREE.Vector3());
    };
    /** The ground's height at (x, z), or null off it. */
    const heightAt = (x: number, z: number) => { ray.set(new THREE.Vector3(x, 1000, z), down); return ray.intersectObjects(terrain(), false)[0]?.point.y ?? null; };
    /** The thing under the pointer: the entity a hit names, else the thing standing nearest where the ray lands. */
    const pick = (x: number, y: number): string | null => {
      const nodes = buildNodes(); if (!nodes) return null;
      aim(x, y);
      const hits = w.layer?.group ? ray.intersectObject(w.layer.group, true) : [];
      for (const h of hits) for (let o: THREE.Object3D | null = h.object; o; o = o.parent) { const e = o.userData.entity; const id = typeof e === 'string' ? thingOf(nodes, e) : null; if (id) return id; }
      const at = hits[0]?.point ?? groundAt(x, y);
      return at ? thingNear(nodes, [at.x, at.z]) : null;
    };
    /** Whether a press at (x, y) is on thing `id`: the thing hit, or the ground or a surface within GRAB of it. */
    const onThing = (id: string, x: number, y: number) => {
      if (pick(x, y) === id) return true;
      const p = buildNodes() && placedAt(buildNodes()!, id), g = groundAt(x, y);
      return !!p && !!g && Math.hypot(p[0] - g.x, p[2] - g.z) <= GRAB;
    };
    /** Where `id` lands at (x, z): its height over the ground kept, as a move on the open ground does. */
    const landing = (id: string, x: number, z: number): [number, number, number] | null => {
      const p = buildNodes() && placedAt(buildNodes()!, id); if (!p) return null;
      const h0 = heightAt(p[0], p[2]), h1 = heightAt(x, z);
      return [x, h0 !== null && h1 !== null ? p[1] + h1 - h0 : p[1], z];
    };
    const move = (id: string, to: [number, number, number] | null) => {
      const nodes = buildNodes(); if (!nodes || !to) return;
      const op = moveOp(nodes, id, to);
      if ('why' in op) { setNote({ text: op.why, bad: true }); return; }
      void send([op], `Moved the ${shortKind(nodes.get(id)!.kind)} to (${to[0].toFixed(1)}, ${to[2].toFixed(1)}).`);
    };
    const turn = (id: string, yaw: number) => {
      const nodes = buildNodes(); if (!nodes) return;
      const op = turnOp(nodes, id, yaw);
      if ('why' in op) { setNote({ text: op.why, bad: true }); return; }
      void send([op], `Turned the ${shortKind(nodes.get(id)!.kind)} 15° ${yaw > 0 ? 'left' : 'right'}.`);
    };
    turnRef.current = turn;
    // a ring on the selected thing, and where a drag would put it: interface only, never the thing itself
    const ring = new THREE.Mesh(new THREE.RingGeometry(0.7, 0.85, 40).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: '#ffb02e', depthTest: false, transparent: true, opacity: 0.9, side: THREE.DoubleSide }));
    ring.renderOrder = 998; ring.visible = false; ring.name = 'build-ring'; w.scene?.add(ring);
    // Name's box while it is drawn and until it is named: interface only, never sent
    const box = new THREE.Mesh(new THREE.PlaneGeometry(1, 1).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: '#ffb02e', depthTest: false, transparent: true, opacity: 0.35, side: THREE.DoubleSide }));
    box.renderOrder = 997; box.visible = false; box.name = 'name-box'; w.scene?.add(box);
    const showBox = (a: THREE.Vector3, b: THREE.Vector3) => {
      box.visible = true; box.position.set((a.x + b.x) / 2, Math.max(a.y, b.y) + 0.06, (a.z + b.z) / 2);
      box.scale.set(Math.max(Math.abs(a.x - b.x), 0.01), 1, Math.max(Math.abs(a.z - b.z), 0.01));
    };
    boxRef.current = (on) => { if (!on) box.visible = false; };
    let press: { x: number; y: number; drag: boolean; from?: THREE.Vector3 } | null = null, dragTo: THREE.Vector3 | null = null;
    const follow = setInterval(() => {
      if (press?.drag) return;
      const id = live.current.selected, nodes = buildNodes(), n = id ? nodes?.get(id) : undefined;
      // a place is ringed at its middle, where new Souls named to it arrive
      const mid = n && nodes && isPlace(nodes, n) ? placeMiddle(n) : null;
      const p = mid ? [mid[0], 0, mid[1]] as const : id && nodes ? placedAt(nodes, id) : null;
      ring.visible = !!p; if (p) ring.position.set(p[0], (heightAt(p[0], p[2]) ?? p[1]) + 0.05, p[2]);
    }, 100);
    /** Whether the selected node is a thing (a place is not dragged, moved or removed here). */
    const thingSelected = () => { const s = live.current.selected, n = s ? buildNodes()?.get(s) : undefined; return !!n && isThing(n); };

    const onDown = (e: PointerEvent) => {
      if (e.button !== 0 || e.target !== canvas) return;
      press = { x: e.clientX, y: e.clientY, drag: false }; dragTo = null;
      const { mode: m, selected: s, busy: b } = live.current;
      const from = m === 'name' && !b ? groundAt(e.clientX, e.clientY) : null;
      if (from) {
        // Name: a press on the ground draws a box (the camera holds still); a press that does not move is a click
        press.drag = true; press.from = from; e.stopPropagation(); e.preventDefault(); if (w.controls) w.controls.enabled = false;
        return;
      }
      if (m === 'select' && s && !b && thingSelected() && onThing(s, e.clientX, e.clientY)) {
        // a drag of the selected thing: the camera does not orbit while it is held
        press.drag = true; e.stopPropagation(); e.preventDefault(); if (w.controls) w.controls.enabled = false;
      }
    };
    const onMove = (e: PointerEvent) => {
      if (!press?.drag) return;
      e.stopPropagation();
      const g = groundAt(e.clientX, e.clientY); if (!g) return;
      dragTo = g;
      if (press.from) { if (Math.hypot(e.clientX - press.x, e.clientY - press.y) > 6) showBox(press.from, g); return; }
      ring.visible = true; ring.position.set(g.x, g.y + 0.05, g.z);
    };
    const onUp = (e: PointerEvent) => {
      const p = press; press = null; if (!p) return;
      if (p.from) {
        e.stopPropagation(); if (w.controls) w.controls.enabled = true;
        const to = dragTo; dragTo = null;
        if (to && Math.hypot(e.clientX - p.x, e.clientY - p.y) > 6) {
          const nodes = buildNodes(), area = boxOf([p.from.x, p.from.z], [to.x, to.z]);
          setSelected(null); setDraft({ area, at: nodes ? boxIn(nodes, area) : {} });
          return;
        }
        box.visible = false; setDraft(null);
        const nodes = buildNodes(), g = groundAt(e.clientX, e.clientY);
        setSelected(pick(e.clientX, e.clientY) ?? (nodes && g ? placeUnder(nodes, [g.x, g.z]) : null));
        return;
      }
      if (p.drag) {
        e.stopPropagation(); if (w.controls) w.controls.enabled = true;
        const s = live.current.selected, to = dragTo; dragTo = null;
        if (s && to && Math.hypot(e.clientX - p.x, e.clientY - p.y) > 6) move(s, landing(s, to.x, to.z));
        return;
      }
      if (Math.hypot(e.clientX - p.x, e.clientY - p.y) > 6 || live.current.busy) return; // the camera orbited
      if (live.current.mode === 'place') {
        const nodes = buildNodes(), g = groundAt(e.clientX, e.clientY), k = live.current.kind;
        if (!nodes || !g || !k) return;
        const op = placeOp(nodes, k, [g.x, g.y, g.z]);
        if ('why' in op) { setNote({ text: op.why, bad: true }); return; }
        void send([op], `Placed a ${shortKind(k)} at (${g.x.toFixed(1)}, ${g.z.toFixed(1)}).`).then((names) => { const id = names?.get(1); if (id) setSelected(id); });
        return;
      }
      // a thing, else the place there (the smallest area on the open ground holding the point)
      const nodes = buildNodes(), g = groundAt(e.clientX, e.clientY);
      setSelected(pick(e.clientX, e.clientY) ?? (nodes && g ? placeUnder(nodes, [g.x, g.z]) : null));
    };
    const onKey = (e: KeyboardEvent) => {
      if (typing(e.target)) return;
      if (e.key === 'Escape') { e.stopPropagation(); if (box.visible) setDraft(null); else if (live.current.selected) setSelected(null); else live.current.onClose(); return; }
      const s = live.current.selected;
      if (!s || live.current.busy || live.current.mode !== 'select' || !thingSelected()) return;
      if (e.key === 'Delete' || e.key === 'Backspace') { e.stopPropagation(); e.preventDefault(); const k = buildNodes()?.get(s)?.kind; void send([removeOp(s)], `Removed the ${k ? shortKind(k) : 'thing'}.`); return; }
      if (e.key === '[' || e.key === ']') { e.stopPropagation(); e.preventDefault(); turn(s, e.key === '[' ? TURN : -TURN); return; }
      const arrow = ({ ArrowUp: [0, 1], ArrowDown: [0, -1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] } as Record<string, [number, number]>)[e.key];
      if (!arrow) return;
      e.stopPropagation(); e.preventDefault();
      // up is away from the camera, right is the camera's right, on the ground
      const f = camera.getWorldDirection(new THREE.Vector3()).setY(0);
      if (f.lengthSq() < 1e-6) f.set(0, 0, -1);
      f.normalize();
      const p = buildNodes() && placedAt(buildNodes()!, s); if (!p) return;
      const dx = (arrow[1] * f.x - arrow[0] * f.z) * STEP, dz = (arrow[1] * f.z + arrow[0] * f.x) * STEP;
      move(s, landing(s, p[0] + dx, p[2] + dz));
    };
    host.addEventListener('pointerdown', onDown, true);
    window.addEventListener('pointermove', onMove, true);
    window.addEventListener('pointerup', onUp, true);
    window.addEventListener('keydown', onKey, true);
    return () => {
      setBuildClicks(false); clearInterval(follow);
      host.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('pointermove', onMove, true);
      window.removeEventListener('pointerup', onUp, true);
      window.removeEventListener('keydown', onKey, true);
      if (w.controls) w.controls.enabled = true;
      ring.removeFromParent(); ring.geometry.dispose(); (ring.material as THREE.Material).dispose();
      box.removeFromParent(); box.geometry.dispose(); (box.material as THREE.Material).dispose(); boxRef.current = () => {};
    };
  }, [send]);

  const nodes = buildNodes(), sel = selected ? nodes?.get(selected) : undefined;
  return <div className="gp-card gp-build" data-build-bar={mode} role="toolbar" aria-label="Build">
    <div className="gp-head">
      <b className="gp-title">Build</b>
      <div className="gm-tool-group" role="group" aria-label="Build mode">
        <button type="button" className={'gp-btn gp-small' + (mode === 'place' ? ' gp-armed' : '')} data-build-mode="place" aria-pressed={mode === 'place'} onClick={() => setMode('place')}>Place</button>
        <button type="button" className={'gp-btn gp-small' + (mode === 'select' ? ' gp-armed' : '')} data-build-mode="select" aria-pressed={mode === 'select'} onClick={() => setMode('select')}>Select</button>
        <button type="button" className={'gp-btn gp-small' + (mode === 'name' ? ' gp-armed' : '')} data-build-mode="name" aria-pressed={mode === 'name'} onClick={() => setMode('name')}>Name</button>
      </div>
      <button className="gp-icon" data-build-close="1" onClick={onClose} title="Close Build (Escape)" aria-label="close build">×</button>
    </div>
    {mode === 'name'
      ? <NameForm nodes={nodes} selected={selected} draft={draft} words={words} busy={busy} setWords={setWords}
        onName={(w) => {
          if (!nodes || !draft) return;
          const op = namePlaceOp(nodes, placeKind(nodes, pinned ?? []), draft.area, w, draft.at);
          if ('why' in op) { setNote({ text: op.why, bad: true }); return; }
          void send([op], `Named ${w.name.trim()}.`).then((names) => { const id = names?.get(1); if (id) { setDraft(null); setSelected(id); } });
        }}
        onSave={(w) => {
          const n = selected ? nodes?.get(selected) : undefined; if (!n) return;
          const sets = aboutSets(n.id, w, namingOf(n));
          if ('why' in sets) { setNote({ text: sets.why, bad: sets.why !== 'Nothing changed.' }); return; }
          void send(sets, `Saved the words of ${w.name.trim()}.`);
        }}
        onRemove={() => {
          const n = selected ? nodes?.get(selected) : undefined; if (!n || !nodes) return;
          const name = namingOf(n).name || shortKind(n.kind);
          if (isNamedPlace(nodes, n)) void send([removeOp(n.id)], `Removed the place ${name}.`).then((r) => { if (r) setSelected(null); });
          else void send(unnameSets(n.id), `Cleared the name of the ${shortKind(n.kind)}.`);
        }} />
      : mode === 'place'
      ? <>
        <div className="gp-row">
          <input type="search" data-build-search="1" aria-label="search the world's kinds" placeholder={catalogue.length ? `Search ${catalogue.length} kinds` : 'Loading the world\'s kinds…'}
            value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && hits[0]) setKind(hits[0].kind); }} />
          <span className="gp-dim" data-build-kind={kind || undefined}>{kind ? <>{shortKind(kind)}: click the ground</> : 'pick a kind'}</span>
        </div>
        <div className="gp-build-kinds" role="listbox" aria-label="kinds to place" data-build-kinds={catalogue.length} data-build-hits={hits.length}>
          {hits.slice(0, SHOWN).map((k) => <button type="button" key={k.kind} role="option" aria-selected={k.kind === kind} data-build-pick={k.kind}
            className={'gp-btn gp-small' + (k.kind === kind ? ' gp-armed' : '')} title={k.card || k.kind} onClick={() => setKind(k.kind)}>{k.name}</button>)}
          {hits.length > SHOWN && <span className="gp-dim">and {hits.length - SHOWN} more: type to narrow</span>}
          {catalogue.length > 0 && !hits.length && <span className="gp-dim">No kind matches “{q}”.</span>}
        </div>
      </>
      : sel && nodes && isPlace(nodes, sel)
        ? <div className="gp-row" data-build-selected={selected!} data-build-place="1">
          <span><b>{sel.placeName || shortKind(sel.kind)}</b> <span className="gp-dim">a place</span></span>
          <button className="gp-btn gp-small" data-build-arrival="1" disabled={busy} onClick={() => {
            const s = selected!, set = arrivalSet(nodes, s);
            if ('why' in set) { setNote({ text: set.why, bad: true }); return; }
            void send(set, `New Souls arrive at ${sel.placeName || 'this place'} from the next one born.`);
          }}>New Souls arrive here</button>
        </div>
      : sel
        ? <div className="gp-row" data-build-selected={selected!}>
          <span><b>{shortKind(sel.kind)}</b> <span className="gp-dim">drag, arrow keys; [ ] turn</span></span>
          <span>
            <button className="gp-btn gp-small" data-build-turn="left" disabled={busy} title="Turn 15° left ([)" aria-label="turn left" onClick={() => turnRef.current(selected!, TURN)}>↺ 15°</button>{' '}
            <button className="gp-btn gp-small" data-build-turn="right" disabled={busy} title="Turn 15° right (])" aria-label="turn right" onClick={() => turnRef.current(selected!, -TURN)}>↻ 15°</button>{' '}
            <button className="gp-btn gp-small" data-build-remove="1" disabled={busy} onClick={() => { const s = selected!; void send([removeOp(s)], `Removed the ${shortKind(sel.kind)}.`); }}>Remove</button>
          </span>
        </div>
        : <p className="gp-dim">Click a thing, or a place, to select it.</p>}
    {busy && <p className="gp-dim">Sending…</p>}
    {note && <p className={note.bad ? 'gp-bad' : 'gp-ok'} data-build-note={note.bad ? 'refused' : 'done'} role="status">{note.text}</p>}
  </div>;
}

type Nodes = NonNullable<ReturnType<typeof buildNodes>>;
type Words = { name: string; aliases: string; what: string };
const field: CSSProperties = { flex: 1, minWidth: 0, padding: '4px 8px', borderRadius: 8, border: '1px solid rgba(0, 0, 0, .2)', font: 'inherit' };

/** K41: Name's form, for a box drawn (a new place) or a thing or place clicked (its words). */
function NameForm({ nodes, selected, draft, words, busy, setWords, onName, onSave, onRemove }: {
  nodes: Nodes | null; selected: string | null; draft: { area: [number, number][]; at: { in?: string; level?: number } } | null; words: Words; busy: boolean;
  setWords: (w: Words) => void; onName: (w: Naming) => void; onSave: (w: Naming) => void; onRemove: () => void;
}) {
  const sel = selected ? nodes?.get(selected) : undefined;
  if (!draft && !sel && selected) return <p className="gp-dim">Waiting for the world to show it…</p>;
  if (!draft && !sel) return <p className="gp-dim">Drag a box on the ground to name a place, or click a thing or a place to name it.</p>;
  const naming = (): Naming => ({ name: words.name, aliases: words.aliases.split(',').map((a) => a.trim()).filter(Boolean), what: words.what });
  const xs = draft?.area.map((p) => p[0]) ?? [], zs = draft?.area.map((p) => p[1]) ?? [];
  const inside = draft?.at.in ? nodes?.get(draft.at.in) : undefined;
  const what = draft
    ? <>A new place, {(Math.max(...xs) - Math.min(...xs)).toFixed(1)} by {(Math.max(...zs) - Math.min(...zs)).toFixed(1)} m{inside ? <>, in the {shortKind(inside.kind)}{draft.at.level !== undefined ? <> (level {draft.at.level})</> : null}</> : null}</>
    : <>{nodes && sel && isPlace(nodes, sel) ? 'A place' : `The ${shortKind(sel!.kind)}`}</>;
  const named = !!sel && !!nodes && (isNamedPlace(nodes, sel) || !!namingOf(sel).name);
  return <form data-build-name={draft ? 'new' : selected!} onSubmit={(e) => { e.preventDefault(); (draft ? onName : onSave)(naming()); }}>
    <div className="gp-row"><span className="gp-dim">{what}</span></div>
    <div className="gp-row"><input style={field} data-name-field="name" aria-label="name" placeholder="Name, e.g. the cinema" maxLength={120} value={words.name} onChange={(e) => setWords({ ...words, name: e.target.value })} autoFocus /></div>
    <div className="gp-row"><input style={field} data-name-field="aliases" aria-label="aliases" placeholder="Other names, by commas" value={words.aliases} onChange={(e) => setWords({ ...words, aliases: e.target.value })} /></div>
    <div className="gp-row"><input style={field} data-name-field="what" aria-label="description" placeholder="What it is (optional)" value={words.what} onChange={(e) => setWords({ ...words, what: e.target.value })} /></div>
    <div className="gp-row">
      <button className="gp-btn gp-small" type="submit" data-name-send={draft ? 'name' : 'save'} disabled={busy || !words.name.trim()}>{draft ? 'Name it' : 'Save'}</button>
      {!draft && named && <button className="gp-btn gp-small" type="button" data-name-remove="1" disabled={busy} onClick={onRemove}>{nodes && isNamedPlace(nodes, sel!) ? 'Remove place' : 'Clear name'}</button>}
    </div>
  </form>;
}
