#!/usr/bin/env node
// #4159: turn a world's live stream on the CDN on or off, in the cutover binding the launcher reads again within a second
// (cutover.mjs cutoverFence): `on` sets the world's `v2StreamOrigin` to https://stream.soul.game, `off` removes it. Pages
// loaded after that read the stream from the CDN (on) or from soul.game's own /s/ (off); open pages keep what they had
// until they reload. The previous file is kept beside it as `<file>.bak.<ms>`; the new one keeps its owner and mode.
//   sudo node tools/world-launcher/stream-cdn-switch.mjs [--binding /etc/souls/cutover-binding.json] <slug> on|off
// Prints the world's entry and the origin its page now reads. Refuses a slug neither bound nor routed.
// #4986: with `--first-load` it switches the world's `firstLoadOrigin` (https://cdn.soul.game) instead: the asset CDN the
// launcher looks on for copies of the replica it serves and of the web build's own files, and names each to the page
// (`v2ReplicaCdn`, `appCdn`) once it has seen it there (cutover.mjs edgeLook).
//   sudo node tools/world-launcher/stream-cdn-switch.mjs --first-load <slug> on|off
// #6530: `--default on|off` sets the binding file's site-wide `streamOriginDefault` to the CDN or to `false`: with it on, every
// routed world's page reads its stream from the CDN, bound or created, unless switched off by name. A slug the
// binding does not bind but its routes table routes to the new engine (a created world) can then be switched too
// (the stream only; kept in the file's `routeOnlyWorlds`). `off` for a world then writes `v2StreamOrigin: false`.
// Each release sets the default on a binding that has none (v2/tools/ops/release/release.sh `stream binding`), so it is
// on with no hand step; `--default off` writes `false`, which releases keep.
//   sudo node tools/world-launcher/stream-cdn-switch.mjs --default on
import { chownSync, copyFileSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs';
import { bindingsOf, cutoverFence, publicStream } from './cutover.mjs';
import { isMain } from '../lib/is-main.mjs';

export const STREAM_CDN = 'https://stream.soul.game';
export const FIRST_LOAD_CDN = 'https://cdn.soul.game';
const FIELDS = { v2StreamOrigin: STREAM_CDN, firstLoadOrigin: FIRST_LOAD_CDN };

/** The binding with `slug`'s `v2StreamOrigin` (or, #4986, the other `field` of FIELDS) switched `on` or off. #6530: with
 *  the binding file's site-wide `streamOriginDefault` set, a world follows it unless its own switch says otherwise, so
 *  `on` removes the world's own value and `off` sets `v2StreamOrigin: false`; with none, `on` names the CDN and `off`
 *  removes it, as before. A world no binding binds but `routes` (the routes table's `worlds`) routes to the new engine
 *  is switched in the file's `routeOnlyWorlds` (the stream only). Throws when no world is `slug`. */
export function switched(binding, slug, on, field = 'v2StreamOrigin', routes = {}) {
  if (!Object.hasOwn(FIELDS, field)) throw Error(`no switch for ${field}`);
  const follows = field === 'v2StreamOrigin' && !!binding.streamOriginDefault;
  const set = (w) => {
    const { [field]: _, ...rest } = w;
    if (follows) return on ? rest : { ...rest, [field]: false };
    return on ? { ...rest, [field]: FIELDS[field] } : rest;
  };
  let out;
  if (bindingsOf(binding).some((w) => w.canonicalSlug === slug)) {
    const one = (w) => (w.canonicalSlug === slug ? set(w) : w);
    out = Array.isArray(binding.worlds) ? { ...binding, worlds: binding.worlds.map(one) } : one(binding);
  } else {
    const r = Object.hasOwn(routes, slug) ? routes[slug] : null;
    if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(slug) || !r || r.canonical !== true || r.archived === true || !publicStream(r.stream)) throw Error(`no world ${slug} in the binding or the routes table`);
    if (field !== 'v2StreamOrigin') throw Error(`${slug} is not bound: only its stream can be switched`);
    const { [slug]: was = {}, ...others } = binding.routeOnlyWorlds ?? {}, now = set(was);
    const { routeOnlyWorlds: _, ...rest } = binding, worlds = Object.keys(now).length ? { ...others, [slug]: now } : others;
    out = Object.keys(worlds).length ? { ...rest, routeOnlyWorlds: worlds } : rest;
  }
  cutoverFence({ binding: out }); // the launcher's own check: an invalid result is never written
  return out;
}

/** #6530: the binding with the site-wide `streamOriginDefault` set to the stream CDN (`on`): every routed world's page
 *  then reads its stream there, except a world switched off by name; or to `false` (off): every world reads its own
 *  origin but one named on, and a release leaves it off. */
export function defaulted(binding, on) {
  const out = { ...binding, streamOriginDefault: on ? STREAM_CDN : false };
  cutoverFence({ binding: out });
  return out;
}

/** What the page of `slug` reads its stream from under `binding`: the origin, or null for its own. */
export function streamOriginOf(binding, slug) {
  const own = bindingsOf(binding).find((w) => w.canonicalSlug === slug) ?? binding.routeOnlyWorlds?.[slug] ?? {};
  return own.v2StreamOrigin === false ? null : own.v2StreamOrigin ?? (binding.streamOriginDefault || null);
}

if (isMain(import.meta.url)) { // production runs it through /srv/sim-worlds/production, a link to the live release
  const argv = process.argv.slice(2), i = argv.indexOf('--binding');
  const file = i < 0 ? '/etc/souls/cutover-binding.json' : argv.splice(i, 2)[1];
  const f = argv.indexOf('--first-load'), field = f < 0 ? 'v2StreamOrigin' : (argv.splice(f, 1), 'firstLoadOrigin');
  const d = argv.indexOf('--default'), site = d >= 0 && (argv.splice(d, 1), true);
  const [slug, mode] = site ? [null, argv[0]] : argv;
  if ((!site && !slug) || !['on', 'off'].includes(mode) || (site && f >= 0)) { console.error('usage: stream-cdn-switch.mjs [--binding <file>] [--first-load] <slug> on|off | --default on|off'); process.exit(2); }
  const binding = JSON.parse(readFileSync(file, 'utf8'));
  let out;
  if (site) out = defaulted(binding, mode === 'on');
  else {
    // a world the binding does not bind is looked for in its routes table (a created world)
    let routes = {};
    if (!bindingsOf(binding).some((w) => w.canonicalSlug === slug)) { try { routes = JSON.parse(readFileSync(bindingsOf(binding)[0].routesFile, 'utf8')).worlds ?? {}; } catch { routes = {}; } }
    out = switched(binding, slug, mode === 'on', field, routes);
  }
  const st = statSync(file);
  copyFileSync(file, `${file}.bak.${Date.now()}`);
  writeFileSync(`${file}.new`, JSON.stringify(out, null, 1) + '\n', { mode: st.mode & 0o777 });
  try { chownSync(`${file}.new`, st.uid, st.gid); } catch { /* not root: the file is this user's, as before */ }
  renameSync(`${file}.new`, file);
  if (site) console.log(JSON.stringify({ streamOriginDefault: out.streamOriginDefault || null }));
  else console.log(JSON.stringify({ ...(bindingsOf(out).find((w) => w.canonicalSlug === slug) ?? { canonicalSlug: slug, ...out.routeOnlyWorlds?.[slug] }), streamOrigin: streamOriginOf(out, slug) }));
}
