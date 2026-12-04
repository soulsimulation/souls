// #5950: the tidy-up (masking) list (client design note §2.4), shared by `feedback` (any hit refuses the note) and
// `report draft` (each hit is masked, and the counts are shown). It finds:
//
//   secret      this home's own secrets by exact value: every token, key and pending code credentials.json holds
//               (read by the caller, never printed)
//   key         key shapes: sk-… (sk-ant-…), ghp_/gho_/ghu_/ghs_/github_pat_, xox[abprs]-, AKIA…, Bearer <x>
//   jwt         eyJ….….…
//   key-block   -----BEGIN … KEY----- … -----END … KEY-----
//   long-run    a hex or base64 run of 32 characters or more; not a world's public id (`<32 hex>-<n>`, a Soul's
//               `s_<32 hex>-<n>`): developers need those to find a node, and they open nothing
//   email, phone
//   home-path   /Users/<n>, /home/<n>, C:\Users\<n> (masked to `~`) scrub-guard: allow
//   ip          IPv4 and full IPv6 addresses
//   local-url   an http(s) URL on localhost, a loopback or a `.local` host
//   url-query   the query string of any other URL (view tokens ride there)
//
// What is not about Souls, or not expected by the owner, is the agent's judgment (the skill), not this list.

/** What each kind becomes in a masked text. */
const MASK = {
  secret: '[secret]', key: '[key]', jwt: '[jwt]', 'key-block': '[key block]', 'long-run': '[long run]', email: '[email]',
  phone: '[phone]', 'home-path': '~', ip: '[ip]', 'local-url': '[local url]', 'url-query': '?[query]',
};
export const KINDS = Object.freeze(Object.keys(MASK));
/** The words a refusal or a count uses for each kind. */
export const WORDS = {
  secret: 'a token or key of this home', key: 'a key', jwt: 'a signed token (JWT)', 'key-block': 'a key block', 'long-run': 'a long hex or base64 run',
  email: 'an email address', phone: 'a phone number', 'home-path': 'a home folder path', ip: 'an IP address', 'local-url': 'a local URL', 'url-query': 'a URL query string',
};

const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const PUBLIC_ID = /^(?:s_)?[0-9a-f]{32}-\d+$/;
/** A run that reads as key material: all hex with a digit, or base64 with upper case, lower case and a digit (a path
 *  or a slug, `v2/crates/directoryd/src`, has no upper case). */
const randomLike = (m) => (/^[0-9a-f]+$/i.test(m) && /\d/.test(m) && /[a-f]/i.test(m)) || (/[A-Z]/.test(m) && /[a-z]/.test(m) && /\d/.test(m));

/** The rules in the order they run: a longer shape first, so a key inside a URL is a key. */
function rules(secrets) {
  const own = [...new Set(secrets.filter((s) => typeof s === 'string' && s.length >= 8))].sort((a, b) => b.length - a.length);
  return [
    ['key-block', /-----BEGIN [A-Z0-9 ]*KEY-----[\s\S]*?(?:-----END [A-Z0-9 ]*KEY-----|$)/g],
    ...(own.length ? [['secret', new RegExp(own.map(escape).join('|'), 'g')]] : []),
    ['jwt', /\beyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}/g],
    ['key', /\b(?:sk-(?:ant-)?[A-Za-z0-9_-]{8,}|gh[pousr]_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{16,}|xox[abprs]-[A-Za-z0-9-]{8,}|AKIA[0-9A-Z]{16})|\bBearer\s+[A-Za-z0-9._~+/=-]{8,}/g],
    ['local-url', /\bhttps?:\/\/(?:localhost|127(?:\.\d{1,3}){3}|\[::1\]|[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.local)(?::\d+)?(?:[/?#][^\s"'<>)\]]*)?/gi],
    ['url-query', /(?<=\bhttps?:\/\/[^\s"'<>?#]+)\?[^\s"'<>)\]#]+/gi],
    ['email', /\b[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}\b/g],
    ['home-path', /(?:\/Users\/|\/home\/)[^/\s"'`]+|\b[A-Za-z]:\\Users\\[^\\\s"'`]+/g],
    ['ip', /\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b|\b(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}\b/gi],
    ['phone', /(?<![\w.-])(?:\+\d{1,3}[\s.-]?)?(?:\(\d{2,4}\)[\s.-]?|\d{2,4}[\s.-])\d{3}[\s.-]\d{3,4}(?![\w.-])|(?<![\w.-])\+\d{8,15}(?![\w.-])/g],
    ['long-run', /(?<![A-Za-z0-9+/_-])[A-Za-z0-9+/_-]{32,}={0,2}(?![A-Za-z0-9+/_-])/g],
  ];
}

/**
 * `text` tidied: `{text, found}`, `found` the count of each kind hit (none: `{}`). `secrets`: this home's own values,
 * matched exactly. A long run that is a world's public id, or does not read as key material, stays (a path, a slug).
 */
export function tidy(text, { secrets = [] } = {}) {
  let out = String(text ?? '');
  const found = {};
  for (const [kind, re] of rules(secrets)) {
    out = out.replace(re, (m) => {
      if (kind === 'long-run' && (PUBLIC_ID.test(m) || !randomLike(m))) return m;
      found[kind] = (found[kind] ?? 0) + 1;
      return MASK[kind];
    });
  }
  return { text: out, found };
}

/** `found` as words: "an email address (1), a home folder path (2)". */
export const foundWords = (found) => Object.entries(found).map(([k, n]) => `${WORDS[k] ?? k} (${n})`).join(', ');

/** Every string of 8 characters or more in a parsed credentials file (tokens, keys, pending codes), never printed. */
export function secretsIn(value, out = []) {
  if (typeof value === 'string') { if (value.length >= 8) out.push(value); }
  else if (Array.isArray(value)) for (const v of value) secretsIn(v, out);
  else if (value && typeof value === 'object') for (const v of Object.values(value)) secretsIn(v, out);
  return out;
}
