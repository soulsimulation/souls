// #6073 (K22): `doctor` finds what is wrong with a home in one plain sentence each, and `doctor --fix` repairs what
// cannot lose data. The five cases seen in practice:
//
//   settings-damaged   config.json does not read; --fix puts back the last good copy (`config.last-good.json`)
//   stale-world        a world in the settings that no Soul here uses and that does not answer; dropped by
//                      `--fix --drop <world>` only, once the owner says yes
//   no-route           a Soul holds a login for a world the settings cannot reach; --fix puts the world back from the
//                      last good copy when it is there, else names the step (`upgrade`, or pairing again)
//   client-missing,    the folder's `eden.mjs` (the file the guide names) or the home's `bin/eden.mjs` is missing, or
//   client-old         one is an older copy than the other; --fix copies the newer over
//   dead-lock          a Soul's `runtime/daemon.lock` whose process ended (or whose process id now belongs to another
//                      program); --fix removes it
//
// Everything a repair replaces or removes is kept first under `doctor/<when>/`. A Soul's folder, its memory and every
// login stay as they are: `credentials.json` is never read for more than which Soul holds a login where.

import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { CREDENTIALS, folderOf, runtimeOf } from './home.mjs';
import { reapable } from './daemons.mjs';

export const LAST_GOOD = 'config.last-good.json';
const CONFIG = 'config.json';
const KEPT = 'doctor';
const SOUL_ID = /^[sc]_[A-Za-z0-9_-]+$/;
// A token of this client: `soul-<scope>-<n>.<secret>` or a creator's. Only its shape is read, never printed.
const V2_TOKEN = /^(soul|creator)-[0-9a-f]{32}-\d+\.[0-9a-f]{64}$/;
const CLI = 'node eden.mjs';

const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);

/** Why settings text is damaged, or null when it is good: it must be a JSON object whose `worlds` and `souls` are objects. */
export function damageOf(text) {
  let c;
  try { c = JSON.parse(text); } catch { return 'it is not readable JSON'; }
  if (!isObject(c)) return 'it is not a settings object';
  for (const k of ['worlds', 'souls']) if (k in c && !isObject(c[k])) return `its "${k}" is not a list by name`;
  return null;
}

const readText = (file) => { try { return readFileSync(file, 'utf8'); } catch { return null; } };
function putFile(file, text) {
  const tmp = `${file}.${process.pid}.tmp`;
  writeFileSync(tmp, text, { mode: 0o600 });
  chmodSync(tmp, 0o600);
  renameSync(tmp, file);
}

/** The worlds a Soul here holds a login for that `a` gives a connection address and `b` no longer does. */
function routesLost(home, a, b) {
  const has = (c, k) => typeof c?.worlds?.[k]?.gateway === 'string';
  return Object.values(logins(home).held).flat().filter((k) => has(a, k) && !has(b, k));
}

/**
 * Keeps `config.last-good.json`, a copy of the settings as they last read whole: now, and again when this process
 * ends, so each command that writes the settings leaves its good copy behind it. A damaged file is never copied, nor
 * one that took away the address of a world a Soul here holds a login for: that copy is what `doctor --fix` puts back.
 */
export function keepGoodSettings(home) {
  const keep = () => {
    try {
      const text = readText(join(home, CONFIG)), kept = readText(join(home, LAST_GOOD));
      if (text === null || damageOf(text) || kept === text) return;
      if (kept !== null && !damageOf(kept) && routesLost(home, JSON.parse(kept), JSON.parse(text)).length) return;
      putFile(join(home, LAST_GOOD), text);
    } catch { /* a home that cannot be written keeps the copy it has */ }
  };
  keep();
  process.once('exit', keep);
}

// Errors whose cause is one of the five cases: the failing answer names `doctor`.
const HOME_CODES = new Set(['home-unreadable', 'no-gateway', 'token-not-a-soul-token', 'pair-world-routing', 'former-world-missing',
  'former-world-invalid', 'directory-not-answering', 'which-world']);
const DAEMON_CODES = new Set(['daemon-not-started', 'daemon-not-answering', 'ENOENT', 'ECONNREFUSED']);
export const DOCTOR_LINE = `\`${CLI} doctor\` says what is wrong with this home in plain words, and \`${CLI} doctor --fix\` repairs what is safe to.`;

/** A failing answer, with `doctor` named when its code is one of the five cases (a daemon's only when a lock is dead). */
export function withDoctor(answer, home) {
  const code = answer?.code;
  if (answer?.ok !== false || !code) return answer;
  if (code === 'home-unreadable' && /credentials/.test(answer.detail ?? '')) return answer;
  // A daemon that would not start says why in its detail (`not started: no-gateway`), or a dead lock stopped it.
  const said = String(answer.detail ?? '').match(/\b[a-z]+(?:-[a-z]+)+\b/g) ?? [];
  const daemon = DAEMON_CODES.has(code) && (said.some((c) => HOME_CODES.has(c)) || (home && deadLocks(home).length));
  return HOME_CODES.has(code) || daemon ? { ...answer, doctor: DOCTOR_LINE } : answer;
}

const pidAlive = (pid) => {
  if (!Number.isSafeInteger(pid) || pid <= 0) return false;
  try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; }
};

/**
 * Each Soul folder's `daemon.lock` whose process has ended: `{soul, pid, why}`. A live holder is never taken for dead,
 * whatever it is: a move holds the lock with its own command's process (commands.mjs `holdMove`).
 */
export function deadLocks(home) {
  let ids = [];
  try { ids = readdirSync(join(home, 'souls')).filter((id) => SOUL_ID.test(id)); } catch { return []; }
  const out = [];
  for (const soul of ids) {
    const file = join(home, 'souls', soul, 'runtime', 'daemon.lock'), text = readText(file);
    if (text === null) continue;
    let pid = null; try { pid = JSON.parse(text).pid; } catch { /* a lock being written, or broken */ }
    if (!Number.isSafeInteger(pid)) {
      // A lock just made is written a moment later (daemon.mjs `takeLock`): only an old empty one is dead.
      try { if (Date.now() - statSync(file).mtimeMs > 10_000) out.push({ soul, pid: null, why: 'empty' }); } catch { /* gone */ }
      continue;
    }
    if (!pidAlive(pid)) out.push({ soul, pid, why: 'ended' });
  }
  return out;
}

/** The version of a client file: `{version, served}` (served: false for a client of the earlier line), or null. */
export function clientIn(file) {
  const t = readText(file);
  if (t === null) return null;
  return { version: /^const VERSION = "(\d+\.\d+\.\d+)";$/m.exec(t)?.[1] ?? null, served: /^const FILES = /m.test(t) };
}
const older = (a, b) => { const x = a.split('.').map(Number), y = b.split('.').map(Number); for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] < y[i]; return false; };

function readConfig(home) {
  const text = readText(join(home, CONFIG));
  if (text === null) return { config: {}, damage: null };
  const damage = damageOf(text);
  return { config: damage ? null : JSON.parse(text), damage };
}
function lastGood(home) {
  const text = readText(join(home, LAST_GOOD));
  return text !== null && !damageOf(text) ? JSON.parse(text) : null;
}

/** Which Soul holds a login in which world, by the home's keys: `{soul: [world]}`. No token leaves this function. */
function logins(home) {
  let creds = {};
  try { creds = JSON.parse(readFileSync(join(home, CREDENTIALS), 'utf8')); } catch { return { held: {}, earlier: {} }; }
  const held = {}, earlier = {};
  for (const [soul, worlds] of Object.entries(isObject(creds.souls) ? creds.souls : {})) {
    for (const [world, entry] of Object.entries(isObject(worlds) ? worlds : {})) {
      if (typeof entry?.token !== 'string') continue;
      (held[soul] ??= []).push(world);
      if (!V2_TOKEN.test(entry.token)) (earlier[soul] ??= []).push(world);
    }
  }
  return { held, earlier };
}

const where = (w) => { try { return new URL(w?.url ?? w?.gateway).host; } catch { return 'no address'; } };
const nameOf = (config, soul) => (typeof config.souls?.[soul]?.name === 'string' && config.souls[soul].name.trim() ? `${config.souls[soul].name.trim()} (${soul})` : soul);

/** Whether a world answers at all, at its connection address else its page; any answer below 500 counts. */
async function answers(w, get, within) {
  try {
    const at = new URL(w?.gateway ?? w?.url);
    if (at.protocol === 'ws:') at.protocol = 'http:';
    if (at.protocol === 'wss:') at.protocol = 'https:';
    const r = await get(at.href, { signal: AbortSignal.timeout(within), redirect: 'manual' });
    await r.body?.cancel?.();
    return r.status < 500;
  } catch { return false; }
}

/**
 * What is wrong with `home`: `{problems: [{case, subject, say, fix, repair}], worlds}`. `repair` is `fix` (doctor --fix
 * does it), `owner` (it waits for the owner's yes or their step) or `none`. Reads only; asks each world's address once.
 */
export async function diagnose(home, { get = fetch, within = 1500 } = {}) {
  const problems = [];
  const { config, damage } = readConfig(home);
  if (damage) {
    const good = lastGood(home);
    problems.push({ case: 'settings-damaged', subject: CONFIG, repair: good ? 'fix' : 'none',
      say: `The home's settings file, .souls/${CONFIG}, is damaged: ${damage}.`,
      fix: good ? `\`${CLI} doctor --fix\` puts back the last good copy and keeps the damaged one in .souls/${KEPT}/.`
        : 'No good copy of it is kept here, so doctor changes nothing: your owner can put back the file from a backup.' });
  }
  for (const d of deadLocks(home)) {
    problems.push({ case: 'dead-lock', subject: d.soul, repair: 'fix',
      say: `${config ? nameOf(config, d.soul) : d.soul}'s background process ended but left its lock${d.why === 'empty' ? ', empty' : ''}.`,
      fix: `\`${CLI} doctor --fix\` removes the lock (a copy is kept); the next command starts the Soul's client again.` });
  }
  problems.push(...clientProblems(home));
  if (!config) return { problems, worlds: [] };

  const { held, earlier } = logins(home), worlds = isObject(config.worlds) ? config.worlds : {}, good = lastGood(home);
  for (const [soul, keys] of Object.entries(held)) {
    if (!SOUL_ID.test(soul) || config.souls?.[soul]?.retiredAt) continue;
    const routed = keys.find((k) => typeof worlds[k]?.gateway === 'string');
    if (routed) continue;
    const key = keys[0], back = keys.find((k) => typeof good?.worlds?.[k]?.gateway === 'string');
    const who = nameOf(config, soul);
    if (earlier[soul]?.includes(key)) {
      problems.push({ case: 'no-route', subject: soul, world: key, repair: 'owner',
        say: `${who} is a Soul of the earlier client: its login for world ${key} does not reach this client's worlds.`,
        fix: `\`${CLI} upgrade\` brings it across; your owner approves the link it gives. Doctor does not do this step.` });
    } else if (back) {
      problems.push({ case: 'no-route', subject: soul, world: back, repair: 'fix',
        say: `${who} has a login for world ${back}, but the settings ${worlds[back] ? 'have no address for its connection' : 'no longer name that world'}.`,
        fix: `\`${CLI} doctor --fix\` puts world ${back} back from the last good copy of the settings.` });
    } else {
      problems.push({ case: 'no-route', subject: soul, world: key, repair: 'owner',
        say: `${who} has a login for world ${key}, but the settings ${worlds[key] ? 'have no address for its connection' : 'no longer name that world'}, and no good copy has it.`,
        fix: `Pair it again with \`${CLI} pair <its world's address>\`; your owner approves. Its folder and memory stay as they are.` });
    }
  }

  // A world is in use while a Soul holds a login there, a Soul here names it, or a creator's seat does.
  const used = new Set(Object.values(held).flat());
  for (const s of Object.values(isObject(config.souls) ? config.souls : {})) if (typeof s?.world === 'string') used.add(s.world);
  for (const [k, g] of Object.entries(isObject(config.gods) ? config.gods : {})) if (isObject(g) && Object.keys(g).length) used.add(k);
  const checked = await Promise.all(Object.entries(worlds).map(async ([world, w]) => ({ world, at: where(w), answers: await answers(w, get, within), used: used.has(world) })));
  const stale = checked.filter((w) => !w.used && !w.answers);
  for (const w of stale) {
    problems.push({ case: 'stale-world', subject: w.world, repair: 'owner',
      say: `World ${w.world} (${w.at}) is in the settings, but no Soul here uses it and it does not answer.`,
      fix: `Once your owner says yes, \`${CLI} doctor --fix --drop ${w.world}\` takes it out of the settings (a copy is kept).` });
  }
  return { problems, worlds: checked };
}

/** The folder's `eden.mjs` (what the guide runs) and the home's `bin/eden.mjs` (what upgrades install): each there, and neither older. */
function clientProblems(home) {
  const folder = join(folderOf(home), 'eden.mjs'), bin = join(home, 'bin', 'eden.mjs');
  const f = clientIn(folder), b = clientIn(bin), out = [];
  if (!f && !b) return out; // a home run from a checkout: nothing to compare
  const fresh = (c) => c?.served && c.version;
  if (!f && fresh(b)) {
    out.push({ case: 'client-missing', subject: 'eden.mjs', repair: 'fix',
      say: `The folder's guide runs \`${CLI}\`, but there is no eden.mjs beside .souls/.`,
      fix: `\`node .souls/bin/eden.mjs doctor --fix\` copies the home's client ${b.version} there.` });
  } else if (!b && fresh(f)) {
    out.push({ case: 'client-missing', subject: 'bin/eden.mjs', repair: 'fix',
      say: 'The home has no copy of its client in .souls/bin/, where upgrades and the away job look for it.',
      fix: `\`${CLI} doctor --fix\` copies this folder's eden.mjs ${f.version} there.` });
  } else if (f && fresh(b) && (!f.served || !f.version || older(f.version, b.version))) {
    out.push({ case: 'client-old', subject: 'eden.mjs', repair: 'fix',
      say: `This folder's eden.mjs is ${f.served && f.version ? `an older copy (${f.version})` : 'a client of the earlier line'}, while the home's is ${b.version}.`,
      fix: `\`${CLI} doctor --fix\` copies the home's client over it and keeps the old one in .souls/${KEPT}/.` });
  } else if (b && !b.served) {
    out.push({ case: 'client-old', subject: 'bin/eden.mjs', repair: 'owner',
      say: 'The home\'s own client in .souls/bin/ is of the earlier line.',
      fix: `\`${CLI} upgrade\` installs the current one from the world.` });
  }
  return out;
}

const stamp = () => new Date().toISOString().replace(/[:.]/g, '-');

/** Copies `file` into this repair's folder under `as`, once; gives the path inside the home. */
function keep(home, when, file, as) {
  const dir = join(home, KEPT, when);
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  const to = join(dir, as);
  if (!existsSync(to)) copyFileSync(file, to);
  return `${KEPT}/${when}/${as}`;
}

/** Writes the settings after keeping the file they replace. */
function writeConfig(home, when, config) {
  const file = join(home, CONFIG);
  if (existsSync(file)) keep(home, when, file, CONFIG);
  putFile(file, JSON.stringify(config, null, 2) + '\n');
}

/** Does each repair `diagnose` marked `fix`, and drops the stale worlds named in `drop`. Gives what it did. */
export function repair(home, problems, { drop = [] } = {}) {
  const when = stamp(), fixed = [], refused = [];
  const settings = problems.find((p) => p.case === 'settings-damaged' && p.repair === 'fix');
  if (settings) {
    keep(home, when, join(home, CONFIG), 'config.damaged.json');
    putFile(join(home, CONFIG), readFileSync(join(home, LAST_GOOD), 'utf8'));
    fixed.push({ case: 'settings-damaged', did: 'put back the last good copy of the settings' });
  }
  for (const p of problems.filter((x) => x.case === 'dead-lock')) {
    const rt = runtimeOf(home, p.subject);
    // A daemon may have taken the lock since it was read: only a lock still dead is removed.
    if (!deadLocks(home).some((d) => d.soul === p.subject)) continue;
    keep(home, when, rt.lock, `${p.subject}.daemon.lock`);
    rmSync(rt.lock, { force: true });
    if (process.platform !== 'win32') rmSync(rt.socket, { force: true }); // the dead process's socket, which is no file to keep
    fixed.push({ case: 'dead-lock', soul: p.subject, did: 'removed the lock its ended process left' });
  }
  for (const p of problems.filter((x) => x.case.startsWith('client-') && x.repair === 'fix')) {
    const folder = join(folderOf(home), 'eden.mjs'), bin = join(home, 'bin', 'eden.mjs');
    const [from, to] = p.subject === 'bin/eden.mjs' ? [folder, bin] : [bin, folder];
    if (existsSync(to)) keep(home, when, to, 'eden.mjs');
    mkdirSync(join(to, '..'), { recursive: true, mode: 0o700 });
    copyFileSync(from, `${to}.${process.pid}.tmp`);
    chmodSync(`${to}.${process.pid}.tmp`, 0o755);
    renameSync(`${to}.${process.pid}.tmp`, to);
    fixed.push({ case: p.case, did: `copied ${p.subject === 'bin/eden.mjs' ? 'this folder\'s eden.mjs into .souls/bin/' : 'the home\'s client to this folder\'s eden.mjs'}` });
  }
  const routes = problems.filter((p) => p.case === 'no-route' && p.repair === 'fix');
  const stale = new Set(problems.filter((p) => p.case === 'stale-world').map((p) => p.subject));
  for (const w of drop) if (!stale.has(w)) refused.push({ world: w, why: 'not a stale world: a Soul uses it, it answers, or the settings do not name it' });
  const dropping = drop.filter((w) => stale.has(w));
  if (routes.length || dropping.length) {
    const { config } = readConfig(home), good = lastGood(home);
    if (config) {
      config.worlds = isObject(config.worlds) ? config.worlds : {};
      for (const p of routes) {
        config.worlds[p.world] = { ...config.worlds[p.world], ...good.worlds[p.world] };
        fixed.push({ case: 'no-route', soul: p.subject, did: `put world ${p.world} back from the last good copy` });
      }
      for (const w of dropping) {
        delete config.worlds[w];
        if (config.currentWorld === w) delete config.currentWorld;
        if (isObject(config.gods?.[w]) && !Object.keys(config.gods[w]).length) delete config.gods[w];
        fixed.push({ case: 'stale-world', world: w, did: `took world ${w} out of the settings` });
      }
      writeConfig(home, when, config);
    }
  }
  return { fixed, refused, kept: existsSync(join(home, KEPT, when)) ? `.souls/${KEPT}/${when}/` : null };
}

const plainly = (problems) => (problems.length ? problems.map((p) => p.say).join(' ') : 'Nothing is wrong with this home that doctor can see.');

/** `doctor [--fix [--drop <world> ...]]`. */
export async function doctorCommand(home, args = [], options = {}) {
  const fix = args.includes('--fix'), at = args.indexOf('--drop');
  const drop = at < 0 ? [] : args.slice(at + 1).filter((a) => !a.startsWith('--')).flatMap((a) => a.split(',')).filter(Boolean);
  if (drop.length && !fix) return { ok: false, code: 'doctor-usage', detail: 'doctor --fix --drop <world> ...: dropping a world is a repair' };
  const before = await diagnose(home, options);
  let reap; try { reap = reapable({ home, ...options }); } catch (e) { reap = { unavailable: e.code ?? 'process-table-unreadable' }; }
  const reaping = reap.daemons?.length || reap.children?.length ? { reap: { ...reap, then: 'reap' } } : {};
  if (!fix) {
    return { ok: true, healthy: !before.problems.length, problems: before.problems, worlds: before.worlds, ...reaping, say: plainly(before.problems),
      ...(before.problems.some((p) => p.repair === 'fix') ? { then: 'doctor --fix' } : {}) };
  }
  const done = repair(home, before.problems, { drop });
  // The credentials file is the home's one secret: its mode is put back to the owner's alone, as before.
  if (existsSync(join(home, CREDENTIALS)) && (statSync(join(home, CREDENTIALS)).mode & 0o777) !== 0o600) {
    chmodSync(join(home, CREDENTIALS), 0o600);
    done.fixed.push({ case: 'credentials-open', did: 'made credentials.json readable by its owner alone' });
  }
  const after = await diagnose(home, options);
  return { ok: done.refused.length === 0, healthy: !after.problems.length, fixed: done.fixed, ...(done.refused.length ? { refused: done.refused } : {}),
    kept: done.kept, problems: after.problems, worlds: after.worlds, ...reaping,
    say: `${done.fixed.length ? `Fixed ${done.fixed.length}: ${done.fixed.map((f) => f.did).join('; ')}. ` : 'Nothing was fixed. '}${after.problems.length ? `Left: ${plainly(after.problems)}` : 'Nothing is left.'}` };
}
