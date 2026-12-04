// The away bell (#5864), as the owner reads it. The gateway rings the owner's own agent when a word is kept while this
// computer is away; it reports its last result in the inbox frame. These are the plain words for that result.
const text = (v, n = 512) => typeof v === 'string' && v.length <= n ? v : null;
const count = (v) => Number.isSafeInteger(v) && v >= 0 ? v : 0;

/** The gateway's `bell` as kept by the daemon: null (none), or its URL, last result, time and notices sent. */
export function bellOf(raw) {
  if (!raw || typeof raw !== 'object' || !text(raw.url) || !text(raw.state, 64)) return null;
  return { url: raw.url, state: raw.state, at: Number.isSafeInteger(raw.at) ? raw.at : null,
    sent: { hour: count(raw.sent?.hour), day: count(raw.sent?.day) } };
}

/** What `away status` and the home page show: the endpoint, a plain reason when it failed, and one line to read. */
export function bellView(raw) {
  const b = bellOf(raw);
  if (!b) return null;
  const when = b.at ? new Date(b.at).toISOString() : 'an unknown time';
  const wait = 'the words wait in the kept inbox until a client of this Soul reads them';
  const [reason, say] = b.state === 'registered' ? [null, `Registered. It rings ${b.url} when a word is kept while this computer is away.`]
    : b.state === 'ok' ? [null, `Your agent took the last notice at ${when}.`]
      : b.state === 'unreachable' ? ['bell-unreachable', `Your agent could not be reached at ${when}; ${wait}.`]
        : b.state.startsWith('refused ') ? ['bell-refused', `Your agent answered ${b.state.slice(8)} at ${when}; ${wait}.`]
          : b.state === 'wake-budget-exhausted' ? ['bell-budget-exhausted', `The bell's budget (4 an hour, 24 a day) is spent; ${wait}.`]
            : ['bell-unknown', `Last result: ${b.state}; ${wait}.`];
  return { ...b, reason, say };
}

/** Checks the URL the owner gives before it goes to the gateway, which checks it again. */
export function bellUrl(url) {
  if (typeof url !== 'string' || url.length > 512 || /\s/.test(url)) return null;
  try { const u = new URL(url); return ['https:', 'http:'].includes(u.protocol) && !u.username && !u.password ? url : null; } catch { return null; }
}

export const BELL_HOW = 'The gateway POSTs {"version":1,"soul","kept","at","id"} to your agent with header X-Souls-Bell: sha256=<hex HMAC-SHA256 of the body with this key>. It carries no words: read them with this Soul\'s own client (souls.mjs pending). At most 4 notices an hour and 24 a day; 3 attempts each. Keep the key private; run away bell off to remove the bell.';
