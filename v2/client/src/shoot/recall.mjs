// #6086 (K35): a moment the Soul remembers, filmed after the fact from the world's own history. Nothing here runs while
// the Soul lives: a picture is made only when the owner picks a moment (`recordings film <record>`, or the dashboard's
// button) or asks for the digest's notable moments (`recordings film --notable`), and only once the owner has said yes
// (`recordings on`). The only callers are `recordings` and the dashboard's film route, both in `../home/commands.mjs`.
//
// How (the first step's finding, in the pull request): the world's page opens a recorded moment at a place from a link,
// `<page>?place=<place id>#t=<world µs>` (apps/web/src/place-link.ts, REC3 #5781; the v2 page reads `#…&t=` too), from the
// public history any visitor reads. `shoot`'s anonymous headless browser (`./shoot.mjs` `withWorld`: no token, no
// sign-in, cookies cleared) loads it, the page's capture hook (#5022) puts a camera on the place from above its corner
// (else on the Soul), and the picture is checked against the moment: one the page drew more than MOMENT_SLACK_US away
// (history not kept that far back, or a world whose clock is not wall time) is not kept. A still, not a clip.
import { mkdirSync, readFileSync, renameSync, statSync, unlinkSync } from 'node:fs';
import { join } from 'node:path';
import { readLog } from '../soul/digest.mjs';
import { request } from '../daemon/client.mjs';
import { runtimeOf } from '../home/home.mjs';
import { soulDay } from '../home/soul-day.mjs';
import { NO_BROWSER, findPlaywright, globalNodeModules, picture, settle, withWorld } from './shoot.mjs';
import { NOTABLE_MOST, fileOf, momentOf, prune, readRecordings, recordingsDir, setRecordings, summaryOf, writeRecordings } from './recordings.mjs';

/** A picture drawn further than this from the moment asked is not that moment, µs. */
export const MOMENT_SLACK_US = 120_000_000;
export const USAGE = 'recordings [on|off] [--limit-mb N]  |  recordings film <record id>... | --notable [--day YYYY-MM-DD]  [--page <url>] [--soul <id>]';
const SIZE = [1280, 720];
const fail = (code, detail) => Object.assign(new Error(detail), { code });

/**
 * The world time of a real time (ms) on the world's clock, as the Soul's running client reads it from its copy (`moment`,
 * a read that asks the world nothing), with the Soul's body (the node the page draws it as): `{worldUs, body}`, or null
 * when no client of this Soul answers. Starts nothing.
 */
export async function worldTimeOf(home, soul, realMs) {
  try {
    const a = await request(runtimeOf(home, soul).socket, { op: 'moment', real: realMs }, 3000);
    return a?.ok && Number.isSafeInteger(a.worldUs) ? { worldUs: a.worldUs, body: typeof a.body === 'string' ? a.body : null } : null;
  } catch { return null; }
}

/** The page's address for a moment: the place in `?place=`, the world time in `#t=` (and nothing else of the page's). */
export function momentAddress(page, moment) {
  let u;
  try { u = new URL(page); } catch { throw fail('page-not-a-url', 'the world page is not an address'); }
  u.searchParams.set('place', moment.place);
  u.hash = new URLSearchParams({ t: String(Math.round(moment.worldUs)) }).toString();
  return u.href;
}

/** The world page to film in: `--page`, else `SOULS_PAGE`, else the page of the record's world in config.json, else the home's only one. */
export function pageFor(home, world, { page = null, env = {} } = {}) {
  if (page) return page;
  if (env.SOULS_PAGE) return env.SOULS_PAGE;
  let worlds = {};
  try { worlds = JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')).worlds ?? {}; } catch { /* no config */ }
  const own = world && worlds[world] ? worlds[world].page ?? worlds[world].url : null;
  if (own) return own;
  const all = Object.values(worlds).map((w) => w.page ?? w.url).filter(Boolean);
  if (all.length === 1) return all[0];
  throw fail('which-page', 'no page for this world in config.json: give it as --page <url>');
}

/**
 * One moment, filmed: record `record` of Soul `soul`'s memory, as a JPEG in its `recordings/`. `pw` is Playwright, or
 * null when this machine has none: then nothing is made and the answer says why. Answers the row kept, or a refusal.
 */
export async function filmMoment({ home, soul, record, page = null, env = {}, pw, now = () => new Date().toISOString(), worldOf = (ms) => worldTimeOf(home, soul, ms) }) {
  const soulDir = join(home, 'souls', soul), index = readRecordings(soulDir);
  if (!index.on) return { ok: false, code: 'recordings-off', detail: 'recordings are off for this Soul: the owner turns them on (`recordings on`, or the dashboard)' };
  const moment = momentOf(readLog(soulDir), record);
  // The world's own clock when the Soul's client answers; else wall time, which the picture is checked against.
  const exact = await worldOf(Date.parse(moment.at));
  if (exact !== null) Object.assign(moment, { worldUs: exact.worldUs, clock: 'world', body: exact.body });
  const had = index.items.find((r) => r.record === record);
  if (had) return { ok: true, already: true, recording: summaryOf({ ...index, items: [had] }).items[0] };
  const refuse = (code, detail) => { index.lastRefusal = { code, at: now() }; writeRecordings(soulDir, index); return { ok: false, code, detail }; };
  if (!pw) return refuse('no-browser', NO_BROWSER);
  const address = momentAddress(pageFor(home, moment.world, { page, env }), moment), file = fileOf(record), dir = recordingsDir(soulDir);
  const out = join(dir, file.replace(/\.jpg$/, '.part.jpg'));
  let shot;
  const cost = {}, t0 = Date.now();
  try {
    shot = await withWorld({ address, profile: join(home, 'cache', 'shoot-browser'), size: SIZE, pw, timings: cost }, async (p) => {
      // The Soul itself as it was then, when its body is known; else the place.
      const aimed = await p.evaluate((names) => names.reduce((hit, n) => hit ?? (n ? globalThis.v2.capture.aim(n) : null), null), [moment.body ?? null, moment.place]);
      if (!aimed) return null;
      await settle(p);
      mkdirSync(dir, { recursive: true });
      const at = await picture(p, out);
      // What the page fetched for it (bytes over the network; cached ones count 0), and of that the world's history.
      const fetched = await p.evaluate(() => performance.getEntriesByType('resource').reduce((n, r) => {
        n.bytes += r.transferSize ?? 0; if (/\/history\//.test(r.name)) n.history += r.transferSize ?? 0; return n;
      }, { bytes: 0, history: 0 })).catch(() => null);
      return { spot: aimed.spot, at, fetched };
    });
    Object.assign(cost, { totalMs: Date.now() - t0, ...(shot?.fetched ? { fetchedBytes: shot.fetched.bytes, historyBytes: shot.fetched.history } : {}) });
  } catch (e) {
    if (e.code === 'no-browser') return refuse('no-browser', e.message);
    throw e;
  }
  const drop = () => { try { unlinkSync(out); } catch { /* none written */ } };
  if (!shot) { drop(); return refuse('nothing-to-aim-at', `the page at that moment has neither the place ${moment.place} nor this Soul`); }
  if (!Number.isFinite(shot.at) || Math.abs(shot.at - moment.worldUs) > MOMENT_SLACK_US) {
    drop();
    return { ...refuse('moment-not-kept', 'the page did not draw that moment (its history may not reach back that far): nothing was kept'), asked: moment.worldUs, drawn: shot.at ?? null, clock: moment.clock ?? 'wall', cost };
  }
  renameSync(out, join(dir, file));
  const row = { record, at: moment.at, worldUs: moment.worldUs, drawnUs: shot.at, place: moment.place, name: moment.name ?? shot.spot?.name ?? null, file, bytes: statSync(join(dir, file)).size, made: now() };
  const fresh = readRecordings(soulDir);   // as it is now, with the row
  fresh.items = [...fresh.items.filter((r) => r.record !== record), row];
  delete fresh.lastRefusal;
  const removed = prune(soulDir, fresh, record);
  writeRecordings(soulDir, fresh);
  return { ok: true, recording: summaryOf({ ...fresh, items: [row] }).items[0], removed, clock: moment.clock ?? 'wall', cost };
}

/** The digest's notable moments of a day (the newest day in memory, or `day`) that have a place and no picture yet. */
export function notableMoments(soulDir, { day = null } = {}) {
  const d = soulDay(soulDir, { days: 31 }), kept = new Set(readRecordings(soulDir).items.map((r) => r.record));
  const pick = day ? d.days.find((x) => x.day === day) : d.days[0];
  return [...new Set((pick?.entries ?? []).map((e) => e.film).filter((r) => r && !kept.has(r)))].slice(0, NOTABLE_MOST);
}

/** Playwright, as `shoot` finds it: SOULS_PLAYWRIGHT, the folder asked from, the home, the global npm folder. */
export const playwrightFor = (home, env = {}, cwd = process.cwd()) => findPlaywright([env.SOULS_PLAYWRIGHT, cwd, home, globalNodeModules()]);

/** `recordings …` for Soul `soul` of `home`. */
export async function recordingsCommand(home, soul, args, { env = {}, cwd = process.cwd(), pw, now } = {}) {
  const soulDir = join(home, 'souls', soul);
  const at = (flag) => { const k = args.indexOf(flag); if (k < 0) return undefined; const v = args[k + 1]; if (v === undefined || v.startsWith('--')) throw fail('usage', `${flag} needs a value. ${USAGE}`); return v; };
  const page = at('--page') ?? null, day = at('--day') ?? null, limitMb = at('--limit-mb');
  const words = args.filter((a, k) => !a.startsWith('--') && !['--page', '--day', '--limit-mb', '--soul'].includes(args[k - 1]));
  const [verb, ...rest] = words;
  if (verb === undefined) return { ok: true, soul, ...(limitMb !== undefined ? setRecordings(soulDir, { limitMb }) : summaryOf(readRecordings(soulDir), soulDir)) };
  if (verb === 'on' || verb === 'off') return { ok: true, soul, ...setRecordings(soulDir, { on: verb === 'on', limitMb }), note: verb === 'on' ? 'Nothing is filmed as it happens. A picture is made only when a moment is asked for, from the world\'s public history.' : 'Pictures already made are kept; none are made now.' };
  if (verb !== 'film') throw fail('usage', USAGE);
  if (day !== null && !/^\d{4}-\d\d-\d\d$/.test(day)) throw fail('usage', '--day is YYYY-MM-DD');
  const records = args.includes('--notable') ? notableMoments(soulDir, { day }) : rest;
  if (!records.length) return { ok: true, soul, made: [], note: args.includes('--notable') ? 'no notable moment with a place is waiting for a picture' : USAGE };
  const browser = pw === undefined ? playwrightFor(home, env, cwd) : pw, made = [];
  for (const record of records) {
    try { made.push({ record, ...await filmMoment({ home, soul, record, page, env, pw: browser, ...(now ? { now } : {}) }) }); }
    catch (e) { made.push({ record, ok: false, code: e.code ?? 'film-failed', detail: String(e.message).split('\n')[0].slice(0, 200) }); }
    if (made.at(-1).code === 'no-browser' || made.at(-1).code === 'recordings-off') break;
  }
  return { ok: made.some((m) => m.ok), soul, made };
}
