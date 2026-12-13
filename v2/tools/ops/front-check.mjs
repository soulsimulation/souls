#!/usr/bin/env node
// Checks the front door from outside (Engine v2 O19, #2830; the site files are in proxy/ beside this script):
//   node v2/tools/ops/front-check.mjs --v2 <a world the directory lists> [--today <a world only today's system serves>] \
//     [--public https://soul.game] [--old https://sim.eden.art,https://souls.game] [--alias old=slug,...] \
//     [--unlisted <slug>] [--stream /s/<stream>/] [--points a,b] [--stopped <path>] [--map https://name=http://address,...] \
//     [--worlds a,b]
// The release's check from outside (#6339): release-v2.yml's job `front-check` runs it against soul.game after the move.
// Without --today the old-engine half of worlds, headers, robots and gateway is skipped (no listed world is on it).
// Since 0.132 Core (F4) the front door keeps the old home: today's launcher serves every page, a switched world's included,
// and only streams, a switched world's gateway and pairing reach the new system.
// Points (all but `poster` by default), each PASS or a PROBLEM naming it:
//   worlds   /w/<v2>/ and /w/<today>/ (when named) are today's pages; /w/<v2>/v1/edge/ (an old API path) is today's, never redirected
//   client   each world's eden.mjs and /v1/config answer 200 from today's launcher (it serves a switched world's client)
//   aliases  each old alias, at /w/<old>/ and /worlds/w/<old>/, is a same-origin 308 to /w/<slug>/ keeping the query, and
//            lands on today's page
//   domains  each older domain sends GET/HEAD (301 or 308) and POST (308) to the public name, path and query kept; a
//            domain that answers otherwise with no answer from this host's front door (proxy/souls-game.caddy marks each
//            of its answers X-Souls-Redirect) does not reach this host's file yet: a WARNING `domains.not-ours`, not a
//            PROBLEM, so a release whose front door has not installed it still ships its page; an answer from our front
//            door that is wrong stays a PROBLEM. The warning goes in the step that closes #4972, once a release has
//            installed souls-game.caddy (frontdoor-install.sh) and this point passes on soul.game
//   sign-in  the public name is the sign-in home (#4972): the home page's list names it as `authenticationOrigin`, and
//            /v1/auth/config answers the list's issuer
//   headers  pages (/, /pair, each world's) refuse framing by other sites; API answers are noindex; a CSP with a fetch directive allows the counter
//   robots   robots.txt names the sitemap; the sitemap is today's, lists --today and not --unlisted
//   list     / (the home) and the page's world list /__sim/worlds.json are today's 200, /v1/auth/config today's; /v1/account/*
//            is whoever production's front-door file sends it to (proxy/front-paths.json, #6338: the directory). The site
//            has no public /v1/worlds: the directory's list is asked by the launcher on loopback (#7033)
//   address  a forged X-Forwarded-For is never the address today's launcher keys a request on
//   site     /changelog, /changelog.md, /v1/feed and /ops answer from today's launcher
//   stream   <stream>pointer (--stream, else the `stream` of /w/<v2>/v1/bootstrap) answers 200 from the new system
//   gateway  /w/<v2>/v2/ws and /w/<v2>/v1/bootstrap reach the new system; for --today both stay with today's launcher
//   pairing  /pair is the new system's pairing card; /v1/pair/*, /v1/agent/account and /v1/account/view-token reach the
//            new system
//   directory  each of the directory's world routes (a god's handoff and archive, a creator's welcome words and visitors:
//            tools/world-launcher/cutover.mjs DIRECTORY_WORLD_ROUTES) answers in the directory's shape (`refused`), never
//            the launcher's not-found (#6340); a GET, which the directory refuses as a method. /v1/agent/feedback and
//            /v1/agent/reports are the directory's too (a WARNING, not a PROBLEM, while the front door has stamped no
//            answer: it has never been installed, #6004), and the connector's card (/.well-known/mcp/server.json) is 200
//   agents   for every listed world (/__sim/worlds.json, or --worlds) each gateway path of proxy/front-paths.json, one GET:
//            the new system's answer (X-Souls-System v2: 200, 400, 401 or 405; an unknown upload 404) passes; another
//            answer that is not 404 world.new-engine is the launcher's relay (#6553) and passes with a line saying the
//            front door has no line for that world; world.new-engine, a 5xx or no answer is a PROBLEM naming the
//            world and the path
//   files    every name in soulClient.files of /w/<v2>/v1/config answers 200 (a HEAD), and skill.md names the
//            version soulClient.version names
//   poster   (asked for) --stopped, a page behind a stopped origin, shows "back in a moment" as 503 with Retry-After and
//            no-store; an API path behind it (/v1/worlds) answers JSON naming `retry`, with Retry-After (#6848)
// --map reaches a name at another address (a local stand-in); redirects are still checked against the names.
// Read-only: GETs and HEADs, plus a POST to an unknown path that each older domain redirects before anything reads it.
// A request with no HTTP response gets one more attempt after 250 ms within its 15 s budget.
// Exit 0 on PASS (WARNING lines do not fail it).
import { isMain } from '../../../tools/lib/is-main.mjs';
import { readFileSync } from 'node:fs';
import { setTimeout as pause } from 'node:timers/promises';
import { DIRECTORY_WORLD_ROUTES } from '../../../tools/world-launcher/cutover.mjs';
import { rows } from '../../web/src/home/list.ts';

export const POINTS = ['worlds', 'client', 'aliases', 'domains', 'sign-in', 'headers', 'robots', 'list', 'address', 'site', 'stream', 'gateway', 'pairing', 'directory', 'agents', 'files'];
// What goes where behind soul.game (#6338): the gateway's agent paths, and who answers /v1/account/* on production
export const FRONT_PATHS = JSON.parse(readFileSync(new URL('./proxy/front-paths.json', import.meta.url), 'utf8'));
const PRODUCTION_FILE = 'soul-game-moved.caddy';
// A path pattern made one concrete path: `uploads/1220[0-9a-f]{64}` asks for an upload nobody made
export const concrete = (path) => path.replace(/\[[^\]]*\]\{(\d+)\}/g, (_, n) => '0'.repeat(Number(n))).replace(/\*$/, 'session');
const AGENT_OK = [200, 400, 401, 405];
const UA = 'souls-front-check';
const FORGED = '203.0.113.77';   // a documentation address (RFC 5737): no visitor has it
const COUNTER = 'goatcounter.com';

export async function frontCheck({ public: pub = 'https://soul.game', old = ['https://sim.eden.art', 'https://souls.game'], v2, today, aliases = [], unlisted, stream, points = POINTS, stopped, map = {}, worlds, retryMs = 250, fetchImpl = fetch } = {}) {
  const problems = [], seen = [], warnings = [], requests = [];
  const bad = (point, message) => problems.push(`${point}: ${message}`);
  const warn = (point, message) => warnings.push(`${point}: ${message}`);
  const reach = (url) => { for (const [name, at] of Object.entries(map)) if (url.startsWith(name)) return at + url.slice(name.length); return url; };
  const get = async (url, init = {}) => {
    const signal = AbortSignal.timeout(15_000), method = init.method ?? 'GET';
    const options = { redirect: 'manual', ...init, signal, headers: { 'user-agent': UA, ...(init.headers ?? {}) } };
    const address = reach(url);
    const request = { method, url, attempts: 0, status: null };
    requests.push(request);
    for (;;) {
      request.attempts++;
      try {
        const response = await fetchImpl(address, options);
        request.status = response.status;
        return response;
      } catch (error) {
        if (request.attempts === 1 && !signal.aborted) {
          await pause(retryMs);
          if (!signal.aborted) continue;
        }
        throw new Error(`${error.message} after ${request.attempts} attempt${request.attempts === 1 ? '' : 's'}`, { cause: error });
      }
    }
  };
  const page = (path) => get(pub + path, { headers: { accept: 'text/html' } });
  const system = (r) => r.headers.get('x-souls-system') ?? 'unknown';
  const json = async (url) => { const r = await get(url, { headers: { accept: 'application/json' } }); return r.ok ? r.json() : (await r.body?.cancel(), null); };
  const done = async (r) => { await r.arrayBuffer().catch(() => {}); return r; };
  const withText = async (url, init) => {
    try {
      const r = await get(url, init);
      return { r, text: await r.text() };
    } catch (e) {
      return { error: e.message };
    }
  };
  const code = (text) => { try { const b = JSON.parse(text); return b?.code ?? b?.refused ?? null; } catch { return null; } };

  const run = {
    worlds: async () => {
      for (const [slug, flag] of [[v2, 'v2'], [today, 'today']]) {
        const want = 'today';
        if (!slug) { if (flag === 'v2') bad('worlds', 'no --v2 world named'); else seen.push('worlds: no --today world named, its half skipped'); continue; }
        const r = await done(await page(`/w/${slug}/?from=check`));
        seen.push(`worlds: /w/${slug}/ -> ${r.status} ${system(r)}`);
        if (r.status !== 200 || system(r) !== want) bad('worlds', `/w/${slug}/ answered ${r.status} from ${system(r)}, want 200 from ${want}`);
      }
      if (v2) {
        const r = await done(await get(`${pub}/w/${v2}/v1/edge/`));
        seen.push(`worlds: old API /w/${v2}/v1/edge/ -> ${r.status} ${system(r)}`);
        if (r.status >= 300 && r.status < 400) bad('worlds', `/w/${v2}/v1/edge/ redirected (${r.status}), want today's own answer`);
        if (system(r) !== 'today') bad('worlds', `/w/${v2}/v1/edge/ answered by ${system(r)}, want today's launcher`);
      }
    },
    client: async () => {
      if (!v2) return bad('client', 'no --v2 world named');
      // The stopped-launcher run checks only the new system; the full run checks both worlds' client files.
      for (const slug of [v2, today].filter(Boolean)) for (const path of ['eden.mjs', 'v1/config']) {
        const r = await done(await get(`${pub}/w/${slug}/${path}`));
        seen.push(`client: /w/${slug}/${path} -> ${r.status} ${system(r)}`);
        if (r.status !== 200 || system(r) !== 'today') bad('client', `/w/${slug}/${path} answered ${r.status} from ${system(r)}, want 200 from today`);
      }
    },
    aliases: async () => {
      if (!aliases.length) return seen.push('aliases: none named');
      for (const [from, to] of aliases) {
        for (const path of [`/w/${from}/`, `/worlds/w/${from}/`]) {
          const r = await done(await page(`${path}?view=map`)), loc = r.headers.get('location');
          const at = loc ? new URL(loc, pub + path) : null, want = `${pub}/w/${to}/?view=map`;
          seen.push(`aliases: ${path}?view=map -> ${r.status} ${loc ?? ''}`);
          if (r.status !== 308 || at?.href !== want) { bad('aliases', `${path}: ${r.status} to ${at?.href ?? 'nowhere'}, want 308 to ${want}`); continue; }
          const land = await done(await page(at.pathname + at.search)), wantSys = 'today';
          if (land.status !== 200 || system(land) !== wantSys) bad('aliases', `${at.pathname} answered ${land.status} from ${system(land)}, want 200 from ${wantSys}`);
        }
      }
    },
    domains: async () => {
      for (const d of old) {
        const wrong = []; let ours = false;
        for (const [method, path, status] of [['GET', `/w/${v2 ?? 'eden'}/?view=map&x=1`, [301, 308]], ['HEAD', '/', [301, 308]], ['POST', '/w/x/v1/front-check', [308]]]) {
          let r; try { r = await done(await get(d + path, { method })); } catch (e) { bad('domains', `${method} ${d}${path}: ${e.message}`); continue; }
          const loc = r.headers.get('location');
          if (r.headers.has('x-souls-redirect')) ours = true;
          seen.push(`domains: ${method} ${d}${path} -> ${r.status} ${loc ?? ''}${r.headers.has('x-souls-redirect') ? ' (our front door)' : ''}`);
          if (!status.includes(r.status) || loc !== pub + path) wrong.push(`${method} ${d}${path}: ${r.status} ${loc ?? 'no location'}, want ${status.join(' or ')} ${pub + path}`);
        }
        if (wrong.length && !ours) warn('domains', `domains.not-ours: ${d} does not reach this host's front door yet (no answer carries X-Souls-Redirect; a release with front_door=install puts proxy/souls-game.caddy in place, #4972): ${wrong.join('; ')}`);
        else for (const w of wrong) bad('domains', w);
      }
    },
    'sign-in': async () => {
      const auth = (await json(`${pub}/__sim/worlds.json`))?.auth, config = await json(`${pub}/v1/auth/config`);
      seen.push(`sign-in: the list's authenticationOrigin ${auth?.authenticationOrigin || 'none'}, issuer ${auth?.clerkIssuer || 'none'}; /v1/auth/config issuer ${config?.clerkIssuer || 'none'}`);
      if (auth?.authenticationOrigin !== pub) bad('sign-in', `the home page's list names ${auth?.authenticationOrigin || 'no'} authenticationOrigin, want ${pub}`);
      if (!auth?.clerkIssuer || config?.clerkIssuer !== auth.clerkIssuer) bad('sign-in', `/v1/auth/config answers issuer ${config?.clerkIssuer || 'none'}, want the list's (${auth?.clerkIssuer || 'none'})`);
    },
    headers: async () => {
      for (const path of ['/', '/pair', ...[v2, today].filter(Boolean).map((slug) => `/w/${slug}/`)]) {
        const r = await done(await page(path)), xfo = r.headers.get('x-frame-options') ?? '', csp = r.headers.get('content-security-policy') ?? '';
        seen.push(`headers: ${path} x-frame-options ${xfo || 'none'}; csp ${csp || 'none'}`);
        if (!/^(deny|sameorigin)$/i.test(xfo) && !/frame-ancestors\s+('none'|'self')/.test(csp)) bad('headers', `${path} may be framed by another site`);
        if (/(default|connect|img)-src/.test(csp) && !csp.includes(COUNTER)) bad('headers', `${path}: its CSP blocks the visitor counter (${COUNTER})`);
      }
      for (const path of ['/__sim/healthz', '/__sim/worlds.json', ...[today, v2].filter(Boolean).map((slug) => `/w/${slug}/v1/config`)]) {
        const r = await done(await get(pub + path)), tag = r.headers.get('x-robots-tag') ?? '';
        seen.push(`headers: ${path} -> ${r.status} x-robots-tag ${tag || 'none'}`);
        if (!/noindex/.test(tag)) bad('headers', `${path} may be indexed (no X-Robots-Tag noindex)`);
      }
    },
    robots: async () => {
      const robots = await (await get(`${pub}/robots.txt`)).text();
      if (!/^Sitemap: \S+\/sitemap\.xml$/m.test(robots)) bad('robots', 'robots.txt names no sitemap');
      const r = await get(`${pub}/sitemap.xml`), map = await r.text();
      const listed = new Set([...map.matchAll(/<loc>[^<]*\/w\/([^/<]+)\/<\/loc>/g)].map((m) => m[1]));
      seen.push(`robots: the sitemap (${r.status} ${system(r)}) lists ${listed.size} worlds`);
      if (r.status !== 200 || system(r) !== 'today') bad('robots', `the sitemap answered ${r.status} from ${system(r)}, want 200 from today`);
      if (today && !listed.has(today)) bad('robots', `the sitemap leaves out ${today}`);
      if (unlisted && listed.has(unlisted)) bad('robots', `the sitemap lists the unlisted world ${unlisted}`);
    },
    list: async () => {
      const home = await done(await page('/'));
      seen.push(`list: / -> ${home.status} ${system(home)}`);
      if (home.status !== 200 || system(home) !== 'today') bad('list', `/ answered ${home.status} from ${system(home)}, want today's home (200)`);
      for (const [path, ok] of [['/__sim/worlds.json', (s) => s === 200], ['/v1/auth/config', (s) => s < 500]]) {
        const r = await done(await get(pub + path, { headers: { accept: 'application/json' } }));
        seen.push(`list: ${path} -> ${r.status} ${system(r)}`);
        if (system(r) !== 'today' || !ok(r.status)) bad('list', `${path} answered ${r.status} from ${system(r)}, want today's launcher`);
      }
      // accounts follow production's file: the paths it sends to the directory answer from the new system
      for (const path of (FRONT_PATHS.directory.site[PRODUCTION_FILE] ?? []).filter((p) => p.endsWith('*')).map(concrete)) {
        const r = await done(await get(pub + path, { headers: { accept: 'application/json' } }));
        seen.push(`list: ${path} -> ${r.status} ${system(r)} (${PRODUCTION_FILE} sends it to the directory)`);
        if (system(r) !== 'v2' || r.status >= 500) bad('list', `${path} answered ${r.status} from ${system(r)}, want the directory's (v2)`);
      }
    },
    address: async () => {
      const r = await get(`${pub}/__sim/whoami`, { headers: { 'x-forwarded-for': FORGED } }), a = r.ok ? (await r.json()).address : (await r.body?.cancel(), null);
      seen.push(`address: with X-Forwarded-For ${FORGED} the launcher keyed ${a}`);
      if (!a || a === FORGED) bad('address', `the launcher keyed ${a ?? 'nothing'} with a forged X-Forwarded-For`);
    },
    site: async () => {
      const shown = ['cache-control', 'content-type', 'x-robots-tag'];
      for (const [path, accept, want] of [['/changelog', 'text/html', (r, b) => /<html/i.test(b)],
        ['/changelog.md', 'text/markdown', (r, b) => /^#/m.test(b)],
        ['/v1/feed', 'application/json', (r, b) => { try { const d = JSON.parse(b); return Array.isArray(d.items) && 'next' in d; } catch { return false; } }],
        ['/ops', 'text/html', (r) => r.status < 500]]) {
        const r = await get(pub + path, { headers: { accept } }), body = await r.text();
        seen.push(`site: ${path} -> ${r.status} ${system(r)}; ${shown.map((h) => `${h}: ${(r.headers.get(h) ?? 'none').slice(0, 60)}`).join('; ')}`);
        if ((path !== '/ops' && r.status !== 200) || system(r) !== 'today' || !want(r, body)) bad('site', `${path} answered ${r.status} from ${system(r)}, want today's page`);
      }
    },
    stream: async () => {
      const at = stream ?? (v2 ? (await json(`${pub}/w/${v2}/v1/bootstrap`))?.stream : null);
      if (!at) return bad('stream', v2 ? `/w/${v2}/v1/bootstrap names no stream` : 'no --stream or --v2 named');
      const r = await done(await get(`${pub}${at}pointer`));
      seen.push(`stream: ${at}pointer -> ${r.status} ${system(r)}`);
      if (r.status !== 200 || system(r) !== 'v2') bad('stream', `${at}pointer answered ${r.status} from ${system(r)}, want 200 from v2`);
    },
    gateway: async () => {
      for (const [slug, want] of [[v2, 'v2'], [today, 'today']]) {
        if (!slug) continue;
        for (const path of ['v2/ws', 'v1/bootstrap']) {
          const r = await done(await get(`${pub}/w/${slug}/${path}`));
          seen.push(`gateway: /w/${slug}/${path} -> ${r.status} ${system(r)}`);
          if (system(r) !== want || r.status === 502) bad('gateway', `/w/${slug}/${path} answered ${r.status} from ${system(r)}, want ${want}'s answer`);
        }
      }
    },
    pairing: async () => {
      const card = await get(`${pub}/pair`, { headers: { accept: 'text/html' } }), html = await card.text();
      seen.push(`pairing: /pair -> ${card.status} ${system(card)}`);
      if (card.status !== 200 || system(card) !== 'v2' || !/<html/i.test(html)) bad('pairing', `/pair answered ${card.status} from ${system(card)}, want the new pairing card (200 from v2)`);
      for (const path of ['/v1/pair/poll', '/v1/agent/account', '/v1/account/view-token']) {
        const r = await done(await get(pub + path, { headers: { accept: 'application/json' } }));
        seen.push(`pairing: ${path} -> ${r.status} ${system(r)}`);
        if (system(r) !== 'v2' || r.status === 502) bad('pairing', `${path} answered ${r.status} from ${system(r)}, want the new system's directory`);
      }
    },
    directory: async () => {
      for (const path of DIRECTORY_WORLD_ROUTES) {
        const r = await get(pub + path, { headers: { accept: 'application/json' } }), text = await r.text();
        let body = null; try { body = JSON.parse(text); } catch {}
        seen.push(`directory: ${path} -> ${r.status} ${system(r)} ${text.slice(0, 60)}`);
        if (typeof body?.refused !== 'string' || r.status === 502) bad('directory', `${path} answered ${r.status} from ${system(r)} (${text.slice(0, 60)}), want the directory's answer`);
      }
      // a Soul's feedback and reports (#6004): the directory's (a GET it refuses as a method), never a not-found
      for (const path of ['/v1/agent/feedback', '/v1/agent/reports']) {
        const r = await get(pub + path, { headers: { accept: 'application/json' } }), text = await r.text(), why = code(text);
        seen.push(`directory: ${path} -> ${r.status} ${system(r)} ${text.slice(0, 60)}`);
        if (r.status >= 500 || !why || why === 'not-found') {
          const said = `${path} answered ${r.status} from ${system(r)} (${text.slice(0, 60)}), want the directory's answer`;
          if (r.headers.get('x-souls-system')) bad('directory', said);
          else warn('directory', `${said}; a warning while the front door stamps no answer (never installed, #6004)`);
        }
      }
      const card = await done(await get(`${pub}/.well-known/mcp/server.json`, { headers: { accept: 'application/json' } }));
      seen.push(`directory: the connector's card /.well-known/mcp/server.json -> ${card.status} ${system(card)}`);
      if (card.status !== 200) bad('directory', `the connector's card /.well-known/mcp/server.json answered ${card.status} from ${system(card)}, want 200`);
    },
    agents: async () => {
      let names = worlds;
      if (!names) {
        const list = await json(`${pub}/__sim/worlds.json`);
        if (!list) return bad('agents', '/__sim/worlds.json gave no list of worlds');
        names = rows(null, list).map((row) => row.slug);
      }
      if (!names.length) return bad('agents', 'no listed world');
      const paths = FRONT_PATHS.gateway.paths.map(concrete);
      for (const slug of names) {
        const relayed = new Set();
        for (const path of paths) {
          const url = `${pub}/w/${slug}/v2/${path}`, a = await withText(url, { headers: { accept: 'application/json' } });
          if (a.error) { bad('agents', `/w/${slug}/v2/${path}: no answer (${a.error})`); continue; }
          const { r, text } = a, sys = system(r), why = code(text);
          seen.push(`agents: /w/${slug}/v2/${path} -> ${r.status} ${sys}${why ? ` ${why}` : ''}`);
          // an upload nobody made is the gateway's 404 with no body; a launcher's 404 names its code
          const ok = AGENT_OK.includes(r.status) || (r.status === 404 && path.startsWith('uploads/') && (sys === 'v2' || !why));
          if (why === 'world.new-engine' || r.status >= 500) bad('agents', `/w/${slug}/v2/${path} answered ${r.status} ${why ?? ''} from ${sys}: the world's gateway is not reached`);
          else if (sys === 'v2' && !ok) bad('agents', `/w/${slug}/v2/${path} answered ${r.status} ${why ?? ''} from v2, want 200, 400, 401 or 405`);
          else if (sys !== 'v2' && !ok) bad('agents', `/w/${slug}/v2/${path} answered ${r.status} ${why ?? ''} from ${sys}, want the world's gateway`);
          else if (sys !== 'v2') relayed.add(path);
        }
        if (relayed.size) seen.push(`agents: relayed, the front door has no line for ${slug} (${relayed.size} of ${paths.length} paths through the launcher)`);
      }
    },
    files: async () => {
      if (!v2) return bad('files', 'no --v2 world named');
      const config = await json(`${pub}/w/${v2}/v1/config`), client = config?.soulClient;
      if (!client || !Array.isArray(client.files)) return bad('files', `/w/${v2}/v1/config names no soulClient.files`);
      for (const { name } of client.files) {
        const r = await done(await get(`${pub}/w/${v2}/${name}`, { method: 'HEAD' }));
        seen.push(`files: /w/${v2}/${name} -> ${r.status} ${system(r)}`);
        if (r.status !== 200) bad('files', `/w/${v2}/${name} answered ${r.status} from ${system(r)}, want 200 (soulClient.files names it)`);
      }
      const skill = await get(`${pub}/w/${v2}/skill.md`), text = await skill.text();
      const named = /^\s*version:\s*"?([^"\s]+)"?\s*$/m.exec(text)?.[1] ?? null;
      seen.push(`files: skill.md names version ${named ?? 'none'}; soulClient.version ${client.version}`);
      if (skill.status !== 200 || named !== client.version) bad('files', `/w/${v2}/skill.md names version ${named ?? 'none'} (${skill.status}), want ${client.version} (soulClient.version)`);
    },
    poster: async () => {
      if (!stopped) return bad('poster', 'name a page behind a stopped origin with --stopped');
      const r = await page(stopped), body = await r.text();
      seen.push(`poster: ${stopped} -> ${r.status} retry-after ${r.headers.get('retry-after') ?? 'none'}`);
      if (r.status !== 503 || !/back in a moment/i.test(body) || !r.headers.get('retry-after') || !/no-store/.test(r.headers.get('cache-control') ?? '')) bad('poster', `${stopped} answered ${r.status}, want 503 "back in a moment" with Retry-After and no-store`);
      const api = await get(`${pub}/v1/worlds`, { headers: { accept: 'application/json' } }), text = await api.text();
      let retry; try { retry = JSON.parse(text).retry; } catch {}
      seen.push(`poster: /v1/worlds -> ${api.status} retry-after ${api.headers.get('retry-after') ?? 'none'} ${text.slice(0, 60)}`);
      if (api.status < 500 || !Number.isFinite(retry) || !api.headers.get('retry-after')) bad('poster', `/v1/worlds answered ${api.status} (${text.slice(0, 60)}), want JSON naming retry with Retry-After`);
    },
  };
  for (const p of points) { try { if (!run[p]) throw Error(`no such point (${Object.keys(run).join(', ')})`); await run[p](); } catch (e) { bad(p, e.message); } }
  return { pass: problems.length === 0, problems, warnings, seen, requests };
}

if (isMain(import.meta.url)) {
  const a = process.argv.slice(2), opt = (k, d) => { const i = a.indexOf(k); return i >= 0 ? a[i + 1] : d; };
  const list = (k) => opt(k)?.split(',').filter(Boolean);
  const pairs = (k) => (list(k) ?? []).map((p) => { const i = p.indexOf('='); return [p.slice(0, i), p.slice(i + 1)]; });
  const r = await frontCheck({ public: opt('--public', 'https://soul.game'), old: list('--old') ?? ['https://sim.eden.art', 'https://souls.game'],
    v2: opt('--v2'), today: opt('--today'), aliases: pairs('--alias'), unlisted: opt('--unlisted'), stream: opt('--stream'), stopped: opt('--stopped'),
    points: list('--points') ?? POINTS, map: Object.fromEntries(pairs('--map')), worlds: list('--worlds') });
  for (const { method, url, attempts, status } of r.requests) {
    console.log(`  request ${method} ${url} -> ${status ?? 'no answer'} (${attempts} attempt${attempts === 1 ? '' : 's'})`);
  }
  for (const s of r.seen) console.log(`  ${s}`);
  for (const w of r.warnings) console.log(`  WARNING ${w}`);
  for (const p of r.problems) console.log(`  PROBLEM ${p}`);
  console.log(r.pass ? 'PASS' : 'FAIL');
  process.exitCode = r.pass ? 0 : 1;
}
