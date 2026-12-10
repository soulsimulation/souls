// #6855: a world shows a build site only while a build is in progress, so the sites' code (WorldBuildSites.ts, with
// the weather and world-clock modules it reads) is not in the page's first phase. The entity layer holds this stand-in
// from the start: it keeps what the layer tells it before the code is needed (the builds' revision, the world clock,
// the style), loads the sites when the first site is published or fetched, and from then on passes everything to them.
import * as THREE from 'three';
import type { PublicSite, SiteModel, WorldBuildSites } from './WorldBuildSites.ts';

/** A thing that is part of a site eases in at this scale and time, and a removed one leaves after this delay. */
export const SITE_REFINEMENT = { scale: 0.9, seconds: 1.2, removalDelaySeconds: 2.5 * 0.6 } as const;

type Options = ConstructorParameters<typeof WorldBuildSites>[0];
const record = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object';
const open = (b: unknown) => record(b) && (b.status === 'active' || b.status === 'paused');

/** Whether a message the layer passes on names a site: a site's own message, a diff's builds, or a list of them. */
function namesSite(input: unknown): boolean {
  if (Array.isArray(input)) return input.length > 0;
  if (!record(input)) return false;
  if (input.kind === 'world-build') return true;
  if (input.kind === 'world-diff') return (Array.isArray(input.builds) && input.builds.length > 0) || record(input.build);
  return Array.isArray(input.builds) && input.builds.length > 0;
}

export class LateBuildSites {
  /** The sites' own group joins this one when they load (hover and the scene hold this one from the start). */
  readonly group = new THREE.Group();
  /** Ready once the sites have loaded (for tests and tools). */
  ready: Promise<void> | null = null;
  private sites: WorldBuildSites | null = null;
  private readonly options: Options;
  private disposed = false;
  private rev = 0;
  private snapshot: [PublicSite[], number, number | undefined] | null = null;
  private waiting: [unknown, number | undefined][] = [];
  private seen = new WeakSet<object>();
  private clock: [string | null, number] | null = null;
  private style: string | null = null;

  constructor(options: Options) {
    this.options = options;
    this.group.name = 'build-sites (late)'; this.group.userData.cameraTransparent = true;
  }

  get loaded(): boolean { return this.sites !== null; }
  get maxRev(): number { return this.sites ? this.sites.maxRev : this.rev; }

  /** Loads the sites' code once, and hands them what the layer said before. */
  load(): Promise<void> {
    this.ready ??= import('./WorldBuildSites.ts').then(({ WorldBuildSites }) => {
      if (this.disposed) return;
      const s = new WorldBuildSites(this.options);
      if (this.style !== null) s.siteStyle(this.style);
      if (this.clock) s.setWorldClock(...this.clock);
      if (this.snapshot) s.reset(...this.snapshot);
      for (const [input, now] of this.waiting) s.apply(input, now);
      this.waiting = []; this.snapshot = null;
      this.group.add(s.group); this.sites = s;
    });
    return this.ready;
  }

  reset(builds: PublicSite[], buildsRev = 0, now?: number) {
    if (this.sites) { this.sites.reset(builds, buildsRev, now); return; }
    if (typeof buildsRev === 'number' && buildsRev >= this.rev) { this.rev = buildsRev; this.snapshot = [builds, buildsRev, now]; }
    if (builds.some(open)) void this.load();
  }
  apply(input: unknown, now?: number) {
    if (this.sites) { this.sites.apply(input, now); return; }
    if (!namesSite(input)) return;
    // (the layer passes its edge buffer every frame: each message is kept once)
    if (record(input)) { if (this.seen.has(input)) return; this.seen.add(input); }
    this.waiting.push([input, now]); void this.load();
  }
  /** The seq poll's builds revision: one newer than ours is a site this page has not seen, fetched once loaded. */
  checkRevision(rev: unknown) {
    if (this.sites) { this.sites.checkRevision(rev); return; }
    if (typeof rev === 'number' && rev > this.rev) void this.load().then(() => this.sites?.checkRevision(rev));
  }
  heldRemovals(input: unknown, model: SiteModel): Set<string> { return this.sites ? this.sites.heldRemovals(input, model) : new Set(); }
  refinement(...a: Parameters<WorldBuildSites['refinement']>) { return this.sites ? this.sites.refinement(...a) : null; }
  refitDiff(input: unknown) { this.sites?.refitDiff(input); }
  refreshAll(groundChanged = false) { this.sites?.refreshAll(groundChanged); }
  update(nowMs: number) { this.sites?.update(nowMs); }
  setWorldClock(iso: string | null, rate = 1) { if (this.sites) this.sites.setWorldClock(iso, rate); else this.clock = [iso, rate]; }
  siteStyle(style: string): string { if (this.sites) return this.sites.siteStyle(style); this.style = style; return style; }
  hoverTarget(id: string) { return this.sites ? this.sites.hoverTarget(id) : null; }
  inspect() {
    return this.sites ? this.sites.inspect() : { maxRev: this.rev, style: this.style ?? 'ring,label', applied: 0, refetches: 0, labelRedraws: 0, lastError: null, sites: [], loaded: false };
  }
  dispose() { this.disposed = true; this.sites?.dispose(); }
}
