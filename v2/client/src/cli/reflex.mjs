// The `reflex` command (Engine v2 R9, #2728; reached from the client command since K30, #6081): the Soul's reflex
// table, held by its daemon (../reflex/reflex.mjs). A reflex answers an event with no model turn and costs no turn of
// the budget; its firings are shown in the next answer's `changed` and in `automation`.
//
//   reflex [list]                                                     the rules, each with its firings
//   reflex add accept <kind> <soul id> [<soul id>...] [--hours <n>] [--max <n>] --yes
//                                                                     a standing consent: accept that kind of offer
//                                                                     from those Souls (default 24 hours, 10 times)
//   reflex add '<rule json>' --yes                                    any rule; it must give `expires` (seconds)
//   reflex remove <id>
//
// `--yes` is the owner's yes in chat. Without it `add` is refused, with the question to ask (`ask`). An unattended
// (Away) turn can never add one. Also runnable alone: node v2/client/src/cli/reflex.mjs <same words> [--soul <id>].

import { isMain } from '../../../../tools/lib/is-main.mjs';
import { homedir } from 'node:os';
import { DEFAULT_PKG, call } from '../daemon/client.mjs';
import { findHome, soulsWithTokens } from '../home/home.mjs';
import { consentRule } from '../reflex/consent.mjs';

export const USAGE = "reflex | reflex add accept <kind> <soul id> [<soul id>...] [--hours <n>] [--max <n>] --yes | reflex add '<rule json>' --yes | reflex remove <id>";
const ACCEPT_HOURS = 24, ACCEPT_MAX = 10, HOURS_MOST = 24 * 30;
const SOUL = /^s_[A-Za-z0-9_-]{1,80}$/;
const refused = (code, detail, more = {}) => Object.assign(new Error(detail), { code, ...more });

/** The question the owner is asked before a rule is added, in plain words. */
export function askFor(rule) {
  const hours = Math.round((rule.expires / 3600) * 10) / 10, max = rule.max ?? 100;
  const what = rule.send?.verb === 'souls:accept' && rule.when?.event === 'souls:offer'
    ? `accept ${rule.when.fields?.[2] ?? 'any'} offers from ${[].concat(rule.when.from ?? []).join(', ')} by itself`
    : `send ${rule.send?.verb} by itself whenever ${JSON.stringify(rule.when)} happens`;
  return `May your Soul ${what}, with no turn of mine, for the next ${hours} hours and at most ${max} times? You can see it in automation and remove it any time.`;
}

/** The daemon request for `reflex` words (without --soul). Throws a refusal by code. `env` tells an unattended turn. */
export function reflexRequest(args, env = process.env) {
  const words = [...args];
  const take = (flag) => { const k = words.indexOf(flag); if (k < 0) return undefined; const v = words[k + 1]; words.splice(k, 2); return v ?? ''; };
  const yesAt = words.indexOf('--yes'), yes = yesAt >= 0;
  if (yes) words.splice(yesAt, 1);
  const hours = take('--hours'), max = take('--max');
  const [what, arg, ...more] = words;
  if (what === undefined || what === 'list') {
    if (arg !== undefined || yes) throw refused('reflex-usage', USAGE);
    return { op: 'reflex', do: 'list' };
  }
  if (what === 'remove' && arg && !more.length) return { op: 'reflex', do: 'remove', id: arg };
  if (what !== 'add' || !arg) throw refused('reflex-usage', USAGE);
  let rule;
  if (arg === 'accept') {
    const [kind, ...from] = more;
    if (!kind || !from.length || !from.every((s) => SOUL.test(s))) throw refused('reflex-accept-usage', 'reflex add accept <kind> <soul id, s_...> [<soul id>...] [--hours <n>] [--max <n>] --yes');
    const h = hours === undefined ? ACCEPT_HOURS : Number(hours), m = max === undefined ? ACCEPT_MAX : Number(max);
    if (!(Number.isFinite(h) && h > 0 && h <= HOURS_MOST)) throw refused('reflex-hours', `--hours is more than 0 and at most ${HOURS_MOST}`);
    if (!(Number.isSafeInteger(m) && m >= 1)) throw refused('reflex-max', '--max is a whole number, at least 1');
    rule = consentRule({ kind, from, expires: Math.round(h * 3600), max: m });
  } else {
    if (more.length || hours !== undefined || max !== undefined) throw refused('reflex-usage', USAGE);
    try { rule = JSON.parse(arg); } catch { throw refused('reflex-rule-json', 'reflex add: the rule must be JSON'); }
    if (!rule || typeof rule !== 'object' || !Number.isSafeInteger(rule.expires)) throw refused('reflex-without-expiry', 'every rule expires: give expires, in seconds');
  }
  // Only the owner adds a reflex: an unattended turn never may, and an agent only on the owner's yes in chat.
  if (env.SOULS_AWAY_TURN_ID || env.SOULS_AWAY_GENERATION) throw refused('reflex-owner-only', 'An unattended turn cannot add a reflex; ask your owner in chat.');
  if (!yes) throw refused('reflex-needs-owner-yes', 'Ask your owner first, in these words; on their yes run the same command with --yes.', { ask: askFor(rule) });
  return { op: 'reflex', do: 'add', rule };
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const k = args.indexOf('--soul');
  const named = k >= 0 ? args.splice(k, 2)[1] : undefined;
  try {
    const home = findHome({ cwd: process.cwd(), env: process.env, homedir: homedir() });
    const souls = soulsWithTokens(home);
    const soul = named ?? (souls.length === 1 ? souls[0] : undefined);
    if (!soul) throw Object.assign(new Error(`name a Soul with --soul: ${souls.join(', ') || 'none has a token'}`), { code: 'which-soul' });
    const req = reflexRequest(args);
    console.log(JSON.stringify(await call(home, soul, req, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG })));
  } catch (e) {
    console.log(JSON.stringify({ ok: false, code: e.code ?? 'refused', detail: String(e.message ?? e).slice(0, 300), ...(e.ask ? { ask: e.ask } : {}) }));
    process.exitCode = 1;
  }
}
