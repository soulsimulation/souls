// The walk's own company (#8225). S7b asks the person's Soul to "say hello to whoever is near" and passes on words seen
// above it, so someone must be near whatever hour it is in Eden: the walk brings a second Soul and stands it within
// hearing of the person's first. No model drives it: it is the marked test person's, with a client home of its own,
// paired, approved and retired as the release look's Soul is (../release/test-soul.mjs). The naive agent is told
// nothing of it, and nothing it does counts in the person's prompts, clicks or times.
//
//   const friend = company({ page, site, folder, install, owner });
//   const r = await friend.bring(soul);   // {near: true, metres, seconds} | {near: false, why}; never throws
//   await friend.leave();                 // on every way out, once: {result: 'pass'|'fail', note}; never throws
import { rmSync } from 'node:fs';
import { until, askPair, approveAt, pressApprove, standing, actFollowing, retireSoul } from '../release/test-soul.mjs';
import { stopAgentProcesses } from './agent.mjs';
import { mine } from './checks.mjs';
import { pageState } from './page.mjs';

/** The company's name: one word, never the person's Soul's (SOUL_NAME) nor the look's (Lookout). */
export const COMPANY_NAME = 'Companion';
/** How near (m, on the ground) a Soul must come to hear ordinary talk: the world's own (v2/crates/sim/src/speech `ENTER`). */
export const HEARING_M = 4;
/** How long each part may take, in seconds. The walk is from where a new Soul arrives to S7a's place (about 100 m). */
export const COMPANY_LIMITS = { approve: 60, stand: 90, walk: 240, resend: 15 };

/** How far apart (m, on the ground) the company and the person's Soul stand on the page, or null when either is not
 *  drawn there. */
export function apart(state, soul, name = COMPANY_NAME) {
  const a = mine(state, { name })?.p, b = mine(state, soul)?.p;
  return a && b ? Math.hypot(a[0] - b[0], a[2] - b[2]) : null;
}

/** One company. `page`: the person's page, where its card is approved; `site`: the world's address; `folder`: its empty
 *  client home, removed as it leaves; `install(site, folder)` → its client; `owner(run)`: `run(account)` with the test
 *  person's `account(path, body)`, for as long as it runs. */
export function company({ page, site, folder, install, owner, name = COMPANY_NAME, limits = COMPANY_LIMITS, log = () => {}, state = () => pageState(page), stopClient = stopAgentProcesses, everyMs = 500 }) {
  let home = null, code = null, stood = false, leaving = null, bringing = null;
  // a run that is stopped while the company comes: nothing more is started for it
  const going = () => { if (leaving) throw new Error('the walk is ending'); };
  const come = async (soul) => {
    const t0 = Date.now();
    home = await install(site, folder); going();
    const asked = await askPair(home, site, name);
    code = asked.code; going();
    if (asked.why) return { near: false, why: asked.why };
    const at = await until(() => { going(); return page.evaluate(approveAt, code); }, limits.approve * 1000, everyMs); going();
    if (!at) return { near: false, why: `no approval card on the page in ${limits.approve} s` };
    const err = await pressApprove(page, code, at); going();
    if (err) return { near: false, why: err };
    if (!await standing(home, limits.stand * 1000)) return { near: false, why: 'its client never stood in the world' };
    stood = true;
    // to the person's Soul, by its name, else to where the page draws it; asked again when it stops short (the person's
    // Soul may have moved on)
    let d = null, last = null, refused = null;
    for (const end = Date.now() + limits.walk * 1000; Date.now() < end; await new Promise((r) => setTimeout(r, everyMs))) {
      going();
      const st = await state();
      d = apart(st, soul, name);
      const walking = mine(st, { name })?.doing === 'walking';
      if (d != null && d < HEARING_M && !walking) return { near: true, metres: Math.round(d * 10) / 10, seconds: Math.round((Date.now() - t0) / 1000) };
      if (last != null && (walking || Date.now() - last < limits.resend * 1000)) continue;
      last = Date.now();
      const p = mine(st, soul)?.p;
      let went = soul.name ? await actFollowing(home, `walk:${soul.name}`) : { sent: null, why: 'the person\'s Soul has no name' };
      if (!went.sent && p) went = await actFollowing(home, `walk:${(p[0] + 1.2).toFixed(1)},${p[2].toFixed(1)}`);
      refused = went.sent ? null : went.why;
    }
    return { near: false, why: `${d == null ? 'it was not seen on the page beside the Soul' : `it was still ${d.toFixed(1)} m away`} after ${limits.walk} s${refused ? ` (its walk was refused: ${refused})` : ''}` };
  };
  return {
    name,
    bring(soul) {
      bringing ??= come(soul).catch((e) => ({ near: false, why: String(e?.message ?? e).split('\n')[0].slice(0, 200) }))
        .then((r) => { log(`company: ${r.near ? `${name} stands ${r.metres} m from ${soul.name ?? soul.id} after ${r.seconds} s` : `not there: ${r.why}`}`); return r; });
      return bringing;
    },
    leave() {
      leaving ??= (async () => {
        // a command under way may still bring a request or start its client: its answer first, 30 s at most
        let timer = null;
        if (bringing) await Promise.race([bringing, new Promise((r) => { timer = setTimeout(r, 30_000); })]);
        clearTimeout(timer);
        let said = { result: 'pass', note: 'no company was made' };
        try { if (home) said = await owner(async (account) => {
          // a Soul that stood in the world is on its owner's list: an account without it is not its owner's, and "none
          // left" there would say nothing
          const listed = stood ? (await account('/v1/account/souls', {})).body?.souls?.some((s) => s.name === name) : true;
          const r = await retireSoul(home, account, name, code);
          return listed ? r : { result: 'fail', note: `the account asked did not list ${name}: it may still be in the world` };
        }); } catch (e) { said = { result: 'fail', note: String(e?.message ?? e).split('\n')[0].slice(0, 200) }; }
        // a client that did not end on its quit, and its home
        try { stopClient(folder); rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch (e) { log(`company: its home stays: ${e.message}`); }
        log(`company: left: ${said.result} ${said.note}`);
        return said;
      })();
      return leaving;
    },
  };
}
