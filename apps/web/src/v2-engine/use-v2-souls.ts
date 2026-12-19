// Stage 3 (#4153): useSouls for a world the new engine runs. Same `Souls` shape as the old socket's, so Shell, LiveWorld,
// the renderer and the camera read it unchanged: `takes` from the v2 stream (bridge.ts), the Souls the stream's bodies
// name, and a Connection that is never connected (its welcome, replica and stats set from the stream instead).
// Switched on by the world's inline config naming its v2 stream (`__simConfig.v2Stream`, a same-origin `/s/…/` path);
// the old socket is then not opened.
import { useEffect, useRef, useState } from 'react';
import { Connection } from '@souls/client';
import type { PublicSoul } from '@souls/protocol';
import { apiPath } from '../world-path.ts';
import type { Souls } from '../useSouls.ts';
import { watchCameraStream } from '../camera/stream-tap.ts'; // C08: the new camera reads the same stream (?camera=new)
import type { V2Bridge } from './bridge.ts';
import { followsConnection, PlayDelay } from '../play-delay.ts';
import { framesAt, handOver } from './hand-over.ts';
import { setHandStep } from './hand-step.ts';
import { bodiesTick, handsNow } from './picture-hands.ts';
import { StreamLife, streamNotice } from './stream-health.ts';
import { EdgeLog, setKindFields, WorldState, type LayerLike } from './world-state.ts';
import { CreatorKinds, setHeldKinds } from './creator-kinds.ts';
import { loadCanonicalAppearance } from './canonical-appearance.ts';
import { WorldFound, buildTakesClicks, setBuildFound, setBuildNodes, watchHeader } from './creator-build.ts';
import { entryLooks, SceneFromStream } from './source/stream-scene.ts';
import { oldViews } from './source/scene-offer.ts';
import { KIND_BOUNDS, KIND_LOOKS_URL, KIND_PLANS, KIND_STATE_URL } from './source/kind-bounds.ts';
import { setKindEntries } from './kind-entries.ts';
import {setCarryPage,setNativeBodyEntities} from './carry-page.ts';
import { bundledEntries, CarriedParts } from './take-parts.ts';
import { setAssetSource } from '../gen-mesh/gltf-assets.ts';
import { historyBase, setV2History, V2History } from './history.ts';
import { streamReadUrl } from './stream-cdn.ts';
import { arrivalMark } from '../arrival-marks.ts';
import { forgetAllText } from '../gen-mesh/kits/slide.ts';
import { claimEarlyReader, replicaUrl, takeEarlyScene, v2Stream } from './early-stream.ts';
import { pausesWhenHidden, watchHidden } from './hidden-pause.ts';

// The inline config as the page arrived with it: the app takes (deletes) window.__simConfig at its first config read
// (inline-config.ts), before this hook's effect reads v2Replica, v2History and v2Bodies, so it is kept at load.
const PAGE_CONFIG = typeof window === 'undefined' ? undefined : (window as unknown as { __simConfig?: { v2Replica?: unknown; v2History?: unknown; v2Bodies?: unknown; v2StreamOrigin?: unknown; v2World?: unknown; v2Appearance?: unknown } }).__simConfig;

/** The v2 stream this world's page reads, when its inline config names one; else null (the old socket). */
export { v2Stream };

/** A Connection that never opens a socket: the page's code reads its welcome, replica and stats as it does today. */
function quietConnection(worldId: string): Connection {
  const conn = new Connection('ws://v2.invalid/ws', async () => null, {}, () => { throw new Error('the v2 page opens no world socket'); });
  conn.welcome = { t: 'welcome', build: 'dev', proto: 0, worldId, rulesVersion: 'souls-v2/1', schema: 'souls-v2/1', dt: 0.05, clockRate: 1, serverTick: 0, you: null, serverTime: Date.now(), epoch: 'v2' };
  conn.stats.state = 'open';
  return conn;
}

const empty = (conn: Connection): Souls => ({ takes: { serverTick: 0, chunks: [], receivedAt: 0 }, privateAuthorityGeneration: 0, conn, station: null, me: null, log: [], brain: [], camera: null,
  ticker: [], narratives: {}, stats: null, bytesPerSec: 0, kernel: null, plays: [], talk: [], edge: [], awaitingWelcome: false });

export function useV2Souls(stream: string, worldId: string | undefined): Souls {
  const [, force] = useState(0);
  const s = useRef<Souls | null>(null);
  if (!s.current) s.current = empty(quietConnection(worldId ?? (window as unknown as { __simConfig?: { worldId?: string } }).__simConfig?.worldId ?? 'v2'));
  useEffect(() => {
    const st = s.current!, conn = st.conn;
    let bridge: V2Bridge | null = null, members: { stop(): void } | null = null, failed = false, stopped = false, lastSouls: unknown = null, lastError: string | null = null, lastEntities: unknown = null;
    const startedAt = performance.now();
    let unwatchHidden: (() => void) | null = null, paused = false;
    // #4176: doors, lamps and the weather as v2 has them, brought to the page's entity layer by its own world diffs
    const world = new WorldState(), edges = new EdgeLog();
    let said: readonly unknown[] = [], seenSpeech: unknown = null, seenTurns: unknown = null, shown: readonly unknown[] = [];
    // 0.133 V1: a creator's kinds that exist only in the new format, drawn by the entity layer from their records
    const kinds = new CreatorKinds((h) => apiPath(`/v2/uploads/${h}`), setAssetSource); // K3: the world's own uploads, through the front door
    const releaseHeldKinds = setHeldKinds(kinds);
    void loadCanonicalAppearance(PAGE_CONFIG?.v2Appearance, {world: String(PAGE_CONFIG?.v2World ?? worldId ?? ''), stream, origin: location.origin})
      .then(value => { if (!stopped && value) kinds.appearances(value.rows); })
      .catch(error => console.warn('v2 canonical appearance:', error));
    setBuildNodes(() => kinds.seen); // 0.133 item 6: the creator panel's Build places, moves and removes from what the stream shows
    const found = new WorldFound(); setBuildFound(() => found.found); // #8060: a fresh build is one after the world as found
    // K1 (0.135): a carried load moves with its carry's samples; construction parts draw from their own entries
    // W2: every content kind's bounds, for a placed thing no library def draws (stream-scene.ts entryLooks)
    const looks = entryLooks(KIND_BOUNDS, KIND_PLANS);
    for (const [k, v] of bundledEntries(import.meta.glob('../../../../content/kinds/construction/*.json', { eager: true }))) looks.set(k, v);
    const parts = new CarriedParts(kinds, looks); setCarryPage(parts);
    // #8850: a thing taken or set down changes on the picture's own frame, each change in its turn; one that leaves the world
    // stays until its last is drawn
    world.keeps = kinds.keeps = (id) => parts.keeps(id);
    setHandStep((layer, tick, again) => handsNow(parts, world, kinds, layer, bodiesTick(s.current?.takes?.chunks ?? [], tick), again));
    // a content kind with its own shape draws as it, in its state, once the build's looks file is here (kind-bounds.ts)
    if (KIND_LOOKS_URL) void fetch(KIND_LOOKS_URL).then((r) => (r.ok ? r.json() : null)).then((all: Record<string, unknown> | null) => {
      if (stopped || !all) return;
      const enc = new TextEncoder();
      const entries = new Map(Object.entries(all).map(([k, e]) => [k, enc.encode(JSON.stringify(e))]));
      parts.addLooks(entries);
      setKindEntries(entries); // #6832: the soundscape reads a thing's looks table by its kind (camera/world-facts.ts)
    }).catch(() => {});
    // each kind's state fields, which name a thing's fields so its old def draws them (a fire lit or out, a lamp on or off)
    if (KIND_STATE_URL) void fetch(KIND_STATE_URL).then((r) => (r.ok ? r.json() : null)).then((t: Parameters<typeof setKindFields>[0] | null) => {
      if (stopped || !t) return;
      setKindFields(t); world.restate();
    }).catch(() => {});
    let errorAtParts: number | null = null, errorAt: number | null = null;
    const life = new StreamLife();
    // The scenery the page binds is the world's own (/v1/scene, published with the world); takes carry its rules version.
    void (async () => {
     try {
      // time to Live: the scene (asked for with the page's first phase where it could be: early-stream.ts) and the bridge's
      // chunks at once, not one after the other
      const modules = Promise.all([import('./bridge.ts'), import('./reader.ts')]); modules.catch(() => {});
      const early = takeEarlyScene();
      const scene = !oldViews() ? null : await (early ?? fetch(apiPath('/v1/scene')).then((r) => (r.ok ? r.json() : null)).catch(() => null)) as { renderSceneRef?: { rulesVersion?: string } } | null;
      const [{ V2Bridge, PLAY_DELAY }, { makeReader, makeHistoryReader }] = await modules;
      if (stopped) return;
      // `hour=HH:MM`, as on the v2 page: the light of the picture only, the world's clock unchanged
      const hour = /^([01]\d|2[0-3]):[0-5]\d$/.exec(new URLSearchParams(location.search).get('hour') ?? '')?.[0];
      const frame = { rulesVersion: scene?.renderSceneRef?.rulesVersion ?? 'souls-v2/1', ...(scene?.renderSceneRef ? { renderSceneRef: scene.renderSceneRef } : {}) };
      const made = bridge = new V2Bridge(frame, hour);
      if (followsConnection(location.search)) made.view.follow = new PlayDelay(PLAY_DELAY); // #8093
      made.onTakes = () => handOver(made, st, setNativeBodyEntities); // #8088: before start, a reader started early has parts in hand
      // K4: a thing on a course (a balloon) and its riders move where its course has them: the reader's worker posts the
      // places with each part (course-samples.ts), so the page never loads the replica itself
      bridge.thingKey = (origin, at) => {
        const m = (window as unknown as { __soulsEntity?: { layer?: LayerLike } }).__soulsEntity?.layer?.model;
        if (!m) return undefined;
        if (origin && m.entities.has(origin)) return origin;
        for (const e of m.entities.values()) if (e.in?.parent === 'world' && e.p && Math.hypot(e.p[0] - at[0], e.p[2] - at[2]) < 0.05) return e.id;
        return undefined;
      };
      // The replica by version where the launcher names one (`v2Replica`, cutover.mjs: its files are immutable), else the plain path
      const replica = replicaUrl(PAGE_CONFIG?.v2Replica);
      // R2: the old page's rewind reads this world's past from its history export (history.ts)
      const past = historyBase(stream, PAGE_CONFIG);
      const history = past ? new V2History(past, () => makeHistoryReader(replica), frame, hour, parts) : null;
      if (history) setV2History(history);
      // W2: the world's first picture from the stream, for a world with no captured snapshot (stream-scene.ts)
      const fromStream = new SceneFromStream(conn.welcome?.worldId ?? 'v2');
      // #4159: the live stream from the CDN when the launcher names it (stream-cdn.ts), else from this page's origin
      // time to Live: the reader the page's first phase started (early-stream.ts), with all it has read so far, else a new one
      // #5006: Build's catalogue reads the kinds the world pins from the header the reader reads (creator-build.ts)
      const read = streamReadUrl(stream, PAGE_CONFIG, location.search);
      bridge.start(read, () => watchHeader(fromStream.watch(parts.watch(kinds.watch(found.watch(world.watch(watchCameraStream((claimEarlyReader(read, replica) as unknown as Worker | null) ?? makeReader(replica))))))), new URL(read, location.href).href));
      // #6359: the reader pauses once the page has been hidden 30 s, and reads at once when it is shown; a pause the page
      // asked for is no stall, so the stream's life clock is held while it lasts and starts again from the return
      if (pausesWhenHidden(location.search)) unwatchHidden = watchHidden(document, () => { paused = true; bridge?.hidden(true); }, () => {
        paused = false; bridge?.hidden(false);
        if (life.lastPartAt !== null) life.lastPartAt = performance.now();
      });
      members = (await import('./member-turns.ts')).memberTurns((h) => bridge?.heard(h), (grants) => bridge?.bodiesOf(grants) ?? []); // R3b: private turns, to their members
      if (stopped) members.stop();
      // read-only, for checks and proof: what the stream gave (parts played, newest time, the reader's last error)
      (window as unknown as { __soulsV2?: unknown }).__soulsV2 = bridge.view;
      // The world's body catalogue, where its config (or `?bodies=`, as on the v2 page) names the v2 body assets: each
      // body is then drawn in the look the v2 world gives it (take-bodies.ts); without it, body kinds stay default people.
      const { bodiesUrl, catalogueOf, loadBodyResources } = await import('./take-bodies.ts');
      const cfg = PAGE_CONFIG?.v2Bodies;
      const url = bodiesUrl(new URLSearchParams(location.search).get('bodies') ?? cfg);
      const rows = url ? catalogueOf(await fetch(url).then((r) => (r.ok ? r.json() : null)).catch(() => null)) : null;
      if (rows && url && !stopped) {
        bridge.looks(rows); history?.looks(rows);   // #5780: the past too, in the bodies the live page draws
        const resolved = await loadBodyResources(rows, url.slice(0, url.lastIndexOf('/') + 1));
        if (!stopped) { bridge.looks(resolved); history?.looks(resolved); }
      }
     } catch (e) { failed = true; console.warn('v2 stream:', e); }
    })();
    const get = (path: string) => fetch(apiPath(path)).then((r) => (r.ok ? r.json() : null)).catch(() => null);
    if (oldViews()) void get('/v1/kernel').then((v) => { if (v && !st.kernel) st.kernel = v; });
    const t = setInterval(() => {
      if (bridge) {
        const v = bridge.view;
        handOver(bridge, st, setNativeBodyEntities);
        if (v.takes.chunks.length) arrivalMark('stream-first-take');   // the speed probes: when the page has its first live chunk
        // what the Souls said aloud, and (R3) private turns with their words withheld: one list while neither changes
        if (v.speech !== seenSpeech || v.conversations !== seenTurns) { seenSpeech = v.speech; seenTurns = v.conversations; said = v.conversations.length ? [...v.speech, ...v.conversations] : v.speech; }
        st.ticker = v.ticker; // R3: what the Souls did (take-talk.ts)
        // the replica's entities as the old socket keeps them: who is in the world now (search and follow read them)
        const newest = v.takes.chunks.at(-1)?.take as { finalState?: { entities?: Record<string, unknown> } } | undefined;
        if (newest?.finalState?.entities && newest.finalState.entities !== lastEntities) conn.replica.entities = (lastEntities = newest.finalState.entities) as typeof conn.replica.entities;
        if (v.souls !== lastSouls) {
          lastSouls = v.souls;
          // B3-3: the card's name, description and what it is doing now, from the stream; its body is awake unless the world
          // is winding it down (idle, zombie, asleep)
          conn.replica.souls = new Map([...v.souls.values()].map((x) => [x.id, { id: x.id, entityId: x.entityId, name: x.name, description: x.description, owner: '', intent: null, intentText: '',
            mood: '', energy: '', doing: x.doing, native: false, body: { state: x.state, doing: null, since: 0 } } satisfies PublicSoul]));
        }
        if (v.error && v.error !== lastError) { lastError = v.error; errorAtParts = v.parts; errorAt = performance.now(); console.warn('v2 stream:', v.error); }
        // a new part, a still world's pointer moving its time on (B2-3) or a catch-up's word (#4684): the stream alive
        life.see(v, performance.now());
        if (paused && life.lastPartAt !== null) life.lastPartAt = performance.now();
        // K1, K5: the moving frames where the page draws now (hand-over.ts framesAt): the creator's kinds and the world's
        // own things both move with them
        const moving = parts.frames(framesAt(v.takes, performance.now()));
        world.frames(moving);
        const diff = world.next((window as unknown as { __soulsEntity?: { layer?: LayerLike } }).__soulsEntity?.layer, Date.now());
        // what the Souls said aloud (take-speech.ts; the speech layer and dialogue dock read it as public) and the world
        // diffs, in one log: a diff is never dropped when the speech changes
        st.edge = edges.step(said, diff) as typeof st.edge;
        kinds.apply(moving, []);
        kinds.showPlans = buildTakesClicks(); // #5508: a plan is drawn only while its creator's Build is open
        const made = kinds.next((window as unknown as { __soulsEntity?: { layer?: LayerLike } }).__soulsEntity?.layer, Date.now(), diff?.seq);
        if (made) st.edge = edges.step(said, made) as typeof st.edge;
      }
      // one visible state for every way the stream can fail or stall: the page's own status line (LiveWorld, ViewerFrame)
      st.streamNotice = streamNotice({ failed, reloading: bridge?.view.reloading !== undefined, error: bridge?.view.error ?? null, errorAtParts, errorAt, parts: life.parts, startedAt, lastPartAt: life.lastPartAt, now: performance.now(), catching: !!bridge?.view.catching, outOfStep: bridge?.view.outOfStep });
      // #6578: the shell renders again only when something a render reads has changed (each by identity; the notice is a
      // string). The anchor, the replica's tick and the moving frames are read through the ref each frame and need none.
      const now = [st.takes, said, st.ticker, st.edge, st.streamNotice, lastSouls, lastEntities, st.kernel];
      if (now.some((x, i) => x !== shown[i])) { shown = now; force((n) => n + 1); }
    }, 200);
    return () => { stopped = true; clearInterval(t); unwatchHidden?.(); setCarryPage(null); setHandStep(null); setNativeBodyEntities(new Map()); bridge?.stop(); members?.stop(); setV2History(null); setBuildNodes(null); setBuildFound(null); releaseHeldKinds(); forgetAllText(); };
  }, [stream]);
  return s.current;
}
