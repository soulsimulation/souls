// #5889: the owner's own settings for Away, kept in the home's away state: the wake budget, quiet hours, a turn time
// limit, a model per harness and Souls to skip. Unset, each is the default: 4 wake turns an hour and 24 a day, no
// quiet hours, a 20 minute turn, the harness's own model, no Soul skipped. Owner messages stay outside the budget and
// quiet hours. These are the owner's own wake turns on the owner's own agent login; no world's model budget is touched.
import { OWNER_DAY, OWNER_HOUR } from './budget.mjs';
import { readState, writeState, withControl } from './state.mjs';
import { soulsWithTokens } from '../home/home.mjs';

export const TURN_MINUTES = 20, TURN_MOST = 60, COST_MOST = 1_000_000_000;
const HHMM = /^([01]\d|2[0-3]):([0-5]\d)$/;
const MODEL = /^[A-Za-z0-9][A-Za-z0-9._:[\]-]{0,99}$/;
const HARNESSES = ['claude', 'codex'];

/** The settings as status and the home page show them, defaults filled in. */
export function settingsView(state) {
  return {
    budget: { hour: state.budget?.hour ?? OWNER_HOUR, day: state.budget?.day ?? OWNER_DAY, ...(state.budget ? {} : { default: true }) },
    costCap: state.costCap ?? null,
    quiet: state.quiet ?? null,
    turnLimitMin: state.turnLimitMin ?? TURN_MINUTES,
    models: state.models ?? {},
    skip: state.skip ?? [],
  };
}

const refuse = (code, say) => ({ ok: false, code, say });
const USAGE = 'away budget <per hour> <per day> | away budget default | away cost <tokens a day> | away cost off | away quiet <HH:MM-HH:MM> | away quiet off | away limit <minutes>|default | away model <name>|default [--harness claude|codex] | away skip --soul <id> | away skip off --soul <id>';

/** `away budget|quiet|limit|model|skip ...`: one setting changed, kept across away off and on. */
export async function settingsCommand(sub, args, { home, souls, env = process.env }) {
  // Only the owner tunes Away: an unattended turn can never raise its own budget or lift its quiet hours.
  if (env.SOULS_AWAY_TURN_ID || env.SOULS_AWAY_GENERATION) return refuse('away-owner-only', 'Away settings are the owner\'s; an away turn cannot change them.');
  const rest = [...args], take = (flag) => { const k = rest.indexOf(flag); if (k < 0) return undefined; const v = rest[k + 1]; rest.splice(k, 2); return v; };
  const soul = take('--soul'), harnessNamed = take('--harness');
  let change;
  if (sub === 'budget') {
    if (rest.length === 1 && rest[0] === 'default') change = (s) => { delete s.budget; };
    else {
      const [hour, day] = rest.map(Number);
      if (rest.length !== 2 || !Number.isInteger(hour) || !Number.isInteger(day) || hour < 0 || day < 0 || hour > 60 || day > 1440 || hour > day)
        return refuse('away-budget-usage', 'away budget <per hour> <per day>: whole numbers, at most 60 an hour and 1440 a day, the hour no more than the day; away budget default restores 4 and 24.');
      change = (s) => { s.budget = { hour, day }; };
    }
  } else if (sub === 'cost') {
    // K30: Away's daily cap on recorded cost, in tokens the harness reports; reaching it pauses Away.
    if (rest.length === 1 && rest[0] === 'off') change = (s) => { delete s.costCap; };
    else {
      const n = Number(rest[0]);
      if (rest.length !== 1 || !/^\d+$/.test(rest[0]) || !Number.isSafeInteger(n) || n < 1 || n > COST_MOST)
        return refuse('away-cost-usage', `away cost <tokens a day>: a whole number from 1 to ${COST_MOST}, counted as the harness reports them over the last 24 hours; away cost off removes the cap.`);
      change = (s) => { s.costCap = { tokensDay: n }; };
    }
  } else if (sub === 'quiet') {
    if (rest.length === 1 && rest[0] === 'off') change = (s) => { delete s.quiet; };
    else {
      const m = /^(\d\d:\d\d)-(\d\d:\d\d)$/.exec(rest[0] ?? '');
      if (rest.length !== 1 || !m || !HHMM.test(m[1]) || !HHMM.test(m[2]) || m[1] === m[2])
        return refuse('away-quiet-usage', 'away quiet <HH:MM-HH:MM> in this computer\'s local time (22:00-07:00 crosses midnight), or away quiet off.');
      change = (s) => { s.quiet = { from: m[1], to: m[2] }; };
    }
  } else if (sub === 'limit' && rest.length === 1 && rest[0] === 'default') change = (s) => { delete s.turnLimitMin; };
  else if (sub === 'limit') {
    const n = Number(rest[0]);
    if (rest.length !== 1 || !Number.isInteger(n) || n < 1 || n > TURN_MOST) return refuse('away-limit-usage', `away limit <minutes>: 1 to ${TURN_MOST}; the default is ${TURN_MINUTES}.`);
    change = (s) => { s.turnLimitMin = n; };
  } else if (sub === 'model') {
    const harness = harnessNamed ?? readState(home).harness;
    if (!HARNESSES.includes(harness)) return refuse('away-model-harness', 'Name the harness: away model <name> --harness claude|codex.');
    if (rest.length !== 1 || (rest[0] !== 'default' && !MODEL.test(rest[0]))) return refuse('away-model-usage', 'away model <name>|default [--harness claude|codex]: a model name your harness accepts.');
    change = (s) => { const { [harness]: _old, ...others } = s.models ?? {}; s.models = rest[0] === 'default' ? others : { ...others, [harness]: rest[0] }; };
  } else if (sub === 'skip') {
    const off = rest.length === 1 && rest[0] === 'off';
    if ((rest.length && !off) || !soul) return refuse('away-skip-usage', 'away skip --soul <id> leaves that Soul out of away turns; away skip off --soul <id> brings it back.');
    if (!(souls ?? soulsWithTokens(home)).includes(soul)) return refuse('away-skip-soul', `${soul} is not a Soul of this home.`);
    change = (s) => { const kept = (s.skip ?? []).filter((x) => x !== soul); s.skip = off ? kept : [...kept, soul]; };
  } else return refuse('away-usage', USAGE);
  const settings = await withControl(home, () => { const s = readState(home); change(s); writeState(home, s); return settingsView(s); });
  return { ok: true, settings, say: 'Saved. Away uses it from its next check; away status shows every setting.' };
}
